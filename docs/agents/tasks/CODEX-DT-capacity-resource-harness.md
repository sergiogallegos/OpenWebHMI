---
id: CODEX-DT
title: Establish Edge Standard Medium capacity and resource evidence
owner: codex
phase: 4
status: in-progress
created: 2026-09-27
last-update: 2026-12-29 codex [GPT-6]
---

# CODEX-DT — Establish Edge Standard Medium capacity and resource evidence

## Brief

### Goal

Create a reproducible correctness-aware benchmark harness before optimization, then certify only the profiles actually proven.

### Context and dependencies

DL workload contract; CJ observability. Harness starts immediately; final profile evidence depends on DM–DS, BW/CB/CG, driver correctness, CK/CN.

Authoritative contract: [engine and capacity plan](../../planning/engine-and-capacity.md).
Read root/scoped AGENTS.md and VISION.md before implementation. This task must not
represent planning targets as measured product capability.

### Required behavior

- Version workload fixtures for 500/10K/50K active tags, real accepted updates, payload mix, alarms, writes, subscriptions and history admission rates.
- Separate engine-only, simulator/wire, physical PLC, storage and browser latency; count sequences/gaps and verify final states, quality, command results and admitted history.
- Report p50/p95/p99 latency, RSS/total process memory, CPU, queue age, drops, disk/WAL growth, storage-per-sample and query/restore time with environment/build metadata.
- Add month-sized preseeded datasets, 72-hour mixed-load soak, 60-second burst/recovery and real low-resource device runs; do not equate accelerated time with real-time endurance.
- Build a measured performance baseline in the repository before BW/CB/DS optimizations. Release profiling is allowed for this defined investigation; correctness suites remain debug.

### Acceptance and validation

- [ ] Deterministic fixture/count/unit tests fail for dropped/reordered samples or bad calculations; performance measurements do not introduce flaky wall-clock unit tests.
- [ ] Record baseline failures honestly; no target is declared supported without its workload, limits, data integrity and hardware evidence.
- [ ] Compare same workload/hardware/build configuration before and after changes; collect browser and gateway measurements independently.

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

### 2026-12-28 23:48  codex [GPT-6]

Recorded the [nine-station baseline](../../planning/nine-station-capacity.md)
for 2,000 synthetic tags on Windows loopback. Each run published 18,000
updates and verified 1,800 recorded changes. The 1/5/20-client runs and a
separate 20-client plus Chrome run had complete delivery. The first exploratory
run counted 4,383 gateway drops across startup and load. Splitting the counter
showed pressure during subscription and zero subsequent drops in the recorded
trials. A separate exploratory run stopped on clock inversion. The probe now
reports excluded timing samples independently of delivery integrity.

Three Rust example tests passed. Six Node controls passed three consecutive
runs, including a clock-inversion regression that failed before the change.
Strict script type checking and workspace pnpm typecheck, tests and builds
passed. Workspace Rust formatting, all-feature build, strict Clippy, tests
with simulator checks enabled and documentation passed. No production code changed.

DT remains in progress. The next CG comparison needs a month-sized query
baseline. Profile fixtures, alarms, commands, hardware, native Linux, storage
recovery, burst and endurance evidence remain open.

### 2026-12-28 23:55  codex [GPT-6]

Added a reproducible [one-tag month fixture](../../planning/month-trend.md)
under CG. A separate process bulk-loaded 2,592,000 SQLite rows. Three fresh
query processes returned the same 500 verified averages. Both example tests
and the browser trace controls passed. Cache state was uncontrolled. This
does not cover the eight-pen Medium workload, concurrent ingestion, native
Linux, physical devices, retention or endurance.

### 2026-12-29 10:40 codex [GPT-6]

The [eight-pen fixture](../../planning/month-trend.md) verifies 16,000
averages and counts committed writes during all eight concurrent reads.
Three optimized trials took 2.508, 2.501 and 2.509 seconds. Single-row
writes reached about 1,000/s in these runs. An earlier post-seed trial
recorded only 51 writes. No cold-cache, full Medium or recorder claim.

### 2026-12-29 12:09 codex [GPT-6]

The [combined trial](../../planning/month-trend.md#live-recording-during-maintenance)
uses the tag store, production recorder subscriptions, 100 synthetic tags,
eight simultaneous trend queries, retention, online copy and a subsequent
restore. The verifier checks the complete live sequence and the archived
prefix for each tag. A missing Bad transition fails the control. This
storage workload excludes real devices, WebSocket transport, browser
rendering, archive compression and the complete Medium installation.

### 2026-12-29 15:39 codex [GPT-6]

Added the [five-minute mixed workload](../../planning/month-trend.md#burst-recovery-under-continued-recording)
and independent JSON lines checker. On the Windows development machine,
eight concurrent trends took 1.708, 1.586 and 1.399 seconds. Backlog,
publisher scheduling, disk usage and restore observations are recorded.
The fixture uses 100 streaming tags and eight historical tags. Reference
hardware, cold-cache timing, the 72-hour soak and gateway workload remain
open.

## Claude review

## Verdict
