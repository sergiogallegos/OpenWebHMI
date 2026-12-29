# Month-sized historian query comparison

## Eight pens during writes on 2026-12-29

All three optimized storage trials finished within five seconds on the
Windows host described below. Each trial read **20,736,000 historical samples**
across eight 1 Hz tags over 30 days. All 16,000 returned averages matched
the expected timestamps, values and qualities. Distinct first samples
identify each pen. Every pen contains a Bad and a Stale interruption.

| Trial | Eight reads (s) | Committed samples | Commits entirely within all eight reads | Longest write (ms) | WAL size after reads (bytes) |
|---|---:|---:|---:|---:|---:|
| Fresh process | 2.508 | 2,572 | 2,536 | 5.17 | 23,677,672 |
| Warm repeat | 2.501 | 2,537 | 2,491 | 6.34 | 23,677,672 |
| Warm repeat | 2.509 | 2,586 | 2,541 | 7.16 | 23,793,032 |

Eight threads start together. Timing covers the first read start through
the last result, excluding setup and verification. The main thread calls
`write_sample` continuously for a ninth tag, one synchronous transaction per
sample. The harness counts the newly persisted rows after each trial.
The OS cache was uncontrolled. A fresh process does not establish cold
storage latency. An earlier run immediately after seeding recorded only
51 writes in 2.44 seconds and one write took 193 ms. The cause is unknown.

**The Medium profile remains unverified.** Sustained writes in the table
were about 1,000/s against the 2,500/s target. The fixture covers the eight
queried tags, well below the full 6.48 billion rows at that target. The
trial excludes recorder queues, gateway transport, chart rendering,
retention and crash recovery. The reference host and cold-cache trial are
still pending. See the [capacity plan](engine-and-capacity.md).

### Reproduce the eight-pen trial

From the repository root, use a fresh working directory for the generated
database and allow several GB of free space. The optimized build reproduces
the performance issue. The original whole-range grouping took 4.62, 5.56
and 4.91 seconds in the initial eight-reader trial before indexed reads
and distinct pen markers.

```powershell
cargo build --release --locked -p openwebhmi-historian --example month_trend
$example = (Resolve-Path target/release/examples/month_trend.exe).Path
$work = New-Item -ItemType Directory -Path (Join-Path $env:TEMP ([guid]::NewGuid().ToString()))
Push-Location $work.FullName
try {
    & $example seed-pens
    & $example pens
} finally {
    Pop-Location
}
```

The database remains in the working directory for repeat measurements.
The pens command checks the fixture identifier before opening it for writes.

### Storage behavior

File stores use SQLite WAL with FULL synchronization and eight read-only
connections. Each read holds one snapshot across dictionary lookup and all
buckets. Readers can delay checkpoint progress, so monitor WAL growth.
Use a writable local directory and the online backup API for live snapshots.
In-memory stores retain the single connection.

For ordinary ranges of up to 4,096 buckets, SQLite aggregates indexed time
ranges inside one transaction. A binary search locates each boundary using
the same floating-point division as the original implementation. Larger
limits use one grouped query to cap index seeks. Both paths still read
matching samples. Raw requests retain their SQL limit.

The separate single-tag debug fixture below took 3.352, 3.182 and 3.196
seconds after this change, with a **3.20 s median** and **9.16 MiB** peak
working set. Chrome again showed 498 Good readings and two gaps.

## Initial SQL downsampling on 2026-12-29

The same Windows debug fixture returned 500 verified averages in **7.43 seconds**
at the median, down 18% from 9.04 seconds. Peak working set fell 94% to
**10.42 MiB**. The pinned Node 24.22.1 run used the same host and Chrome
version as the baseline. A background file search overlapped the run, so
treat the timings as observations. Seeding took 9.32 seconds.

| Fresh query process | Read time (s) | Peak working set (MiB) | Process CPU time through verification (s) |
|---|---:|---:|---:|
| 1 | 7.431 | 10.42 | 7.83 |
| 2 | 7.430 | 10.41 | 7.72 |
| 3 | 7.035 | 10.41 | 7.38 |

Chrome replay again plotted 498 Good readings with two gaps and three
segments. The SQL query groups by time bucket and returns one row per
occupied bucket. SQLite still scans matching samples and can use temporary
storage for grouping and ordering. Numeric aggregates call Rust once per
sample inside SQLite to preserve JSON decoding and timestamp-ordered
floating-point arithmetic. At that stage the shared connection lock still serialized
reads and writes.

## Before SQL downsampling

On 2026-12-28 the debug historian took **9.04 seconds at the median** to
return 500 averages for one tag from 2,592,000 stored samples on Windows.
Peak process memory reached **167.46 MiB**. All three reads returned identical
values, timestamps and qualities. This is the reference measurement before
SQL downsampling.

| Fresh query process | Read time (s) | Peak working set (MiB) | Process CPU time through verification (s) |
|---|---:|---:|---:|
| 1 | 10.076 | 167.43 | 10.36 |
| 2 | 9.039 | 167.44 | 9.34 |
| 3 | 8.511 | 167.46 | 8.80 |

Bulk loading took 8.93 seconds and produced a 126,545,920-byte SQLite file.
The host ran Windows x64 10.0.26300 on an Intel Core i7-10750H with 12
logical CPUs and 63.8 GiB RAM. The build used Rust 1.100.0 with the default
historian features. Node 24.22.1 launched the trials.

## What the operator would see

Headless Chrome 159.0.8154.113 rendered the measured results through the
production Trend component. The check verified the positions of all 498
Good readings, two markers at the affected times and three separate line
segments. Neither interruption was connected across the gap.

The component currently asks for raw history. This isolated test fixes the
chart clock at the end of the fixture and supplies the measured averages
directly to the history callback. It verifies chart geometry and gap handling.
It does not exercise gateway transport, an end-to-end average request or
calendar labels.

## Reproduce the measurement

Use the pinned Rust and Node toolchains. Install workspace dependencies with
pnpm for the browser check. PowerShell 7 supplies the Windows process metrics.
The browser command uses local Chrome or `STATION_CHROME`.

```sh
cargo test --locked -p openwebhmi-historian --test store
cargo test --locked -p openwebhmi-historian --example month_trend
node --test scripts/test_month_trend_browser.ts
cargo build --locked -p openwebhmi-historian --example month_trend
node scripts/verify_month_trend.ts --browser > month.json
```

Omit `--browser` for storage checks alone. The launcher creates a temporary
SQLite database and removes it on exit. Run on an otherwise idle host and
keep build flags, machine, fixture version and cache conditions consistent
when comparing changes.

## Fixture and timing

`month-trend-v1` uses the historian's schema and a single bulk transaction.
It stores one sample per second for `station1/temperature`, starting at
1,700,000,000,000 ms since the Unix epoch. Integer values cycle from 0 to 99.
The inclusive query ends exactly 30 days after the start. The final stored
sample is one second before that endpoint.

Each of the 500 buckets spans 5,184 seconds. One Bad sample in bucket 120
and one Stale sample in bucket 370 interrupt otherwise Good data. The verifier
compares every timestamp, arithmetic mean and quality to independent expected
values using sums over complete cycles and partial cycles. Each of the three
processes must report identical results.

Elapsed time covers only `HistorianStore::read` with `Aggregation::Avg`.
Database open, verification, a separate row count and browser rendering are
outside that timer. Peak working set covers the entire query process through
verification. The database builder runs separately. Windows process metrics
are null on other platforms. Each query opens its own SQLite connection.
The OS file cache can retain data from seeding and earlier queries. These
runs do not establish cold-cache latency.

## Compatibility requirements for SQL downsampling

The store test counts rows as SQLite returns them. With 2,048 samples
and a seven-point request, every mode returned seven rows. The original
average query returned 2,048. The compatibility checks cover these rules.

- First and last retain the selected sample's quality. Numeric summaries
  and count propagate the worst quality, including an interruption followed
  by recovery.
- The upper endpoint belongs to the last bucket. Empty buckets are omitted.
  A simple integer rewrite changes some boundaries. For a span of 18 ms
  divided into 14 buckets, the current floating-point division places offset
  9 ms in bucket 6. Integer division gives bucket 7.

The [Medium workload](engine-and-capacity.md) calls for eight pens with 2,000
points each during ingestion. This single-tag test does not establish that
target, continuous retention, recorder throughput or recovery after power loss.
