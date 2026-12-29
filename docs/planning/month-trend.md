# Month-sized historian query comparison

## Burst recovery under continued recording

The recorder recovered all **900,000 publications** after graceful shutdown
and reopening. The backlog grew to 32,548 observed pending samples before
clearing **8.763 seconds** into continued baseline recording. All three
eight-pen reads met the five-second budget. To check the
[captured measurements](month-trend-mixed.jsonl) without rebuilding the fixture, run
`python scripts/check_month_trend.py mixed docs/planning/month-trend-mixed.jsonl`.

On 2026-12-29 the optimized Windows x64 run used Rust 1.100.0 with default
historian features on the working tree based on `a0bd4bf`. The host ran
Windows 10.0.26300 with an i7-10750H (six cores, twelve logical processors),
63.8 GiB RAM and NVMe storage. The fixture used 20,736,000 historical
samples and 32,768 expired rows. The OS cache was left intact.

| Phase | Duration | Scheduled samples/s | Eight trends (s) | Pending before tick p50 / p95 / p99 | Pending at phase end | Tick lateness p99 (ms) |
|---|---:|---:|---:|---:|---:|---:|
| Baseline | 120 s | 2,500 | 1.708 | 0 / 0 / 49 | 50 | 3.56 |
| Burst | 60 s | 5,000 | 1.586 | 0 / 14,193 / 24,293 | 26,849 | 3.57 |
| Recovery | 120 s | 2,500 | 1.399 | 0 / 14,968 / 30,649 | 50 | 3.53 |

During the burst the online copy took 6.100 s. The snapshot held 325,400
live rows and the running recorder had reached 355,901 by copy completion.
Retention removed all 32,768 expired rows in 0.550 s. The simultaneous
interval across the eight reads, pruning and backup lasted 546 ms.

Shutdown drained the last 50 publications in 8.63 ms. Restore took 9.595 s,
then the database reopened in 4.14 ms before verification. All 325,400 live
rows in the snapshot matched after restore. The WAL peaked at 199,276,192
observed bytes during backup and 1,106,557,872 during restore. Allow room
for both databases and restore scratch space. The largest simultaneous
file total was 3,340,823,472 bytes during restore, excluding the seed.

PowerShell sampled the process once per second. The last observation at
329.86 s showed 191.16 process CPU seconds, a 52.0 MiB peak working set and
48.3 MiB peak paged memory. These figures include setup and verification.

This storage trial excludes gateway transport, user commands, alarms,
browser rendering, physical controllers and power failure. A 72-hour
soak, cold-cache runs, disk pressure and the 6.48-billion-sample dataset
on the [Medium reference host](engine-and-capacity.md) remain open.

### Measurement method

`mixed` runs one recorder on one database for the entire five-minute
schedule. The 100 synthetic tags, quality transitions, historical pens
and retention policy follow the [short live trial](#live-recording-during-maintenance).
Every 20 ms the publisher samples the backlog before emitting another
50 or 100 updates. Pending work includes in-flight writes. Percentiles
use nearest rank. Tick lateness measures publisher scheduling delay.
It cannot establish acquisition latency or the age of an individual write.

Recovery time starts at the scheduled end of the burst. It ends at the
first tick with no pending publications while the baseline load continues.
Crossing a cumulative commit count alone could miss a delayed tag. If
the queue is already empty at the first check, this trial provides no
evidence of how fast a large backlog would drain.

Five seconds into each phase, eight concurrent readers request 2,000
averages each. Only the burst overlaps those reads with retention and
online backup. The harness checks every live stream after graceful shutdown,
compares the restored prefix per tag with the snapshot and checks all eight
historical series again after reopening. The snapshot can predate pruning.

The storage sampler observes file lengths at both endpoints and about every
50 ms during backup, restore and reopening with verification. Total bytes
sum the working database, its WAL and shared memory, and the backup with
sidecars at the same instant. Peaks can fall between samples. The source
fixture, filesystem allocation overhead and unrelated files are excluded.

### Repeat the mixed trial

Use PowerShell 7 from the repository root with at least 16 GiB free on the
test volume. Keep the host idle during the timed run. Each invocation leaves
the seed and JSON lines in a new directory under `target`.

```powershell
cargo build --locked --release -p openwebhmi-historian --example month_trend
if ($LASTEXITCODE) { throw 'Build failed' }
$example = (Resolve-Path target/release/examples/month_trend.exe).Path
$work = New-Item -ItemType Directory -Path "target/mixed-$([guid]::NewGuid())"
Push-Location $work.FullName
try {
    & $example seed-pens
    if ($LASTEXITCODE) { throw 'Seed failed' }
    & $example mixed > mixed.jsonl
    if ($LASTEXITCODE) { throw 'Recorder or data verification failed' }
} finally {
    Pop-Location
}
python scripts/check_month_trend.py mixed "$($work.FullName)/mixed.jsonl"
```

The checker returns 0 for consistent evidence within the measured budgets,
1 for a timing miss and 2 for malformed or inconsistent evidence. The Rust
process must also succeed. The checker reconciles the recorded measurements
without access to individual database rows. Use `live` in place of `mixed`
in both commands for the separate one-minute trials. CI runs deterministic
checks without imposing timing limits on shared runners.

## Live recording during maintenance

The Windows trial on 2026-12-29 fed synthetic acquisitions through
`TagStore::publish_driver` and the normal recorder subscriptions. It exercised
the SQLite historian directly. The measurements exclude driver transport,
the gateway WebSocket server, archive compression and browser rendering.

The final optimized run verified all **450,000 publications** after reopening
the store. Both phases deleted 32,768 expired rows and met the five-second
target for all eight trends together.

| Scheduled samples/s | Verified | Eight trends (s) | Prune (s) | Backup (s) | Live rows at snapshot → copy finish | Restored live rows | Restore (s) |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 2,500 | 150,000 | 1.725 | 0.584 | 7.103 | 12,550 → 30,301 | 12,550 | 11.759 |
| 5,000 | 300,000 | 1.866 | 0.589 | 6.843 | 25,100 → 59,301 | 25,100 | 10.473 |

Immediately before each tick the publisher sampled publications minus
successful commits. The largest observations were 1,246 and 2,700 samples.
This includes subscription backlog and in-flight writes. Sampling can miss
peaks. At publication stop, 50 and 100 samples remained respectively.
Graceful shutdown took 8.35 and 8.87 ms.

The WAL measured 106,382,552 and 202,539,232 bytes after concurrent work.
Allow additional space for restore. An earlier trial showed a roughly
1.09 GB WAL during restore and one restore took 36.33 s. Restore times
exclude reopening and verification. These one-minute phases do not
establish endurance or full Medium capacity.

### Reproduction

Use the optimized build and a **fresh** `seed-pens` database as described
[below](#reproduce-the-eight-pen-trial). In that directory run
`& $example live` before running `pens` or `batches`. Each phase starts
from a separate temporary copy. Leave at least 16 GiB free for this fixture
and its 10 GiB reserve. The source stays intact. Temporary databases and
their backups are discarded after verification.

The publisher schedules 50 or 100 updates every 20 ms for 3,000 ticks.
The first tick is immediate. The 100 tags have zero deadband and rate
limit. Every hundred observations per tag include a Bad update and
recovery. Bad updates must retain the previous value and driver timestamp.
The verifier checks each tag in gateway timestamp and sequence order for
the expected driver timestamps, values, qualities and sample counts.

Five seconds into each phase, a barrier starts eight independent trend
reads, one retention pass and one online backup. The trend fixture contains
20,736,000 samples. Each pen must return 2,000 correct averages including
both quality interruptions. Maintenance uses the historical fixture end
as its clock, with a 30-day limit and 4,096 extra expired samples on each
pen. The live publisher uses current gateway time. All ten operations must
overlap, and the live row count after the copy must exceed the snapshot's
count. After stopping publication, the trial drains the recorder, reopens
the database and verifies all live samples and removal of the expired rows.
It then restores the backup over the disposable copy and checks each
restored stream against the beginning of its publication sequence.

## Batched ingestion

On 2026-12-29 the optimized Windows writer committed and recovered **450,000
samples** across two one-minute phases. SQLite used WAL and FULL synchronization.
The table records the final trial on the host below without a concurrent build.
The first trial at each rate starts with a newly opened store. OS cache state
was uncontrolled. Both phases used the same seeded database after earlier trials.

| Scheduled samples/s | Acknowledged and checked after reopen | Elapsed (s) | Longest scheduled tick to final receipt (ms) | Three eight-pen reads (s) |
|---|---:|---:|---:|---|
| 2,500 | 150,000 | 59.984 | 80.3 | 1.852, 1.904, 1.669 |
| 5,000 | 300,000 | 59.985 | 96.1 | **6.677**, 4.803, 3.626 |

The first burst query missed the five-second target. All six reads verified
16,000 points each. The database file grew from 1,131,302,912 bytes before
these phases to 1,157,951,488 bytes after closing the writer. The difference
excludes transient WAL growth and does not establish a disk allowance.

Run `& $example batches` in the eight-pen working directory after
`seed-pens` using the optimized build instructions below. The harness offers
50 or 100 snapshots every 20 ms directly to the bounded recorder writer.
The first tick is immediate. Each group waits for its receipts, catching up
after delayed ticks. A rate here is the scheduled average, not a guarantee
for each 20 ms interval. A single synthetic tag uses ten distinct samples
per gateway millisecond and sequential driver timestamps. After each phase,
the harness reopens the file and checks every new timestamp, driver timestamp,
value, quality and sample order. A rejected admission or failed receipt stops
the run. This bypasses live tag broadcasts and filtering.

The first implementation sorted each bucket again for timestamp and sequence.
Its reads took 5.53–9.54 s. The revised plan streams ordered index ranges.
An earlier trial of the revised plan with other work on the host took
7.15, 4.79 and 3.55 s at baseline and 6.40, 2.72 and 2.80 s during burst.
The longest tick delay reached 1.60 s in that trial. Host conditions varied,
so the timing difference cannot be attributed solely to the query change.

The automated process-exit check terminates a child after 64 receipts
without running SQLite close handlers. Reopening verified the committed
rows. The disk-full test restricts SQLite page count. Neither check cuts
power or fills a physical drive.

The [Medium profile](engine-and-capacity.md) remains open. Eight 30-day pens
cover 20,736,000 historical rows. A full 30-day ingest dataset would contain
6.48 billion. The host had about 585 GiB free, below even the preliminary
830 GB operational allowance. Full retention, disk-pressure recovery,
production recorder throughput and a controlled cold-cache run remain open.
Investigate burst latency and a full-size reference-host trial before a
backend decision.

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

**Earlier single-sample comparison.** Sustained writes in the table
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
