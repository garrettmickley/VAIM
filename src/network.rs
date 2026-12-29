use crate::model::{AddressOwner, Body, Card, Identity, Packet};
use anyhow::{anyhow, Result};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{mpsc, Arc},
    time::{Duration, Instant},
};
use tokio::sync::{broadcast, mpsc as channel};
use veilid_core::*;

#[cfg(all(feature = "offline-route-bench", not(test)))]
compile_error!("offline-route-bench is test-only. Build the desktop app without this feature.");

mod routes;
use routes::{BuddyRoute, Hints, RouteMode, Traffic};
#[cfg(all(test, feature = "offline-route-bench"))]
mod route_bench;

pub(crate) const PRESENCE_INTERVAL: Duration = Duration::from_secs(15);

pub enum Event {
    Online(Card, AddressOwner),
    Offline(String),
    PeerCount(u64),
    Incoming(Packet),
    SendFailed(String, String, std::time::Instant),
    Stopped(String),
}
#[derive(Clone)]
struct EventSender {
    tx: mpsc::Sender<Event>,
    wake: Option<eframe::egui::Context>,
}

impl EventSender {
    fn send(&self, event: Event) {
        if self.tx.send(event).is_ok() {
            if let Some(ctx) = &self.wake {
                ctx.request_repaint_of(eframe::egui::ViewportId::ROOT);
            }
        }
    }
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

    fn failed(&self, events: &EventSender, peer: &str, when: std::time::Instant, reason: &str) {
        self.log(reason);
        if let Some((id, false)) = &self.message {
            events.send(Event::SendFailed(peer.into(), id.clone(), when));
        }
    }
}

struct Outbound {
    bytes: Vec<u8>,
    trace: Trace,
    when: std::time::Instant,
    ping_deadline: Option<Instant>,
    traffic: Traffic,
    hints: Hints,
}

struct PeerQueue {
    tx: Option<channel::Sender<Outbound>>,
    worker: tokio::task::JoinHandle<()>,
    buddy: Card,
    hints: Hints,
}

fn ping_deadline(body: &Body, queued: Instant) -> Option<Instant> {
    matches!(body, Body::Ping).then(|| queued + PRESENCE_INTERVAL)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Lookup {
    Cached,
    Fresh,
}
pub(crate) type Command = (Card, Body, Instant, Lookup);

pub struct Link {
    pub events: mpsc::Receiver<Event>,
    commands: Option<channel::Sender<Command>>,
}
impl Link {
    pub fn start(
        dir: PathBuf,
        id: Identity,
        name: String,
        address: Option<AddressOwner>,
        wake: Option<eframe::egui::Context>,
    ) -> Self {
        let (tx, commands) = channel::channel(256);
        let (sender, rx) = mpsc::channel();
        let events = EventSender { tx: sender, wake };
        std::thread::spawn(move || {
            let result = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .map_err(anyhow::Error::from)
                .and_then(|rt| rt.block_on(run(dir, id, name, address, commands, events.clone())));
            events.send(Event::Stopped(
                result.err().map(|e| e.to_string()).unwrap_or_default(),
            ));
        });
        Self {
            events: rx,
            commands: Some(tx),
        }
    }
    #[cfg(test)]
    pub(crate) fn test_channel() -> (Self, channel::Receiver<Command>) {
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
        // A pending request or a repeated acceptance may refer to a buddy
        // that has already published a replacement route.
        let lookup = match body {
            Body::Request | Body::Accept => Lookup::Fresh,
            _ => Lookup::Cached,
        };
        self.enqueue(card, body, lookup)
    }
    pub fn resend(&self, card: &Card, body: Body) -> bool {
        self.enqueue(card, body, Lookup::Fresh)
    }
    fn enqueue(&self, card: &Card, body: Body, lookup: Lookup) -> bool {
        let trace = Trace::new(&body);
        let queued = self.commands.as_ref().is_some_and(|tx| {
            tx.try_send((card.clone(), body, Instant::now(), lookup))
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
struct Inbox {
    commands: channel::Receiver<Command>,
    updates: channel::UnboundedReceiver<VeilidUpdate>,
}

async fn run(
    dir: PathBuf,
    id: Identity,
    name: String,
    address: Option<AddressOwner>,
    commands: channel::Receiver<Command>,
    events: EventSender,
) -> Result<()> {
    let (updates, rx) = channel::unbounded_channel();
    let mut config = VeilidConfig::new("VAIM", "VAIM", "org", Some(&dir.to_string_lossy()), None);
    #[cfg(test)]
    {
        config.protected_store.always_use_insecure_storage = true;
    }
    config.namespace = id.card(String::new(), String::new()).id;
    let mode = RouteMode::configured();
    let api = api_startup(
        Arc::new(move |u| {
            if matches!(
                u,
                VeilidUpdate::RouteChange(_) | VeilidUpdate::AppMessage(_)
            ) || (mode == RouteMode::Hybrid && matches!(u, VeilidUpdate::ValueChange(_)))
            {
                let _ = updates.send(u);
            }
        }),
        config,
    )
    .await?;
    let inbox = Inbox {
        commands,
        updates: rx,
    };
    let result = serve(&api, id, name, address, &events, inbox, mode).await;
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
    Send(Command),
    Stop,
}
async fn serve(
    api: &VeilidAPI,
    id: Identity,
    name: String,
    mut address: Option<AddressOwner>,
    events: &EventSender,
    mut inbox: Inbox,
    mode: RouteMode,
) -> Result<()> {
    let rc = api.routing_context()?;
    api.attach().await?;
    let mut me = None;
    let mut route = None;
    let mut queues: HashMap<String, PeerQueue> = HashMap::new();
    let (dead_routes, _) = broadcast::channel(16);
    let mut last_peer_count = None;
    let mut was_ready = None;
    let refresh_interval = Duration::from_secs(5);
    let mut publish_retry_delay = refresh_interval;
    let mut next_publish = std::time::Instant::now();
    let mut tick = tokio::time::interval(refresh_interval);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        let action = tokio::select! {
            _ = tick.tick() => Activity::Refresh,
            Some(u) = inbox.updates.recv() => Activity::Update(u),
            cmd = inbox.commands.recv() => cmd.map_or(Activity::Stop, Activity::Send),
        };
        match action {
            Activity::Stop => break,
            Activity::Refresh => {
                // An empty condition returns the current attachment immediately. A full
                // state snapshot also copies the peer table and node configuration.
                let attachment = api
                    .wait_for_attachment_condition(Some(Default::default()), None)
                    .await?;
                let peer_count = u64::from(attachment.live_peer_count);
                if last_peer_count != Some(peer_count) {
                    last_peer_count = Some(peer_count);
                    events.send(Event::PeerCount(peer_count));
                }
                let previous_ready = was_ready.replace(attachment.public_internet_ready);
                if !attachment.public_internet_ready {
                    if previous_ready != Some(false) {
                        if let Some(r) = route.take() {
                            let _ = api.release_private_route(r);
                        }
                        me = None;
                        for queue in queues.values_mut() {
                            queue.tx.take();
                        }
                        next_publish = std::time::Instant::now();
                        publish_retry_delay = refresh_interval;
                        events.send(Event::Offline("Connecting".into()));
                    }
                } else if route.is_none() && std::time::Instant::now() >= next_publish {
                    match publish(api, &rc, address.as_ref()).await {
                        Ok((r, owner)) => {
                            publish_retry_delay = refresh_interval;
                            address = Some(owner.clone());
                            let card = id.card(owner.0.to_string(), name.clone());
                            route = Some(r);
                            me = Some(card.clone());
                            events.send(Event::Online(card, owner));
                        }
                        Err(e) => {
                            // Keep polling attachment while spacing out DHT writes and
                            // route allocations during a prolonged network failure.
                            next_publish = std::time::Instant::now() + publish_retry_delay;
                            publish_retry_delay =
                                (publish_retry_delay * 2).min(Duration::from_secs(60));
                            events.send(Event::Offline(format!("Reconnecting: {e}")));
                        }
                    }
                }
                queues.retain(|_, queue| !queue.worker.is_finished());
            }
            Activity::Update(VeilidUpdate::AppMessage(m))
                if me.is_some() && m.route_id().is_some() =>
            {
                if let Ok(packet) = id.unpack(m.message()) {
                    if mode == RouteMode::Hybrid && matches!(packet.body, Body::Presence { .. }) {
                        if let Some(queue) = queues.get_mut(&packet.from.record) {
                            if queue.buddy.id == packet.from.id
                                && queue.buddy.encryption == packet.from.encryption
                            {
                                queue.hints.presence();
                            }
                        }
                    }
                    Trace::new(&packet.body).log("received");
                    events.send(Event::Incoming(packet));
                }
            }
            Activity::Update(VeilidUpdate::ValueChange(change)) => {
                if let Some(queue) = queues.get_mut(&change.key.to_string()) {
                    queue.hints.changed(&change);
                }
            }
            Activity::Update(VeilidUpdate::RouteChange(c)) => {
                if !c.dead_remote_routes.is_empty() {
                    let _ = dead_routes.send(c.dead_remote_routes);
                }
                if route.as_ref().is_some_and(|r| c.dead_routes.contains(r)) {
                    route = None;
                    me = None;
                    for queue in queues.values_mut() {
                        queue.tx.take();
                    }
                    events.send(Event::Offline("Reconnecting…".into()));
                }
            }
            Activity::Send((peer, body, when, lookup)) => {
                let ping_deadline = ping_deadline(&body, when);
                if ping_deadline.is_some_and(|deadline| Instant::now() >= deadline) {
                    continue;
                }
                let trace = Trace::new(&body);
                let Some(from) = me.clone() else {
                    trace.failed(events, &peer.id, when, "offline");
                    continue;
                };
                if peer.record == from.record {
                    trace.failed(events, &peer.id, when, "own address");
                    continue;
                }
                let goodbye = matches!(body, Body::Bye);
                let traffic = match body {
                    Body::Request | Body::Bye => Traffic::InviteOrBye,
                    Body::Ping => Traffic::Probe,
                    _ => Traffic::Accepted,
                };
                let Ok(bytes) = id.pack(&peer, from, body) else {
                    trace.failed(events, &peer.id, when, "pack failed");
                    continue;
                };
                if queues
                    .get(&peer.record)
                    .is_none_or(|queue| queue.tx.is_none())
                {
                    // Veilid permits one watch per record. Finish the previous sender's
                    // close before a fast reconnect or re-add opens that record again.
                    let previous = queues.remove(&peer.record);
                    let (tx, rx) = channel::channel(48);
                    let api = api.clone();
                    let rc = rc.clone();
                    let events = events.clone();
                    let buddy = peer.clone();
                    let invalidations = dead_routes.subscribe();
                    let worker = tokio::spawn(async move {
                        if let Some(old) = previous {
                            let _ = old.worker.await;
                        }
                        peer_sender(api, rc, buddy, events, rx, mode, invalidations).await;
                    });
                    queues.insert(
                        peer.record.clone(),
                        PeerQueue {
                            tx: Some(tx),
                            worker,
                            buddy: peer.clone(),
                            hints: Hints::default(),
                        },
                    );
                }
                let queue = queues.get_mut(&peer.record).unwrap();
                if lookup == Lookup::Fresh {
                    queue.hints.refresh();
                }
                if let Ok(slot) = queue.tx.as_ref().unwrap().try_reserve() {
                    slot.send(Outbound {
                        bytes,
                        trace,
                        when,
                        ping_deadline,
                        traffic,
                        hints: std::mem::take(&mut queue.hints),
                    });
                } else {
                    trace.failed(events, &peer.id, when, "peer queue rejected");
                }
                // Buddy removal, blocking and sign-off all enqueue a final Bye.
                if goodbye {
                    queue.tx.take();
                }
            }
            _ => {}
        }
    }
    for queue in queues.values_mut() {
        queue.tx.take();
    }
    // Give the per-buddy senders a chance to deliver Sign Off before releasing the node.
    let _ = tokio::time::timeout(Duration::from_secs(3), async {
        for queue in queues.values_mut() {
            let _ = (&mut queue.worker).await;
        }
    })
    .await;
    for queue in queues.values() {
        queue.worker.abort();
    }
    Ok(())
}
async fn peer_sender(
    api: VeilidAPI,
    rc: RoutingContext,
    buddy: Card,
    events: EventSender,
    mut queue: channel::Receiver<Outbound>,
    mode: RouteMode,
    mut invalidations: broadcast::Receiver<Vec<RouteId>>,
) {
    let Ok(key) = buddy.record.parse::<RecordKey>() else {
        return;
    };
    let mut route = BuddyRoute::new(key, mode);
    while let Some(msg) = queue.recv().await {
        // Even an expired ping can carry a watch notification for the next IM.
        route.apply(&api, msg.hints);
        route.discard_dead(&api, &mut invalidations);
        if msg
            .ping_deadline
            .is_some_and(|deadline| Instant::now() >= deadline)
        {
            continue;
        }
        if let Err(reason) = route
            .send(&api, &rc, &msg.bytes, msg.traffic, &msg.trace)
            .await
        {
            msg.trace.failed(&events, &buddy.id, msg.when, reason);
        }
    }
    route.close(&api, &rc).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_queued_presence_probes_expire() {
        let now = Instant::now();
        assert_eq!(
            ping_deadline(&Body::Ping, now),
            Some(now + PRESENCE_INTERVAL)
        );
        for body in [
            Body::Request,
            Body::Accept,
            Body::Ack("received".into()),
            Body::Bye,
        ] {
            assert_eq!(ping_deadline(&body, now), None);
        }
    }

    #[test]
    fn network_event_is_queued_before_waking_the_buddy_list() {
        let (tx, rx) = mpsc::channel();
        let ctx = eframe::egui::Context::default();
        let (painted, repaint) = mpsc::channel();
        let rx = std::sync::Mutex::new(rx);
        ctx.set_request_repaint_callback(move |info| {
            assert_eq!(info.viewport_id, eframe::egui::ViewportId::ROOT);
            assert!(matches!(
                rx.lock().unwrap().try_recv(),
                Ok(Event::PeerCount(3))
            ));
            painted.send(()).unwrap();
        });
        EventSender {
            tx,
            wake: Some(ctx),
        }
        .send(Event::PeerCount(3));
        repaint.try_recv().expect("the sleeping UI needs to wake");
    }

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
            None,
        );
        let mut bob = Link::start(
            dir.path().join("bob"),
            Identity::default(),
            "Test Bob".into(),
            None,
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
                None,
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
