---
id: CODEX-DS
title: Implement bounded durable historian ingestion and thirty-day retention
owner: codex
phase: 4
status: in-progress
created: 2026-09-27
last-update: 2026-12-29 codex [GPT-6]
---

# CODEX-DS — Implement bounded durable historian ingestion and thirty-day retention

## Brief

### Goal

Make SQLite historian ingestion/retention meet documented correctness contracts and test Medium feasibility before choosing another backend.

### Context and dependencies

DN service ports; CG bounded SQL aggregation/read owner; DT harness; BR atomic persistence and BV configured storage.

Authoritative contract: [engine and capacity plan](../../planning/engine-and-capacity.md).
Read root/scoped AGENTS.md and VISION.md before implementation. This task must not
represent planning targets as measured product capability.

### Required behavior

- Introduce a narrow storage interface and batched transaction writer with bounded queue/spool, explicit admission/durability acknowledgements and overload policy.
- Preserve quality/source timestamps and distinct same-tag samples sharing a millisecond; define migration from the current tag_id/timestamp key and test it.
- Wire opt-in age/size retention safely with independent alarm/audit policy, minimum free-space monitoring, backup coordination and explicit gap/failure signaling.
- Test numeric storage/index/partition alternatives only with before/after evidence. Do not lower fsync guarantees to pass benchmarks.
- Seed a 30-day-sized Medium dataset and report ingest/query/maintenance/restore/disk footprint. If SQLite fails, record evidence and a backend decision request; do not add QuestDB silently.

### Acceptance and validation

- [ ] Crash after acknowledged durability loses no accepted sample; power/process-failure approximation limits are documented.
- [ ] Disk full, slow disk, queue overflow, duplicate timestamp, retention boundary and concurrent query/backup tests prove explicit behavior.
- [ ] Run 2,500 samples/s sustained and 5,000/s burst plus the month-sized query gate on recorded hardware; failures remain visible and do not certify Medium support.

Run checks proportionate to the changes plus required workspace validation.
Behavior regressions must demonstrably fail without their fix. Mechanical code
changes require compile and three consecutive existing-suite passes. Use existing
test files, deterministic synchronization and ephemeral ports. Record hardware,
browser and cross-platform checks that were not performed by name.

### Out of scope

Do not implement adjacent tasks under this task's completion claim. No clustering,
MES expansion, license change, unbounded queues, telemetry, stub drivers or broad
Cargo dependency update. Preserve existing project/wire compatibility or ship an
explicit paired migration. Do not claim a performance gain without measurement.

## Codex log

### 2026-12-29 10:54 codex [GPT-6]

Implemented bounded admission, batch receipts, gateway drain and ordered
same-millisecond storage. The old key returned one row for three writes.
The migration test now covers reopen, pruning, legacy restore and mixed
archive merges. The initial restore path incorrectly accepted an unrelated
database. The guard test failed before validation and now preserves live data.

The [Windows benchmark](../../planning/month-trend.md#batched-ingestion)
recovered 150,000 and 300,000 samples across the two one-minute phases.
One burst read took 6.68 s. A child exited immediately after 64 commit
receipts and all rows survived. This tests process exit only. Queue limits,
slow storage, rollback and SQLite page exhaustion have deterministic checks.

The historian, backup and month example suites passed three runs, including
backup during a read. Workspace formatting, all-feature build, strict Clippy
and documentation passed. The default python3 alias timed out in the gateway
script test. Selecting Python 3.12 via OPENWEBHMI_PYTHON passed that test
three times and the Rust workspace run passed 429 tests with three ignored.
Both opt-in CLI tests then passed separately. The Rockwell bench stayed
offline.

Keep DS in progress for safe automatic retention, minimum free space, backup
coordination, explicit operational gap reporting and full reference-host
testing. The eight-pen fixture is much smaller than the 6.48 billion-row
Medium dataset. No physical power loss, hardware, browser or cross-platform
validation in this step.

### 2026-12-29 11:16 codex [GPT-6]

Added [gateway retention controls](../../historian.md#retention) for age,
rows per tag and minimum free bytes. All default to disabled. Each
transaction removes at most 4,096 rows per tag and shares the writer lock
with backup and restore. Large row limits can still require long index
scans. The volume probe uses fs2 0.4.3 (MIT or Apache-2.0) with the existing
libc and winapi versions. The final lockfile change only adds fs2 and its
historian reference.

Before implementation the CLI rejected the age flag, a low-space write
succeeded and the policy test deleted zero of two eligible samples. Three
runs of the historian, backup and focused gateway tests passed after the
changes. Tests cover cancellation, inactive tags, age equality, same-time
ordering, multiple cleanup passes, snapshot recovery, probe failure and
automatic recovery at the threshold.

The built gateway started three times on a disposable Windows project with
no devices. Age pruning kept two of three rows. An intentionally impossible
reserve paused row pruning. Restarting with an attainable reserve kept only
the newest row. No production database was opened. Physical disk exhaustion,
Linux, sustained live recording during backup and the full Medium workload
remain unverified. Logs flag missed samples. There is no durable gap journal.

Rust workspace formatting, all-feature build, strict Clippy, tests and
documentation passed with Python 3.12 selected for script workers. The
workspace run passed 435 tests. Both ignored CLI tests passed separately.
The isolated Rockwell hardware test was not run.

### 2026-12-29 12:09 codex [GPT-6]

Moved file backup to a dedicated read connection with one pinned SQLite
snapshot. The previous implementation failed the mid-copy writer test.
The new test commits a sample and prunes an earlier one while the copy is
in progress, then confirms the live and archived rows differ as expected.
The eight trend connections remain available. In-memory behavior is unchanged.

The old recorder lost all 128 publications in a deterministic immediate
shutdown test. Graceful shutdown now drains the pending broadcast count of
each subscription before awaiting the writer. It cannot recover overwritten
broadcasts or guarantee one cutoff across active publishers. The gateway's
shutdown deadline still applies. Added a successful commit count for the
benchmark. Five writes of one tag previously advanced the dictionary
sequence to five. Cached lookups now reuse the identifier and the write
transaction acquires the writer reservation before lookup.

See the [live recorder trial](../../planning/month-trend.md#live-recording-during-maintenance).
The source was synthetic and the fixture covered 100 streaming tags and
eight month-long query tags. Keep DS open for full-size retention, sustained
mixed load, storage pressure, durable gap reporting and physical recovery.

The final optimized trial verified 150,000 and 300,000 published samples
after reopening and 12,550 and 25,100 live samples after restore. The
eight trends finished together in 1.725 and 1.866 seconds. Each phase
removed 32,768 expired samples. The historian, backup and month_trend
tests passed three consecutive times.

### 2026-12-29 15:39 codex [GPT-6]

The [mixed recorder run](../../planning/month-trend.md#burst-recovery-under-continued-recording)
verified all 900,000 publications after reopening and 325,400 live rows
after snapshot restore. The burst left 26,849 uncommitted publications.
Observed backlog reached 32,548 and cleared 8.76 seconds into continued
baseline recording. Restore took 9.595 s with a sampled WAL peak of
1,106,557,872 bytes. Full-size retention, disk pressure and power failure
remain open.

## Claude review

## Verdict
