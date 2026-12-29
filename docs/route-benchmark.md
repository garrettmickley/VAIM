# Comparing VAIM buddy routes offline

Run this from the VAIM checkout with the locked dependencies already cached.

```sh
cargo test --locked --offline --features offline-route-bench --bin vaim network::route_bench -- --nocapture --test-threads=1
```

The feature compiles Veilid's in-process mock and Tokio's controllable clock. The benchmark only exists in a test binary with that feature, and a desktop build with the feature fails at compile time. Cargo's `--offline` flag prevents dependency downloads. The mock is what prevents public Veilid traffic. The fixtures use temporary in-memory identities and synthetic records. They never read a VAIM profile.

The comparison prints CSV rows. It also runs regression checks for late and duplicate callbacks, watch cancellation, a lost notification followed by an invalid route, and an IM sent while failed presence probes are backing off.

## What changes in the application

Ordinary builds keep polling by default. Setting `VAIM_ROUTE_MODE=hybrid` for a desktop process opts into the experiment on sign-on. Unset it and restart VAIM to revert. A regular desktop sign-on still joins Veilid. The offline benchmark selects each mode internally and needs no environment variable.

* **Poll** uses the previous cache age of 60 seconds. VAIM refreshes on the first send after the route exceeds that age.
* **Hybrid** requests a watch on subkey zero when communicating with an accepted buddy. A watch request can succeed locally before remote nodes accept it. With recent signed presence and an outstanding request, VAIM allows a route to age up to five minutes. If presence stops for 45 seconds after a response, VAIM checks the route on the next send. Without responses or a watch request, the regular 60-second rule applies.
* **CacheOnly** is a test control using the same longer cache and presence checks without requesting watches.

The hybrid keeps the newest numbered route reported between sends and imports it locally on the next send. An empty change hint, a lost watch or an unusable route triggers a lookup. VAIM waits a minute before requesting a lost watch again. After a failed route lookup for a presence ping, it defers further probes for up to a minute. An IM bypasses that delay. The existing single retry on an invalid target or lost connection is still in effect. Buddy removal, blocking and sign-off end the outgoing worker after its final Bye. The worker cancels its watch and closes the record.

## How to read the experiment

The test calls VAIM's outbound route code with a mock reader and publisher. Each buddy has a separate record and route. It replays one virtual hour per buddy sequentially, then sums the counters. This measures application calls, not concurrent throughput. Every 15 seconds the test offers a probe. It models a presence response when the receiver observes a send on the current route. The mock can still accept old routes, so the harness withholds that response after a change until the destination changes. Silent buddies never respond.

For rotation tests, each buddy publishes a new route every ten minutes. Changes occur one second after a probe at five different offsets relative to the polling cycle. Recovery measures simulated seconds from publication until the first probe using a new route. The 14-second result is the time to the next scheduled probe in this trace. It does not predict Internet latency. A stale send counts an attempt to use the previous route, not a confirmed lost chat. The comparison omits recovery percentiles when entire route versions were skipped.

The clock lands exactly on the 60-second boundary. With the existing strict greater-than comparison, polling reads at 0, 75, 150 seconds and so on. Real scheduling varies. Watch requests and callbacks are separate counters from forced reads. Callbacks include deliberately dropped notifications and exclude teardown.

## Offline results with veilid-core 0.6.0

Each row aggregates one simulated hour per buddy. Read counts include cold starts. Recovery is the 95th percentile across changes in that scenario, in simulated seconds.

| Scenario | Buddies | Poll reads | Hybrid reads | Watch requests | Callbacks | Poll / hybrid recovery |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| Stable | 1 | 48 | 12 | 1 | 0 | — |
| Stable | 50 | 2,400 | 600 | 50 | 0 | — |
| Stable | 100 | 4,800 | 1,200 | 100 | 0 | — |
| Route changes every ten minutes | 10 | 480 | 70 | 10 | 60 | 74 / 14 |
| Same changes, notifications lack the value | 10 | 480 | 130 | 10 | 60 | 74 / 14 |
| Same changes, all notifications discarded | 10 | 480 | 130 | 10 | 60 | 74 / 44 |
| Route changes every 30 seconds | 10 | 480 | 10 | 10 | 1,200 | Skipped versions / 14 |
| One watch cancellation per buddy | 10 | 480 | 130 | 20 | 10 | — |
| Route exists but buddy never responds | 10 | 480 | 480 | 10 | 0 | — |
| Record exists but contains no route | 10 | 2,400 | 600 | 10 | 0 | — |

With 100 responsive buddies, the longer cache alone also produced 1,200 reads. All three modes sent 24,000 probes. The stable workload shows the benefit of caching, while route changes show the benefit of notifications. With ten buddies and 60 changes, both polling and the cache-only control sent 120 probes to old routes. The hybrid sent zero when notifications arrived and 120 when they were discarded. The empty-record result comes from the failed-lookup cooldown. A buddy who returns without a notification during that cooldown may take longer to reappear.

In the 30-second stress case the hybrid still processes 1,200 callbacks and imports the new routes. Polling missed 730 published route versions. Comparing the read counters alone would hide both costs.

## Limits

The mock skips distributed lookups, watch slot contention, lease renewals, background inspections, relay traffic and packet loss. It cannot estimate total network bytes, real CPU or battery savings. To measure those costs, repeat the workload on an isolated Veilid test network with private bootstrap nodes and public egress disabled. Compare bytes and CPU across all participating nodes over multiple renewal periods, along with receipt latency and recovery after sleep. Keep the public network out of synthetic load tests.

The legacy `restart_preserves_invite` test depends on Veilid's persistent table to recover the address owner from an old profile. The mock drops that table when the node shuts down. Use the separate saved-address restart check in this suite for the current profile path. The legacy test still requires a persistent backend.
