//! Only compiled with Veilid's in-process mock. Cargo --offline by itself
//! prevents dependency downloads but does not disable a real Veilid node.
use super::*;
use tokio::time::advance;

struct Node {
    api: VeilidAPI,
    rc: RoutingContext,
    changes: channel::UnboundedReceiver<Box<VeilidValueChange>>,
    messages: channel::UnboundedReceiver<RouteId>,
}

impl Node {
    async fn start() -> Result<Self> {
        let (changes_tx, changes) = channel::unbounded_channel();
        let (messages_tx, messages) = channel::unbounded_channel();
        let mut config = VeilidConfig::new("VAIM", "VAIM", "org", None, None);
        config.namespace = crate::model::token();
        let api = api_startup(
            Arc::new(move |update| match update {
                VeilidUpdate::ValueChange(change) => changes_tx.send(change).unwrap(),
                VeilidUpdate::AppMessage(msg) => {
                    messages_tx.send(msg.route_id().unwrap().clone()).unwrap();
                }
                _ => {}
            }),
            config,
        )
        .await?;
        api.attach().await?;
        let rc = api.routing_context()?;
        Ok(Self {
            api,
            rc,
            changes,
            messages,
        })
    }

    async fn record(&self) -> Result<RecordKey> {
        Ok(self
            .rc
            .create_dht_record(CRYPTO_KIND_VLD0, DHTSchema::dflt(1)?, None)
            .await?
            .key())
    }

    async fn publish(&self, key: &RecordKey) -> Result<()> {
        let route = self.api.new_private_route().await?;
        assert!(self
            .rc
            .set_dht_value(key.clone(), 0, route.blob, None)
            .await?
            .is_none());
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Case {
    Stable,
    Rotate,
    HintOnly,
    Churn,
    Dropped,
    Cancelled,
    Silent,
    Empty,
}

#[derive(Default, Debug)]
struct ResultRow {
    reads: usize,
    watches: usize,
    callbacks: usize,
    sends: usize,
    stale: usize,
    failed: usize,
    skipped: usize,
    recovery: Vec<u64>,
}

impl ResultRow {
    fn print(&mut self, case: Case, mode: RouteMode, buddies: usize) {
        self.recovery.sort_unstable();
        let percentile = |p: usize| {
            if self.recovery.is_empty() || self.skipped > 0 {
                return String::from("-");
            }
            self.recovery[(self.recovery.len() * p).div_ceil(100) - 1].to_string()
        };
        println!(
            "{case:?},{mode:?},{buddies},{},{},{},{},{},{},{},{},{}",
            self.reads,
            self.watches,
            self.callbacks,
            self.sends,
            self.stale,
            self.failed,
            self.skipped,
            percentile(50),
            percentile(95)
        );
    }
}

// Replay one hour with a paused clock. Each synthetic buddy has a separate
// record and route on the same mock publisher. A reply is modeled only for a
// dispatch to the latest route. The mock still accepts sends to older routes.
async fn replay(mode: RouteMode, case: Case, buddies: usize) -> Result<ResultRow> {
    let mut reader = Node::start().await?;
    let mut writer = Node::start().await?;
    let mut row = ResultRow::default();
    let tick = PRESENCE_INTERVAL.as_secs();
    let trace = Trace::new(&Body::Ping);
    for i in 0..buddies {
        let key = writer.record().await?;
        if case != Case::Empty {
            writer.publish(&key).await?;
        }
        let mut route = BuddyRoute::new(key.clone(), mode);
        let mut pending = Hints::default();
        let mut previous_id = None;
        let mut rotated = None;
        // Vary the phase of the change across the baseline's five ping cycle.
        let phase = (i as u64 % 5) * tick;
        for second in (0..3600).step_by(tick as usize) {
            route.apply(&reader.api, std::mem::take(&mut pending));
            let sends = route.counts.sends;
            if route
                .send(&reader.api, &reader.rc, &[0], Traffic::Probe, &trace)
                .await
                .is_err()
            {
                assert_eq!(case, Case::Empty);
                row.failed += 1;
            }
            if route.counts.sends > sends {
                let id = writer.messages.try_recv()?;
                if let Some(at) = rotated {
                    if previous_id.as_ref() == Some(&id) {
                        row.stale += 1;
                    } else {
                        row.recovery.push(second - at);
                        rotated = None;
                    }
                }
                previous_id = Some(id);
                if case != Case::Silent && rotated.is_none() {
                    pending.presence();
                }
            }
            advance(Duration::from_secs(1)).await;
            if (second % 600 == phase
                && matches!(case, Case::Rotate | Case::HintOnly | Case::Dropped))
                || (case == Case::Churn && second % 30 == 0)
            {
                row.skipped += usize::from(rotated.is_some());
                writer.publish(&key).await?;
                rotated = Some(second + 1);
            }
            if case == Case::Cancelled && second == 0 && mode == RouteMode::Hybrid {
                reader.rc.cancel_dht_watch(key.clone(), None).await?;
            }
            while let Ok(mut change) = reader.changes.try_recv() {
                assert_eq!(change.key, key);
                if case == Case::HintOnly {
                    change.value = None;
                }
                row.callbacks += 1;
                if case != Case::Dropped {
                    pending.changed(&change);
                }
            }
            advance(Duration::from_secs(tick - 1)).await;
        }
        row.skipped += usize::from(rotated.is_some());
        assert!(writer.messages.try_recv().is_err());
        row.reads += route.counts.reads;
        row.watches += route.counts.watches;
        row.sends += route.counts.sends;
        route.close(&reader.api, &reader.rc).await;
        // Explicit cancellation may send a final, empty change.
        while let Ok(change) = reader.changes.try_recv() {
            assert_eq!(change.count, 0);
        }
        writer.rc.close_dht_record(key).await?;
    }
    reader.api.shutdown().await;
    writer.api.shutdown().await;
    Ok(row)
}

#[tokio::test(start_paused = true)]
async fn offline_route_comparison() -> Result<()> {
    println!("case,mode,buddies,forced_reads,watch_requests,callbacks,app_sends,old_route_sends,failed_lookups,skipped_versions,p50_recovery_s,p95_recovery_s");
    for (case, n) in [
        (Case::Stable, 1),
        (Case::Stable, 50),
        (Case::Stable, 100),
        (Case::Rotate, 10),
        (Case::HintOnly, 10),
        (Case::Dropped, 10),
        (Case::Churn, 10),
        (Case::Cancelled, 10),
        (Case::Silent, 10),
        (Case::Empty, 10),
    ] {
        let mut poll = replay(RouteMode::Poll, case, n).await?;
        let mut hybrid = replay(RouteMode::Hybrid, case, n).await?;
        poll.print(case, RouteMode::Poll, n);
        if matches!(case, Case::Stable | Case::Rotate) {
            let mut cache = replay(RouteMode::CacheOnly, case, n).await?;
            cache.print(case, RouteMode::CacheOnly, n);
            assert_eq!(cache.watches, 0);
            assert_eq!(cache.sends, poll.sends);
            if case == Case::Stable {
                assert_eq!(cache.reads, hybrid.reads);
            } else {
                assert!(cache.stale > hybrid.stale);
            }
        }
        hybrid.print(case, RouteMode::Hybrid, n);
        assert_eq!(poll.watches, 0);
        assert_eq!(poll.callbacks, 0);
        assert_eq!(poll.reads, n * if case == Case::Empty { 240 } else { 48 });
        assert_eq!(hybrid.sends, poll.sends);
        assert_eq!(poll.sends, if case == Case::Empty { 0 } else { n * 240 });
        match case {
            Case::Stable => {
                assert_eq!(hybrid.watches, n);
                assert!(hybrid.reads < poll.reads);
            }
            Case::Rotate | Case::HintOnly | Case::Dropped => {
                assert_eq!(hybrid.callbacks, n * 6);
                assert_eq!(hybrid.recovery.len(), n * 6);
                assert!(hybrid.reads < poll.reads);
                if case != Case::Dropped {
                    assert_eq!(hybrid.stale, 0);
                    assert!(poll.stale > 0);
                } else {
                    assert!(hybrid.recovery.iter().all(|&s| s <= 45));
                }
            }
            Case::Churn => {
                assert!(poll.skipped > 0);
                assert_eq!(hybrid.skipped, 0);
                assert_eq!(hybrid.stale, 0);
                assert_eq!(hybrid.reads, n);
            }
            Case::Cancelled => {
                assert_eq!(hybrid.callbacks, n);
                assert_eq!(hybrid.watches, n * 2);
            }
            Case::Silent => assert_eq!(hybrid.reads, poll.reads),
            Case::Empty => assert!(hybrid.failed < poll.failed),
        }
    }
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn retry_uses_republished_route_before_poll_expiry() -> Result<()> {
    let reader = Node::start().await?;
    let mut writer = Node::start().await?;
    let key = writer.record().await?;
    writer.publish(&key).await?;
    let mut route = BuddyRoute::new(key.clone(), RouteMode::Poll);
    let trace = Trace::new(&Body::Request);
    route
        .send(&reader.api, &reader.rc, &[1], Traffic::InviteOrBye, &trace)
        .await
        .unwrap();
    let old = writer.messages.try_recv()?;
    writer.publish(&key).await?;
    advance(Duration::from_secs(12)).await;
    let mut hints = Hints::default();
    hints.refresh();
    route.apply(&reader.api, hints);
    route
        .send(&reader.api, &reader.rc, &[2], Traffic::Accepted, &trace)
        .await
        .unwrap();
    let current = writer.messages.try_recv()?;
    assert_ne!(current, old);
    assert_eq!(route.counts.reads, 2);

    let (tx, mut rx) = broadcast::channel(1);
    tx.send(vec![old.clone()]).unwrap();
    route.discard_dead(&reader.api, &mut rx);
    route
        .send(&reader.api, &reader.rc, &[3], Traffic::Accepted, &trace)
        .await
        .unwrap();
    assert_eq!(writer.messages.try_recv()?, current);
    assert_eq!(route.counts.reads, 2);
    // A missed batch of route notifications forces a refresh, even if
    // the remaining notification happened to concern another buddy.
    tx.send(vec![current.clone()]).unwrap();
    tx.send(vec![old]).unwrap();
    writer.publish(&key).await?;
    route.discard_dead(&reader.api, &mut rx);
    route
        .send(&reader.api, &reader.rc, &[4], Traffic::Accepted, &trace)
        .await
        .unwrap();
    assert_ne!(writer.messages.try_recv()?, current);
    assert_eq!(route.counts.reads, 3);
    route.close(&reader.api, &reader.rc).await;
    reader.api.shutdown().await;
    writer.api.shutdown().await;
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn watch_lifecycle_and_stale_callbacks() -> Result<()> {
    let mut reader = Node::start().await?;
    let mut writer = Node::start().await?;
    let key = writer.record().await?;
    writer.publish(&key).await?;
    let mut route = BuddyRoute::new(key.clone(), RouteMode::Hybrid);
    let trace = Trace::new(&Body::Ping);

    // The request can leave a usable cached route. Start watching on acceptance.
    route
        .send(&reader.api, &reader.rc, &[1], Traffic::InviteOrBye, &trace)
        .await
        .unwrap();
    let original = writer.messages.try_recv()?;
    assert_eq!(route.counts.watches, 0);
    route
        .send(&reader.api, &reader.rc, &[2], Traffic::Accepted, &trace)
        .await
        .unwrap();
    assert_eq!(route.counts.watches, 1);
    assert_eq!(writer.messages.try_recv()?, original);

    writer.publish(&key).await?;
    let first = reader.changes.try_recv()?;
    writer.publish(&key).await?;
    let second = reader.changes.try_recv()?;
    let mut hints = Hints::default();
    hints.changed(&second);
    hints.changed(&first);
    route.apply(&reader.api, hints);
    assert_eq!(route.counts.reads, 1);
    route
        .send(&reader.api, &reader.rc, &[3], Traffic::Accepted, &trace)
        .await
        .unwrap();
    let current = writer.messages.try_recv()?;
    assert_ne!(original, current);
    assert_eq!(route.counts.reads, 1);
    let mut hints = Hints::default();
    hints.changed(&first);
    hints.changed(&second);
    route.apply(&reader.api, hints);
    route
        .send(&reader.api, &reader.rc, &[4], Traffic::Probe, &trace)
        .await
        .unwrap();
    assert_eq!(writer.messages.try_recv()?, current);
    assert_eq!(route.counts.reads, 1);

    // Drop a notification and make Veilid report InvalidTarget on the old route.
    writer.publish(&key).await?;
    let _ = reader.changes.try_recv()?;
    reader.api.release_private_route(current.clone())?;
    route
        .send(&reader.api, &reader.rc, &[5], Traffic::Accepted, &trace)
        .await
        .unwrap();
    assert_ne!(writer.messages.try_recv()?, current);
    assert_eq!(route.counts.sends, 6, "one retry");
    assert_eq!(route.counts.reads, 2);

    route.close(&reader.api, &reader.rc).await;
    assert_eq!(reader.changes.try_recv()?.count, 0);
    writer.publish(&key).await?;
    assert!(reader.changes.try_recv().is_err());
    assert!(reader.rc.get_dht_value(key, 0, true).await.is_err());
    reader.api.shutdown().await;
    writer.api.shutdown().await;
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn failed_lookup_cooldown_only_defers_probes() -> Result<()> {
    let mut reader = Node::start().await?;
    let mut writer = Node::start().await?;
    let key = writer.record().await?;
    let mut route = BuddyRoute::new(key.clone(), RouteMode::Hybrid);
    let trace = Trace::new(&Body::Ping);
    assert!(route
        .send(&reader.api, &reader.rc, &[1], Traffic::Probe, &trace)
        .await
        .is_err());
    advance(PRESENCE_INTERVAL).await;
    route
        .send(&reader.api, &reader.rc, &[2], Traffic::Probe, &trace)
        .await
        .unwrap();
    assert_eq!(route.counts.reads, 1);
    writer.publish(&key).await?;
    // An IM bypasses the cooldown even when we lose the new-route callback.
    let _ = reader.changes.try_recv()?;
    route
        .send(&reader.api, &reader.rc, &[3], Traffic::Accepted, &trace)
        .await
        .unwrap();
    let _ = writer.messages.try_recv()?;
    assert_eq!(route.counts.reads, 2);
    route.close(&reader.api, &reader.rc).await;
    reader.api.shutdown().await;
    writer.api.shutdown().await;
    Ok(())
}

// A modern profile supplies its saved owner. The separate legacy migration
// test intentionally starts without one and requires persistent Veilid tables.
#[tokio::test]
async fn watched_buddy_restarts_with_saved_address() -> Result<()> {
    let mut reader = Node::start().await?;
    let mut writer = Node::start().await?;
    let (_, owner) = super::publish(&writer.api, &writer.rc, None).await?;
    let mut route = BuddyRoute::new(owner.0.clone(), RouteMode::Hybrid);
    let trace = Trace::new(&Body::Ping);
    route
        .send(&reader.api, &reader.rc, &[1], Traffic::Probe, &trace)
        .await
        .unwrap();
    let old = writer.messages.try_recv()?;
    writer.api.shutdown().await;

    let mut restarted = Node::start().await?;
    // The fresh node starts at sequence zero. Its first publication learns
    // the existing sequence from the conflict. serve retries on its next tick.
    let conflict = super::publish(&restarted.api, &restarted.rc, Some(&owner)).await;
    assert!(conflict.unwrap_err().to_string().contains("newer route"));
    assert!(reader.changes.try_recv().is_err());
    let (_, restored) = super::publish(&restarted.api, &restarted.rc, Some(&owner)).await?;
    assert_eq!(restored.0, owner.0);
    let change = reader.changes.try_recv()?;
    assert_eq!(change.key, owner.0);
    let mut pending = Hints::default();
    pending.changed(&change);
    route.apply(&reader.api, pending);
    route
        .send(&reader.api, &reader.rc, &[2], Traffic::Probe, &trace)
        .await
        .unwrap();
    assert_ne!(restarted.messages.try_recv()?, old);
    assert_eq!(route.counts.reads, 1);
    route.close(&reader.api, &reader.rc).await;
    reader.api.shutdown().await;
    restarted.api.shutdown().await;
    Ok(())
}
