use crate::model::{AddressOwner, Body, Card, Identity, Packet};
use anyhow::{anyhow, Result};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{mpsc, Arc},
    time::Duration,
};
use tokio::sync::mpsc as channel;
use veilid_core::*;

pub enum Event {
    Online(Card, AddressOwner),
    Offline(String),
    PeerCount(u64),
    Incoming(Packet),
    SendFailed(String, String, std::time::Instant),
    Stopped(String),
}
struct Trace {
    message: Option<(String, bool)>,
}
impl Trace {
    fn new(body: &Body) -> Self {
        let message = match body {
            Body::Chat(n) => Some((n.id.clone(), false)),
            Body::Ack(id) => Some((id.clone(), true)),
            _ => None,
        };
        Self { message }
    }

    fn log(&self, stage: &str) {
        if let Some((id, ack)) = &self.message {
            let kind = if *ack { "ack" } else { "chat" };
            let safe_id: String = id
                .chars()
                .take(32)
                .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
                .collect();
            eprintln!("VAIM {kind} {safe_id} {stage}");
        }
    }

    fn failed(
        &self,
        events: &mpsc::Sender<Event>,
        peer: &str,
        when: std::time::Instant,
        reason: &str,
    ) {
        self.log(reason);
        if let Some((id, false)) = &self.message {
            let _ = events.send(Event::SendFailed(peer.into(), id.clone(), when));
        }
    }
}

struct Outbound {
    bytes: Vec<u8>,
    trace: Trace,
    when: std::time::Instant,
}
pub struct Link {
    pub events: mpsc::Receiver<Event>,
    commands: Option<channel::Sender<(Card, Body, std::time::Instant)>>,
}
impl Link {
    pub fn start(dir: PathBuf, id: Identity, name: String, address: Option<AddressOwner>) -> Self {
        let (tx, commands) = channel::channel(256);
        let (events, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let result = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .map_err(anyhow::Error::from)
                .and_then(|rt| rt.block_on(run(dir, id, name, address, commands, events.clone())));
            let _ = events.send(Event::Stopped(
                result.err().map(|e| e.to_string()).unwrap_or_default(),
            ));
        });
        Self {
            events: rx,
            commands: Some(tx),
        }
    }
    #[cfg(test)]
    pub(crate) fn test_channel() -> (Self, channel::Receiver<(Card, Body, std::time::Instant)>) {
        let (tx, rx) = channel::channel(16);
        (
            Self {
                commands: Some(tx),
                events: mpsc::channel().1,
            },
            rx,
        )
    }
    pub fn stop(&mut self) {
        self.commands.take();
    }
    pub fn send(&self, card: &Card, body: Body) -> bool {
        let trace = Trace::new(&body);
        let queued = self.commands.as_ref().is_some_and(|tx| {
            tx.try_send((card.clone(), body, std::time::Instant::now()))
                .is_ok()
        });
        trace.log(if queued {
            "queued"
        } else {
            "command queue rejected"
        });
        queued
    }
}
async fn local_record(
    api: &VeilidAPI,
    rc: &RoutingContext,
    saved: Option<&AddressOwner>,
) -> Result<AddressOwner> {
    // Earlier alphas kept the address owner only in Veilid's machine-local store.
    let table = api.open_table_db("vaim_address", 1).await?;
    let stored = match saved {
        Some(address) => Some(address.clone()),
        None => table
            .load(0, b"owner".to_vec().into())
            .await?
            .map(|bytes| serde_json::from_slice(&bytes))
            .transpose()?,
    };
    if let Some((key, owner)) = stored {
        let record = match rc
            .open_dht_record(key.clone(), Some(owner.clone()), None)
            .await
        {
            Ok(record) => record,
            Err(VeilidAPIError::KeyNotFound { .. }) => {
                rc.create_dht_record(CRYPTO_KIND_VLD0, DHTSchema::dflt(1)?, Some(owner.clone()))
                    .await?
            }
            Err(error) => return Err(error.into()),
        };
        anyhow::ensure!(
            record.key() == key && record.owner() == owner.key(),
            "Unexpected Veilid address owner"
        );
        return Ok((key, owner));
    }
    let record = rc
        .create_dht_record(CRYPTO_KIND_VLD0, DHTSchema::dflt(1)?, None)
        .await?;
    let address = (
        record.key(),
        record
            .owner_keypair()
            .ok_or_else(|| anyhow!("Missing record owner"))?,
    );
    table
        .store(
            0,
            b"owner".to_vec().into(),
            serde_json::to_vec(&address)?.into(),
        )
        .await?;
    Ok(address)
}
async fn run(
    dir: PathBuf,
    id: Identity,
    name: String,
    address: Option<AddressOwner>,
    mut commands: channel::Receiver<(Card, Body, std::time::Instant)>,
    events: mpsc::Sender<Event>,
) -> Result<()> {
    let (updates, mut inbox) = channel::unbounded_channel();
    let mut config = VeilidConfig::new("VAIM", "VAIM", "org", Some(&dir.to_string_lossy()), None);
    #[cfg(test)]
    {
        config.protected_store.always_use_insecure_storage = true;
    }
    config.namespace = id.card(String::new(), String::new()).id;
    let api = api_startup(
        Arc::new(move |u| {
            if matches!(
                u,
                VeilidUpdate::RouteChange(_) | VeilidUpdate::AppMessage(_)
            ) {
                let _ = updates.send(u);
            }
        }),
        config,
    )
    .await?;
    let result = serve(&api, id, name, address, &mut commands, &events, &mut inbox).await;
    api.shutdown().await;
    result
}

async fn publish(
    api: &VeilidAPI,
    rc: &RoutingContext,
    saved: Option<&AddressOwner>,
) -> Result<(RouteId, AddressOwner)> {
    let address = local_record(api, rc, saved).await?;
    let RouteBlob {
        route_id: route,
        blob,
    } = api.new_private_route().await?;
    match rc.set_dht_value(address.0.clone(), 0, blob, None).await {
        Ok(None) => Ok((route, address)),
        result => {
            let _ = api.release_private_route(route);
            result?;
            Err(anyhow!(
                "A newer route was found. Updating your buddy address…"
            ))
        }
    }
}

enum Activity {
    Refresh,
    Update(VeilidUpdate),
    Send(Card, Body, std::time::Instant),
    Stop,
}
async fn serve(
    api: &VeilidAPI,
    id: Identity,
    name: String,
    mut address: Option<AddressOwner>,
    commands: &mut channel::Receiver<(Card, Body, std::time::Instant)>,
    events: &mpsc::Sender<Event>,
    inbox: &mut channel::UnboundedReceiver<VeilidUpdate>,
) -> Result<()> {
    let rc = api.routing_context()?;
    api.attach().await?;
    let mut me = None;
    let mut route = None;
    let mut queues = HashMap::new();
    let mut workers = tokio::task::JoinSet::new();
    let mut last_peer_count = None;
    let mut tick = tokio::time::interval(Duration::from_secs(5));
    loop {
        let action = tokio::select! {
            _ = tick.tick() => Activity::Refresh,
            Some(u) = inbox.recv() => Activity::Update(u),
            cmd = commands.recv() => cmd.map_or(Activity::Stop, |(c,b,t)| Activity::Send(c,b,t)),
        };
        match action {
            Activity::Stop => break,
            Activity::Refresh => {
                let attachment = api.get_state().await?.attachment;
                let peer_count = u64::from(attachment.live_peer_count);
                if last_peer_count != Some(peer_count) {
                    last_peer_count = Some(peer_count);
                    let _ = events.send(Event::PeerCount(peer_count));
                }
                if !attachment.public_internet_ready {
                    if let Some(r) = route.take() {
                        let _ = api.release_private_route(r);
                    }
                    me = None;
                    queues.clear();
                    let _ = events.send(Event::Offline("Connecting".into()));
                } else if route.is_none() {
                    match publish(api, &rc, address.as_ref()).await {
                        Ok((r, owner)) => {
                            address = Some(owner.clone());
                            let card = id.card(owner.0.to_string(), name.clone());
                            route = Some(r);
                            me = Some(card.clone());
                            let _ = events.send(Event::Online(card, owner));
                        }
                        Err(e) => {
                            let _ = events.send(Event::Offline(format!("Reconnecting: {e}")));
                        }
                    }
                }
                while workers.try_join_next().is_some() {}
            }
            Activity::Update(VeilidUpdate::AppMessage(m))
                if me.is_some() && m.route_id().is_some() =>
            {
                if let Ok(packet) = id.unpack(m.message()) {
                    Trace::new(&packet.body).log("received");
                    let _ = events.send(Event::Incoming(packet));
                }
            }
            Activity::Update(VeilidUpdate::RouteChange(c)) => {
                if route.as_ref().is_some_and(|r| c.dead_routes.contains(r)) {
                    route = None;
                    me = None;
                    let _ = events.send(Event::Offline("Reconnecting…".into()));
                }
            }
            Activity::Send(peer, body, when) => {
                let trace = Trace::new(&body);
                let Some(from) = me.clone() else {
                    trace.failed(events, &peer.id, when, "offline");
                    continue;
                };
                let Ok(bytes) = id.pack(&peer, from, body) else {
                    trace.failed(events, &peer.id, when, "pack failed");
                    continue;
                };
                let queue = queues.entry(peer.record.clone()).or_insert_with(|| {
                    let (tx, rx) = channel::channel(48);
                    workers.spawn(peer_sender(
                        api.clone(),
                        rc.clone(),
                        peer.record,
                        peer.id.clone(),
                        events.clone(),
                        rx,
                    ));
                    tx
                });
                if let Err(error) = queue.try_send(Outbound { bytes, trace, when }) {
                    error
                        .into_inner()
                        .trace
                        .failed(events, &peer.id, when, "peer queue rejected");
                }
            }
            _ => {}
        }
    }
    drop(queues);
    // Give the per-buddy senders a chance to deliver Sign Off before releasing the node.
    let _ = tokio::time::timeout(Duration::from_secs(3), async {
        while workers.join_next().await.is_some() {}
    })
    .await;
    Ok(())
}
async fn peer_sender(
    api: VeilidAPI,
    rc: RoutingContext,
    address: String,
    peer: String,
    events: mpsc::Sender<Event>,
    mut queue: channel::Receiver<Outbound>,
) {
    let Ok(key) = address.parse::<RecordKey>() else {
        return;
    };
    let mut route = None;
    let mut resolved_at = std::time::Instant::now();
    while let Some(Outbound { bytes, trace, when }) = queue.recv().await {
        // A sleeping buddy may return on a different route even if the old send still succeeds.
        if resolved_at.elapsed() > Duration::from_secs(60) {
            if let Some(r) = route.take() {
                let _ = api.release_private_route(r);
            }
            resolved_at = std::time::Instant::now();
        }
        for attempt in 0..2 {
            if route.is_none() {
                let resolved = async {
                    let _ = rc.open_dht_record(key.clone(), None, None).await?;
                    let val = rc
                        .get_dht_value(key.clone(), 0, true)
                        .await?
                        .ok_or_else(|| anyhow!("Buddy unavailable"))?;
                    Ok::<_, anyhow::Error>(api.import_remote_private_route(val.data().to_vec())?)
                }
                .await;
                match resolved {
                    Ok(r) => {
                        trace.log("route resolved");
                        route = Some(r);
                        resolved_at = std::time::Instant::now();
                    }
                    Err(e) => {
                        trace.failed(&events, &peer, when, &format!("route lookup failed: {e}"));
                        break;
                    }
                }
            }
            let r = route.as_ref().unwrap().clone();
            match rc
                .app_message(Target::RouteId(r.clone()), bytes.clone())
                .await
            {
                Ok(()) => {
                    trace.log("transport accepted");
                    break;
                }
                Err(e) => {
                    let _ = api.release_private_route(r);
                    route = None;
                    if attempt == 0
                        && matches!(
                            e,
                            VeilidAPIError::InvalidTarget { .. }
                                | VeilidAPIError::NoConnection { .. }
                        )
                    {
                        trace.log("route unreachable; resolving before resend");
                        continue;
                    }
                    trace.failed(&events, &peer, when, &format!("transport failed: {e}"));
                    break;
                }
            }
        }
    }
    if let Some(r) = route {
        let _ = api.release_private_route(r);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn wait_for<T>(link: &Link, select: impl Fn(Event) -> Option<T>) -> Result<T> {
        let deadline = Instant::now() + Duration::from_secs(180);
        loop {
            let event = link
                .events
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))?;
            match event {
                Event::Stopped(reason) => return Err(anyhow!("Veilid stopped: {reason}")),
                Event::Offline(ref reason) => eprintln!("{reason}"),
                _ => {}
            }
            if let Some(value) = select(event) {
                return Ok(value);
            }
        }
    }

    fn exchange_maximum_buddy_icon(alice: &Link, a: &Card, bob: &Link, b: &Card) -> Result<()> {
        use crate::{buddy_icons, icon_transfer, model::encode};

        // Fill a real animated GIF up to the byte limit with a legal comment extension.
        let mut icon = buddy_icons::bundled(1).bytes.to_vec();
        assert_eq!(icon.pop(), Some(0x3b));
        icon.extend_from_slice(&[0x21, 0xfe]);
        let block_space = buddy_icons::MAX_ICON_BYTES - icon.len() - 2;
        let blocks = block_space.div_ceil(256);
        let mut payload = block_space - blocks;
        for remaining in (1..=blocks).rev() {
            let length = payload / remaining;
            icon.push(length as u8);
            icon.resize(icon.len() + length, b' ');
            payload -= length;
        }
        icon.extend_from_slice(&[0x00, 0x3b]);
        assert_eq!(icon.len(), buddy_icons::MAX_ICON_BYTES);
        assert!(buddy_icons::decode(&icon)?.frames.len() > 1);

        let stored = encode(&icon);
        let mut received = icon_transfer::IconTransfers::default();
        assert!(alice.send(
            b,
            Body::Presence {
                profile: "My buddy icon".into(),
                away: None,
                away_style: None,
                style: Default::default(),
                icon: 0,
                show_icon: true,
                icon_hash: icon_transfer::stored_hash(Some(&stored)),
            }
        ));
        let advertised = wait_for(bob, |event| match event {
            Event::Incoming(Packet {
                from,
                body: Body::Presence { icon_hash, .. },
            }) if from.id == a.id => icon_hash,
            _ => None,
        })?;
        let request = received
            .advertise(&a.id, Some(&advertised), Instant::now())
            .unwrap();
        assert!(bob.send(a, request));
        let requested = wait_for(alice, |event| match event {
            Event::Incoming(Packet {
                from,
                body: Body::IconRequest(hash),
            }) if from.id == b.id => Some(hash),
            _ => None,
        })?;
        assert!(alice.send(b, icon_transfer::reply(&requested, Some(&stored)).unwrap()));
        let (hash, data) = wait_for(bob, |event| match event {
            Event::Incoming(Packet {
                from,
                body: Body::IconData { hash, data },
            }) if from.id == a.id => Some((hash, data)),
            _ => None,
        })?;
        assert!(received.receive(&a.id, &hash, &data));
        assert_eq!(received.icon(&a.id), Some(icon.as_slice()));
        Ok(())
    }

    #[test]
    #[ignore = "requires public Veilid connectivity"]
    fn public_network_exchange() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut alice = Link::start(
            dir.path().join("alice"),
            Identity::default(),
            "Test Alice".into(),
            None,
        );
        let mut bob = Link::start(
            dir.path().join("bob"),
            Identity::default(),
            "Test Bob".into(),
            None,
        );
        let online = |event| {
            if let Event::Online(card, _) = event {
                Some(card)
            } else {
                None
            }
        };
        let a = wait_for(&alice, online).map_err(|e| anyhow!("Alice did not come online: {e}"))?;
        eprintln!("Alice online");
        let b = wait_for(&bob, online).map_err(|e| anyhow!("Bob did not come online: {e}"))?;
        eprintln!("Bob online");
        alice.send(&b, Body::Request);
        wait_for(&bob, |e| {
            matches!(e,Event::Incoming(Packet{from,body:Body::Request}) if from.id==a.id)
                .then_some(())
        })?;
        eprintln!("Invite received");
        bob.send(&a, Body::Accept);
        wait_for(&alice, |e| {
            matches!(e,Event::Incoming(Packet{from,body:Body::Accept}) if from.id==b.id)
                .then_some(())
        })?;
        let id = crate::model::token();
        alice.send(
            &b,
            Body::Chat(crate::model::Note {
                id: id.clone(),
                text: "hello from the exchange test".into(),
                style: Default::default(),
                auto: false,
            }),
        );
        wait_for(&bob, |e| {
            matches!(e,Event::Incoming(Packet{body:Body::Chat(n),..}) if n.id==id).then_some(())
        })?;
        bob.send(&a, Body::Ack(id.clone()));
        wait_for(&alice, |e| {
            matches!(e,Event::Incoming(Packet{body:Body::Ack(ack),..}) if ack==id).then_some(())
        })?;
        exchange_maximum_buddy_icon(&alice, &a, &bob, &b)?;
        alice.stop();
        bob.stop();
        Ok(())
    }
    #[test]
    #[ignore = "requires public Veilid connectivity and persistent table storage"]
    fn restart_preserves_invite() -> Result<()> {
        let dir = tempfile::tempdir()?;
        use crate::{
            model::Settings,
            vault::{Existing, Vault},
        };
        let alice_dir = dir.path().join("alice");
        std::fs::create_dir_all(&alice_dir)?;
        let path = alice_dir.join("profile.json");
        let online = |event| {
            if let Event::Online(card, _) = event {
                Some(card)
            } else {
                None
            }
        };
        let mut friend = Link::start(
            dir.path().join("friend"),
            Identity::default(),
            "Friend".into(),
            None,
        );
        let buddy = wait_for(&friend, online)?;
        let mut prefs = Settings {
            name: "First name".into(),
            ..Default::default()
        };
        prefs.add(buddy.clone(), "Friends", true)?;
        std::fs::write(&path, serde_json::to_vec(&prefs)?)?;
        let mut issued = None::<Card>;
        let new_computer = dir.path().join("new-computer");
        std::fs::create_dir(&new_computer)?;
        let backup = dir.path().join("transfer.vaimbackup");
        for (name, location) in [
            ("First name", &alice_dir),
            ("Renamed", &alice_dir),
            ("Restored", &new_computer),
        ] {
            if location == &new_computer {
                let destination = location.join("profile.json");
                Vault::restore_backup(&backup, &destination, "local test password", false)?;
                prefs = Vault::unlock(&destination, "local test password", false)?.1;
            } else if issued.is_some() {
                let Existing::Legacy(old) = crate::vault::inspect(&path)? else {
                    anyhow::bail!("Expected old alpha profile")
                };
                Vault::create("local test password")?.0.save(&path, &old)?;
                prefs = Vault::unlock(&path, "local test password", false)?.1;
            }
            let mut link = Link::start(
                location.clone(),
                prefs.identity.clone(),
                name.into(),
                prefs.address_owner.clone(),
            );
            let (card, owner) = wait_for(&link, |event| match event {
                Event::Online(card, owner) => Some((card, owner)),
                _ => None,
            })?;
            prefs.address_owner = Some(owner);
            if let Some(original) = &issued {
                assert_eq!(
                    (&original.id, &original.encryption, &original.record),
                    (&card.id, &card.encryption, &card.record)
                );
                if location == &alice_dir {
                    Vault::unlock(&path, "local test password", false)?
                        .0
                        .export_backup(&backup, &prefs)?;
                } else {
                    assert!(prefs.buddies.contains_key(&buddy.id));
                    // The desktop sends presence pings every 15 seconds as routes propagate.
                    let deadline = Instant::now() + Duration::from_secs(180);
                    let mut next_ping = Instant::now();
                    loop {
                        let now = Instant::now();
                        anyhow::ensure!(
                            now < deadline,
                            "Original invite did not reach restored profile"
                        );
                        if now >= next_ping {
                            friend.send(original, Body::Ping);
                            next_ping = now + Duration::from_secs(15);
                        }
                        match link
                            .events
                            .recv_timeout(next_ping.min(deadline).saturating_duration_since(now))
                        {
                            Ok(Event::Incoming(Packet {
                                from,
                                body: Body::Ping,
                            })) if from.id == buddy.id => break,
                            Ok(Event::Stopped(reason)) => {
                                anyhow::bail!("Restored node stopped: {reason}")
                            }
                            Err(mpsc::RecvTimeoutError::Disconnected) => {
                                anyhow::bail!("Restored node disconnected")
                            }
                            _ => {}
                        }
                    }
                }
            } else {
                issued = Some(card);
            }
            link.stop();
            let deadline = Instant::now() + Duration::from_secs(30);
            loop {
                if let Event::Stopped(reason) = link
                    .events
                    .recv_timeout(deadline.saturating_duration_since(Instant::now()))?
                {
                    anyhow::ensure!(reason.is_empty(), "Shutdown failed: {reason}");
                    break;
                }
            }
        }
        friend.stop();
        Ok(())
    }
}
