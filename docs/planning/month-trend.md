# Month-sized historian query comparison

## SQL downsampling on 2026-12-29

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
floating-point arithmetic. The shared connection lock still serializes
reads and writes. Concurrent ingestion remains open.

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
