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
    Incoming(Packet),
    Stopped(String),
}
pub struct Link {
    pub events: mpsc::Receiver<Event>,
    commands: Option<channel::Sender<(Card, Body)>>,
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
    pub fn stop(&mut self) {
        self.commands.take();
    }
    pub fn send(&self, card: &Card, body: Body) {
        if let Some(tx) = &self.commands {
            let _ = tx.try_send((card.clone(), body));
        }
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
    mut commands: channel::Receiver<(Card, Body)>,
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
    Send(Card, Body),
    Stop,
}
async fn serve(
    api: &VeilidAPI,
    id: Identity,
    name: String,
    mut address: Option<AddressOwner>,
    commands: &mut channel::Receiver<(Card, Body)>,
    events: &mpsc::Sender<Event>,
    inbox: &mut channel::UnboundedReceiver<VeilidUpdate>,
) -> Result<()> {
    let rc = api.routing_context()?;
    api.attach().await?;
    let mut me = None;
    let mut route = None;
    let mut queues = HashMap::new();
    let mut workers = tokio::task::JoinSet::new();
    let mut tick = tokio::time::interval(Duration::from_secs(5));
    loop {
        let action = tokio::select! {
            _ = tick.tick() => Activity::Refresh,
            Some(u) = inbox.recv() => Activity::Update(u),
            cmd = commands.recv() => cmd.map_or(Activity::Stop, |(c,b)| Activity::Send(c,b)),
        };
        match action {
            Activity::Stop => break,
            Activity::Refresh => {
                let attachment = api.get_state().await?.attachment;
                if !attachment.public_internet_ready {
                    if let Some(r) = route.take() {
                        let _ = api.release_private_route(r);
                    }
                    me = None;
                    queues.clear();
                    let _ = events.send(Event::Offline(format!(
                        "Connecting · {} peers",
                        attachment.live_peer_count
                    )));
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
            Activity::Send(peer, body) => {
                let Some(from) = me.clone() else { continue };
                let Ok(bytes) = id.pack(&peer, from, body) else {
                    continue;
                };
                let queue = queues.entry(peer.record.clone()).or_insert_with(|| {
                    let (tx, rx) = channel::channel(48);
                    workers.spawn(peer_sender(api.clone(), rc.clone(), peer.record, rx));
                    tx
                });
                let _ = queue.try_send(bytes);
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
    mut queue: channel::Receiver<Vec<u8>>,
) {
    let Ok(key) = address.parse::<RecordKey>() else {
        return;
    };
    let mut route = None;
    let mut resolved_at = std::time::Instant::now();
    while let Some(bytes) = queue.recv().await {
        // A sleeping buddy may return on a different route even if the old send still succeeds.
        if resolved_at.elapsed() > Duration::from_secs(60) {
            if let Some(r) = route.take() {
                let _ = api.release_private_route(r);
            }
            resolved_at = std::time::Instant::now();
        }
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
            route = resolved.ok();
        }
        if let Some(r) = route.clone() {
            if rc
                .app_message(Target::RouteId(r.clone()), bytes)
                .await
                .is_err()
            {
                let _ = api.release_private_route(r);
                route = None;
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
                text: "hello from the alpha test".into(),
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
