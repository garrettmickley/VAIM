use super::{Trace, PRESENCE_INTERVAL};
use anyhow::{anyhow, Result};
use std::time::Duration;
use tokio::time::Instant;
use veilid_core::{
    OpenDHTRecordOptions, RecordKey, RouteId, RoutingContext, Target, ValueData, ValueSeqNum,
    ValueSubkeyRangeSet, VeilidAPI, VeilidAPIError, VeilidValueChange,
};

const POLL_AGE: Duration = Duration::from_secs(60);
const WATCHED_AGE: Duration = Duration::from_secs(300);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RouteMode {
    Poll,
    Hybrid,
    // A control for the effect of longer caching alone. Never selectable in VAIM.
    #[cfg(all(test, feature = "offline-route-bench"))]
    CacheOnly,
}

impl RouteMode {
    pub(super) fn configured() -> Self {
        match std::env::var("VAIM_ROUTE_MODE").as_deref() {
            Ok("hybrid") => Self::Hybrid,
            _ => Self::Poll,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Traffic {
    Probe,
    Accepted,
    InviteOrBye,
}

// Keep at most the latest value per record between outbound packets. The
// callback never starts a read, even when several updates arrive together.
#[derive(Default)]
pub(super) struct Hints {
    presence: Option<Instant>,
    changed: Option<ValueData>,
    refresh: bool,
    lost: bool,
}

impl Hints {
    pub(super) fn refresh(&mut self) {
        self.refresh = true;
    }

    pub(super) fn presence(&mut self) {
        self.presence = Some(Instant::now());
    }

    pub(super) fn changed(&mut self, change: &VeilidValueChange) {
        self.lost |= change.count == 0 || change.subkeys.is_empty();
        if change.subkeys.first() == Some(0) {
            match &change.value {
                Some(value) if value.seq().is_some() => {
                    if self
                        .changed
                        .as_ref()
                        .is_none_or(|old| value.seq() > old.seq())
                    {
                        self.changed = Some(value.clone());
                    }
                }
                _ => self.refresh = true,
            }
        }
    }
}

#[cfg(all(test, feature = "offline-route-bench"))]
#[derive(Default)]
pub(super) struct Counts {
    pub reads: usize,
    pub watches: usize,
    pub sends: usize,
}

pub(super) struct BuddyRoute {
    key: RecordKey,
    mode: RouteMode,
    route: Option<RouteId>,
    seq: ValueSeqNum,
    resolved: Instant,
    last_presence: Option<Instant>,
    opened: bool,
    watch_requested: bool,
    retry_watch: Instant,
    probe_after: Option<Instant>,
    #[cfg(all(test, feature = "offline-route-bench"))]
    pub counts: Counts,
}

impl BuddyRoute {
    pub(super) fn new(key: RecordKey, mode: RouteMode) -> Self {
        let now = Instant::now();
        Self {
            key,
            mode,
            route: None,
            seq: ValueSeqNum::NONE,
            resolved: now,
            last_presence: None,
            opened: false,
            watch_requested: false,
            retry_watch: now,
            probe_after: None,
            #[cfg(all(test, feature = "offline-route-bench"))]
            counts: Counts::default(),
        }
    }

    fn invalidate(&mut self, api: &VeilidAPI) {
        if let Some(old) = self.route.take() {
            let _ = api.release_private_route(old);
        }
    }

    // Consume notifications before sending, including ones received while
    // a previous lookup was in flight. A lagged sender refreshes once.
    pub(super) fn discard_dead(
        &mut self,
        api: &VeilidAPI,
        updates: &mut tokio::sync::broadcast::Receiver<Vec<RouteId>>,
    ) {
        use tokio::sync::broadcast::error::TryRecvError;
        loop {
            match updates.try_recv() {
                Ok(ids) if self.route.as_ref().is_some_and(|r| ids.contains(r)) => {
                    self.invalidate(api)
                }
                Ok(_) => (),
                Err(TryRecvError::Lagged(_)) => self.invalidate(api),
                Err(_) => break,
            }
        }
    }

    pub(super) fn apply(&mut self, api: &VeilidAPI, hints: Hints) {
        if let Some(seen) = hints.presence {
            self.last_presence = Some(seen);
            self.probe_after = None;
        }
        if hints.lost {
            self.watch_requested = false;
            self.retry_watch = Instant::now() + POLL_AGE;
        }
        if hints.lost || hints.refresh {
            self.invalidate(api);
            self.probe_after = None;
        } else if let Some(value) = hints.changed {
            if self.watch_requested && value.seq() > self.seq {
                self.invalidate(api);
                self.probe_after = None;
                // Veilid can deliver subkey zero with the event. A failed local
                // import leaves the route empty, triggering the usual lookup.
                let _ = self.install(api, &value);
            }
        }
    }

    fn expired(&self) -> bool {
        // Veilid accepts the request locally before remote nodes grant it.
        // Extend the cache only while the buddy keeps answering our pings.
        #[cfg(all(test, feature = "offline-route-bench"))]
        let extend = self.watch_requested || self.mode == RouteMode::CacheOnly;
        #[cfg(not(all(test, feature = "offline-route-bench")))]
        let extend = self.watch_requested;
        if extend {
            if let Some(last) = self.last_presence {
                if last.elapsed() < PRESENCE_INTERVAL * 3 {
                    return self.resolved.elapsed() > WATCHED_AGE;
                }
                // A sleeping buddy may change routes even if the old send still succeeds.
                if last >= self.resolved {
                    return true;
                }
            }
        }
        self.resolved.elapsed() > POLL_AGE
    }

    async fn request_watch(&mut self, rc: &RoutingContext, traffic: Traffic) {
        if self.mode == RouteMode::Hybrid
            && traffic != Traffic::InviteOrBye
            && !self.watch_requested
            && Instant::now() >= self.retry_watch
        {
            #[cfg(all(test, feature = "offline-route-bench"))]
            {
                self.counts.watches += 1;
            }
            self.watch_requested = matches!(
                rc.watch_dht_values(
                    self.key.clone(),
                    Some(ValueSubkeyRangeSet::single(0)),
                    None,
                    None
                )
                .await,
                Ok(true)
            );
            self.retry_watch = Instant::now() + POLL_AGE;
        }
    }

    async fn resolve(
        &mut self,
        api: &VeilidAPI,
        rc: &RoutingContext,
        traffic: Traffic,
    ) -> Result<()> {
        let options = OpenDHTRecordOptions {
            rehydrate: Some(false),
        };
        let _ = rc
            .open_dht_record(self.key.clone(), None, Some(options))
            .await?;
        self.opened = true;
        self.request_watch(rc, traffic).await;
        #[cfg(all(test, feature = "offline-route-bench"))]
        {
            self.counts.reads += 1;
        }
        let value = rc
            .get_dht_value(self.key.clone(), 0, true)
            .await?
            .ok_or_else(|| anyhow!("Buddy unavailable"))?;
        self.install(api, &value)
    }

    fn install(&mut self, api: &VeilidAPI, value: &ValueData) -> Result<()> {
        anyhow::ensure!(value.seq() >= self.seq, "Outdated buddy route");
        self.route = Some(api.import_remote_private_route(value.data().to_vec())?);
        self.seq = value.seq();
        self.resolved = Instant::now();
        Ok(())
    }

    pub(super) async fn send(
        &mut self,
        api: &VeilidAPI,
        rc: &RoutingContext,
        bytes: &[u8],
        traffic: Traffic,
        trace: &Trace,
    ) -> Result<(), &'static str> {
        if traffic == Traffic::Probe && self.probe_after.is_some_and(|until| Instant::now() < until)
        {
            return Ok(());
        }
        if self.expired() {
            self.invalidate(api);
        }
        if self.route.is_some() {
            // An accepted invitation may already have a cached route from the request.
            self.request_watch(rc, traffic).await;
        }
        for attempt in 0..2 {
            if self.route.is_none() {
                if self.resolve(api, rc, traffic).await.is_err() {
                    if traffic == Traffic::Probe && self.mode != RouteMode::Poll {
                        self.probe_after = Some(Instant::now() + POLL_AGE);
                    }
                    return Err("route lookup failed");
                }
                self.probe_after = None;
                trace.log("route resolved");
            }
            let route = self.route.as_ref().unwrap().clone();
            #[cfg(all(test, feature = "offline-route-bench"))]
            {
                self.counts.sends += 1;
            }
            match rc.app_message(Target::RouteId(route), bytes.to_vec()).await {
                Ok(()) => {
                    trace.log("transport accepted");
                    return Ok(());
                }
                Err(e) => {
                    self.invalidate(api);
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
                    return Err("transport failed");
                }
            }
        }
        unreachable!()
    }

    pub(super) async fn close(&mut self, api: &VeilidAPI, rc: &RoutingContext) {
        self.invalidate(api);
        if self.watch_requested {
            let _ = rc.cancel_dht_watch(self.key.clone(), None).await;
        }
        if self.opened {
            let _ = rc.close_dht_record(self.key.clone()).await;
        }
    }
}
