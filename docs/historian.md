# Historian Capacity And Retention

OpenWebHMI's current historian is a single SQLite database managed by `crates/historian`.
Disk use, backup time, query latency, durability and retention are the practical limits.
The accepted [engine and capacity plan](planning/engine-and-capacity.md) defines a
30-day selected-history target at 2,500 admitted samples/s for the Medium profile,
independent of its 50,000 live tags. The [combined recorder trial](planning/month-trend.md#live-recording-during-maintenance)
exercises the tag store, recorder, queries, pruning and backup together. Full profile validation remains open.

## Schema and upgrades

Back up the historian before upgrading. The first open of a legacy database
rebuilds `tag_history` in one transaction. Plan downtime and free space for
a second copy of the sample table plus SQLite journal files. Migration keeps
each existing row with sequence 0 and a null driver timestamp. Overwritten
historical samples cannot be recovered. Keep the pre-upgrade backup for
rollback because older binaries cannot honor the new ordering contract.

The primary key is now `(tag_id, ts_ms, sequence)`. Gateway publication
time remains the query clock. Multiple samples from one tag in the same
millisecond are appended in commit order, with input order preserved inside
each batch. Recorder samples also retain the optional driver observation
time in `driver_ts_ms`. The wire format stays unchanged. History clients
can receive multiple points with the same timestamp.

Quality changes bypass recorder rate and deadband filters. First and last aggregates report the selected sample’s quality. Numeric and count aggregates report the worst contributing quality, from bad through stale and uncertain to good. Retained values can contribute to a calculation during a gap. Check quality before interpreting results. Aggregation cannot recover missing transitions.

Each sample stores the key, optional source timestamp, a JSON `TagValue` string, and a quality string. A realistic sizing estimate is:

```text
bytes_per_sample = 8 tag_id + 8 ts_ms + sequence_bytes + source_time_bytes + value_json_bytes + quality_bytes + 16..32 SQLite btree overhead
```

Measure this overhead on the target storage layout and value distribution. The
capacity plan uses an illustrative 64–128 bytes/sample range; strings and JSON may
exceed it. No compression savings are assumed.

## Capacity

Use the [30-day sizing table](planning/engine-and-capacity.md#thirty-day-history-sizing)
for Edge, Standard and Medium workloads. At 2,500 samples/s, 30 days holds
6.48 billion samples: approximately 415–829 GB before operational reserves.
Recording every one of 50,000 tags at 1 Hz is a different workload: approximately
8.29–16.59 TB before reserves. GB/TB are decimal, not GiB/TiB.

Formula:

```text
samples = tag_count * samples_per_second * seconds
size_bytes = samples * estimated_bytes_per_sample
```

## Write Rate

The live recorder shares one queue across configured tags. Each tag waits
for its previous commit before advancing its rate and deadband filters.
The worker takes up to 256 pending samples per transaction without waiting
for a batch to fill. File stores use WAL and FULL synchronization. Direct
`write_sample` calls still commit individually. `write_batch` commits a slice
atomically on the calling thread.

- A successful `HistoryWriter::try_submit` returns a receipt for admission
  to volatile memory. The queue holds 4,096 pending entries plus one batch
  in flight. Payload sizes vary. There is no disk spool.
- `CommitReceipt::committed` succeeds only after SQLite commits. Dropping
  the receipt leaves the write queued. A transaction failure fails every
  receipt in that batch. Losing the worker leaves the outcome unknown.
- A full queue rejects the new sample. The recorder logs rejected samples,
  failed commits and subscriber lag. These can leave gaps. There is no
  automatic retry or synthesized gap point. A hot individual tag can lag
  its upstream broadcast even when the writer queue has space.
- Graceful shutdown asks each subscription to drain the publications pending
  when it observes the stop request, then waits for admitted batches. Stop
  publishers first for a common cutoff. Later publications, overwritten
  broadcasts, rejected samples and work beyond the gateway's shutdown
  deadline can be lost. Immediate abort and configuration removal do not
  drain the subscription. The process-exit test checks acknowledged writes
  with the OS running and does not simulate physical power loss.
- `RecorderHandle::committed_samples()` counts samples in successful commits
  since startup, including across configuration changes. Filters can omit
  publications, so a difference from publication count alone cannot identify
  data loss.

## Backup compatibility

Restore migrates a legacy snapshot in a temporary database before replacing
live history. Merge maps legacy rows to sequence zero. A matching tag,
timestamp and sequence keeps the destination row, including when the two
archives disagree on the value. Repeated imports preserve this behavior.

## Retention

Automatic pruning and the free-space guard are **off by default**. The
following flags apply to the entire process historian selected for a gateway
project, including tags that are no longer recorded. Each requires a positive
integer and either `--project` or `--python-release`. Alarm and audit records
have independent policies.

| Gateway option | Effect |
|---|---|
| `--history-retention-days 30` | Remove samples strictly older than 30 × 24 hours, using gateway publication time. Keep the exact cutoff. |
| `--history-max-rows-per-tag 2592000` | Keep the newest 2,592,000 samples of each tag. Within a millisecond, later sequence numbers take precedence. |
| `--history-min-free-bytes 10737418240` | Pause writes and pruning when available space on the historian volume falls below 10 GiB or the space check fails. |

When both deletion limits are active, a row must satisfy both to survive.
A row count limits samples rather than file bytes. At rates above 1 Hz or
during frequent quality changes, the example row cap can discard data less
than 30 days old. Omit the cap when the required retention period is fixed.

**Before enabling deletion**, verify a recoverable backup, the gateway clock
and the selected history path. A forward clock jump can expire samples early.
Restored rows are subject to the active policy on the next pass. Disable
retention before restoring older records that must remain available.

With the [gateway credentials](deployment/gateway-data.md#audit-key-and-session-secret)
already configured, this example enables a 30-day age limit and a free-space
guard without a row cap.

```powershell
openwebhmi-gateway --project "D:\Projects\line1\project.toml" --data-dir "C:\ProgramData\OpenWebHMI\Line1" --history-retention-days 30 --history-min-free-bytes 10737418240
```

The gateway starts its first pass after project initialization. A pass
uses one cutoff time and visits every tag in dictionary order. Each tag
transaction removes up to 4,096 oldest eligible samples. The writer lock
serializes that transaction with commits, merge and restore. It is released
between tags. A full deletion batch schedules another pass after one second.
Otherwise the next pass starts after one minute. Limits take effect gradually.
Finding a row boundary can scan the configured number of rows for that tag.
Measure write latency before using large row caps on busy installations.

### Low disk space and recovery

The guard checks available space before each write batch and maintenance
step. It also guards explicit pruning, merge and replacement, and checks
before migrating an existing legacy table. It does not reserve physical
blocks. Leave headroom for WAL, temporary files, backups and other processes.
Deleting rows can itself require WAL space. SQLite normally reuses freed
pages internally and the database file may stay the same size.

1. Watch for the gateway warning `historian writes and pruning paused`.
   Failed batches receive errors. Recording can have gaps, and rejected
   samples are not replayed. Reads and online backup remain available
   subject to underlying storage health.
2. Check the storage volume, permissions and available space. Restore free
   space independently. Never delete live SQLite journal or shared-memory
   files. Do not rely on pruning to clear the low-space condition.
3. At or above the threshold, the next successful check resumes operation
   automatically. Look for `historian writes and pruning resumed` at info
   level and verify new timestamps. Preserve the affected time interval
   for investigation.

## Backup

`HistorianStore::backup_to_path()` snapshots the live database using SQLite's online backup API. `HistorianStore::restore_from_path()` replaces a live store from a backup snapshot, and `merge_from_path()` appends non-duplicate samples from another historian DB.

File-backed online backup uses a dedicated read-only connection and holds
one SQLite snapshot while copying pages. The eight trend connections and
writer remain available. Concurrent commits and pruning after that snapshot
are excluded from the archive. In-memory backup still shares its connection
with writes. A long-running snapshot can keep WAL pages in use, so leave
space for both the copy and new journal entries.

Schedule backups before retention removes data that must be archived.
The gateway does not require a successful backup before pruning.

## File Location

An active project writes `openwebhmi-history.sqlite` in the [gateway data directory](deployment/gateway-data.md) unless you set `--history-db`. For project backups, the historian SQLite file is exported as `historian.sqlite` inside the `.owhmi` archive. For local inspection, use SQLite tools against a stopped gateway or a copied online-backup snapshot, not the hot live file.
