# Nine-station capacity baseline

On 2026-12-28 the debug gateway accepted **18,000 synthetic updates** in
each of four Windows loopback trials. All expected WebSocket updates arrived
in order with Good quality, correct values and no duplicates. All 2,000 final
gateway values matched. The historian committed **1,800 changes** from 200
selected paths per trial, with no sequence gaps or mismatches.

These are single short runs. The schedule was 1,800 updates/s before filtering.
The measured publication rates were 1,799.4–1,799.6/s. This baseline does
not certify an Edge, Standard or Medium profile.

| Node clients | Source ms | Startup drop counter | Node deliveries | Node p50 / p95 / p99 ms | Excluded timings |
|---|---:|---:|---:|---:|---:|
| 1 | 10,002.2 | 208 | 4,500 | 2 / 5 / 6 | 0 |
| 5 | 10,002.4 | 948 | 22,500 | 2 / 5 / 5 | 0 |
| 20 | 10,002.5 | 4,027 | 90,000 | 2 / 5 / 7 | 0 |
| 20 + Runtime | 10,003.2 | 4,342 | 90,000 | 2 / 5 / 7 | 206 |

All initial values arrived despite queue pressure on subscription. The gateway
drop counter increased **zero** times during each measured interval. The
browser trial excluded 206 negative Node clock deltas from percentiles.
Treat single-digit millisecond differences cautiously.

Headless Chrome displayed the initial zero and all nine changes with no
unavailable frames observed after startup. The median was 18 ms and the
maximum was 22 ms. With nine observations both p95 and p99 equal the maximum.

| Node clients | Tick lag p99 ms | CPU seconds | Peak RSS MiB | End private MiB | DB growth KiB | Drain ms | Raw verification ms |
|---|---:|---:|---:|---:|---:|---:|---:|
| 1 | 2.2 | 5.64 | 227.9 | 223.2 | 84 | 529 | 97 |
| 5 | 2.4 | 7.44 | 230.4 | 225.1 | 80 | 55 | 109 |
| 20 | 2.7 | 9.83 | 241.5 | 237.9 | 80 | 354 | 75 |
| 20 + Runtime | 3.2 | 10.91 | 240.6 | 235.5 | 80 | 56 | 73 |

The database grew by 45.5–47.8 bytes per recorded change over this small
fixture. Page allocation and indexing affect that ratio. Measure a month-sized
dataset separately before estimating retention or trend response time.

Host and tools were Windows x64 10.0.26300, Intel Core i7-10750H with 12
logical CPUs, 63.8 GiB RAM, Rust 1.100.0, default gateway features in debug,
Node 24.22.1 and Chrome 159.0.8154.113. The source, subscribers and browser
shared the host. No physical PLC, driver traffic, writes, alarms, native Linux,
burst recovery, restart, long soak or low-resource device was tested.

## Reproduce the trial

Use the repository toolchain and install the workspace dependencies with pnpm.
The Windows resource sampler needs PowerShell 7. The separate browser command
uses local Chrome or the executable specified by `STATION_CHROME`.

```sh
cargo test --locked -p openwebhmi-gateway --example capacity
node --test scripts/test_capacity_clients.ts scripts/test_capacity_browser.ts
cargo build --locked -p openwebhmi-gateway --example capacity
node scripts/verify_capacity.ts > matrix.json
node scripts/verify_capacity.ts --browser > browser.json
```

Each trial starts a fresh debug process and SQLite file, binds an ephemeral
loopback port and uses a temporary Viewer session. The launcher removes its
temporary project after exit. Keep console diagnostics on stderr separate from
the JSON reports. Compare runs on the same hardware and build with competing
workloads stopped.

## What the counters mean

- **Source.** The `nine-station-v1` fixture assigns tag index `i` to station
  `1 + i % 9`. It seeds 2,000 Good values at sequence zero, then schedules
  200 batches of 90 updates at 50 ms intervals. Each path changes nine times.
  The mix is 80% integers, 15% Booleans and 5% short strings. The synthetic
  driver timestamp identifies the pass even when Boolean values repeat.
  `published` measures the TagStore counter delta. Elapsed time includes the
  first interval. Tick lag measures how late the source started each batch.
- **Clients.** Each Node WebSocket watches 500 consecutive paths. Four windows
  cover all tags and repeat for subsequent clients. Every seed must arrive
  before the start signal. A full outbound queue can defer a snapshot until
  space returns. `seed_dropped` counts gateway drop events before start and
  `dropped` counts subsequent events through history verification. The client
  independently checks sequence gaps, duplicate and out-of-order deliveries,
  payloads, quality and final values. A missing terminal gets a bounded drain
  interval before unsubscribe and a ping barrier.
- **Timing.** Nearest-rank percentiles use the gateway observation timestamp
  and the first Node message callback per unique update. Millisecond clocks
  on the same host can disagree. `clockInversions` counts negative deltas
  excluded from timing. These updates still count toward delivery. The
  additional browser run loads the production Runtime bundle, waits for 12
  Good numeric displays and samples the first visible output for
  `station1/tag0` on animation frames. This estimates time to a rendering
  opportunity. Physical display latency and input responsiveness remain unmeasured.
- **Storage.** Every tenth path is numeric and recorded with a 1 ms minimum
  interval and zero deadband. The harness waits for 200 committed seeds,
  then checks 200 raw series for ordered values, timestamps and quality.
  Admission counts exclude seeds. Drain measures the wait for committed rows
  after publication, including polling. File growth covers the SQLite database
  alone. A successful read does not demonstrate power-loss durability.
- **Resources.** Windows snapshots cover only the Rust process. CPU is the
  difference in cumulative processor time from just before start through
  verification and client drain. Peak working set includes process startup.
  Other platforms report null resource snapshots.
