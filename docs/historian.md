# Historian Capacity And Retention

OpenWebHMI's current historian is a single SQLite database managed by `crates/historian`.
Disk use, backup time, query latency, durability and retention are the practical limits.
The accepted [engine and capacity plan](planning/engine-and-capacity.md) defines a
30-day selected-history target at 2,500 admitted samples/s for the Medium profile,
independent of its 50,000 live tags. The [batched writer trial](planning/month-trend.md#batched-ingestion)
covers a two-minute synthetic workload. Full profile validation remains open.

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
- Gateway shutdown stops subscriptions and waits for admitted batches.
  Upstream messages still waiting for admission can be lost. Process exit
  can lose queued work. The process-exit test checks acknowledged writes
  with the OS running and does not simulate physical power loss.

## Backup compatibility

Restore migrates a legacy snapshot in a temporary database before replacing
live history. Merge maps legacy rows to sequence zero. A matching tag,
timestamp and sequence keeps the destination row, including when the two
archives disagree on the value. Repeated imports preserve this behavior.

## Retention

The store exposes two explicit pruning primitives:

- `HistorianStore::prune_older_than(tag_path, cutoff_ms)`
- `HistorianStore::prune_to_max_rows(tag_path, max_rows)`

They are opt-in engine primitives. Default behavior remains no automatic pruning. Runtime policy wiring in the recorder and a Designer retention UI are separate follow-ups; regulated deployments should configure pruning conservatively and keep retention age at least twice the backup interval.

## Backup

`HistorianStore::backup_to_path()` snapshots the live database using SQLite's online backup API. `HistorianStore::restore_from_path()` replaces a live store from a backup snapshot, and `merge_from_path()` appends non-duplicate samples from another historian DB.

If retention is enabled operationally, take backups before pruning can remove data that still falls inside the required record-retention period.

## File Location

An active project writes `openwebhmi-history.sqlite` in the [gateway data directory](deployment/gateway-data.md) unless you set `--history-db`. For project backups, the historian SQLite file is exported as `historian.sqlite` inside the `.owhmi` archive. For local inspection, use SQLite tools against a stopped gateway or a copied online-backup snapshot, not the hot live file.
