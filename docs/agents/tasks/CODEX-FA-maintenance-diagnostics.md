---
id: CODEX-FA
title: Reproduce gateway faults from read-only diagnostic reports
owner: codex
phase: 4
status: in-progress
created: 2026-12-26
last-update: 2026-12-29 codex [GPT-6]
---

# CODEX-FA — Reproduce gateway faults from read-only diagnostic reports

## Brief

### Goal

Let engineers and coding agents diagnose an application revision from the same documented report. Follow the [maintenance plan](../../planning/project-engineering.md#maintenance-from-a-reviewed-revision). Reuse CJ health signals, DR revision identity and ED target metadata.

### Required behavior

- Provide a versioned, bounded CLI report for an explicitly selected and authorized target. Include the active revision, observation time, driver health, signal quality changes and script failures. Mark unavailable inputs explicitly.
- Use an allowlist for exported fields. Exclude secrets, script source, raw production values and private endpoints. Keep reports local and provide a readable summary and structured diagnostics.
- Supply a documented offline fixture that reproduces a stale binding, shows how to prepare a candidate fix and checks recovery. Reuse DY validation. Keep activation and rollback under DR and ED.

### Acceptance and validation

Add deterministic tests for denied access, missing signals, stale revisions, redaction and bounded output. Demonstrate a failing fixture before the correction and recovery afterward. Verify no controller calls, script execution, alarm acknowledgment, deployment or other mutation during collection and offline replay. Record commands, revision IDs and observations with the fixture.

## Codex log

### 2026-12-26 18:43  codex [GPT-6]

Opened under the agent-first engineering direction. Implementation and validation remain pending.

### 2026-12-27 23:58  codex [GPT-6] — approved scope extension

Add an offline, read-only CLI query for the impact of a tag change. Return revision, stable resource IDs, reference type and source locations across views, bindings, alarms, historian configuration, commands, scripts and reports. Identify dynamic and unsupported references as unresolved. Keep private values and script text out of the report.

Seed references and unrelated similarly named tags. Verify exact matches, deterministic ordering, ambiguous paths, unresolved dynamic references and stale revisions. Prove the offline query opens no network connections, executes no scripts and makes no writes. Keep live collection separately authorized.

See the [approved capability review](../../../output/OpenWebHMI_Capability_Review.md). These additional acceptance checks remain open.

### 2026-12-28 04:01  codex [GPT-6]

Implemented [collection, impact queries and recovery](../../diagnostic-replay.md).
The WebSocket request checks project author rights, the deployed project, active
version and draft generation. Sampling holds the revision guard. The CLI emits
an endpoint and project fingerprint, anonymous slots, counters and fixed codes.
The local ED simulation profile UUID does not identify a running gateway.
No new dependency or write operation was added. Live Python release switching
rejects collection because its identity is separate from the editor token.

The pre-change CLI returned usage for diagnostics and the TypeScript parser
rejected the request. The authenticated gateway test now covers operator
denial, wrong project, stale generation, missing signals, no local report
file and unchanged project version. Three process runs against a disposable
Windows gateway reported one disconnected driver, one degraded or absent
signal and unavailable script metrics, without emitting test credentials,
private names or the endpoint. Reports stop at 256 drivers and 256 signals.

The offline extension returned six references and one Python review item
for `rockwell-1/Pressure` in phase1-demo at
`NHTeeZo-fTSa6lCg-Yh3hWuZDpkIB3EhmTG5suCfKPQ`.
It scans reviewed source only. External policies, mutable SQLite overlays
and general Python analysis remain outside the query. Tests cover duplicate
declarations, exact paths, stale pins, dynamic sources, output bounds, a
script execution sentinel and a loopback driver listener. The stale pump
fixture failed with `binding` before correction. The linked guide records
the exact commands and both candidate and baseline revision IDs. No physical
controller or non-Windows deployment was tested.

Windows passed the locked all-feature workspace build, Clippy with warnings
denied, formatting, Rust documentation and 380 workspace tests on rerun.
The first run hit a timeout in the existing scripting database concurrency
test. It passed three isolated reruns and the full rerun without changing
the budget. Both runs skipped the physical bench and the opt-in CLI test.
Three focused runs passed 11 checks each, including that CLI test. With
pnpm 12.14.0, recursive type checks, builds and 343 test executions passed
after rebuilding. Protocol tests include both source and compiled copies.

### 2026-12-29 15:33  codex [GPT-6]

Extended offline impact reports to retain the revision and unresolved
locations on missing tags. Recognized Python calls now distinguish simple
literal candidates from arguments requiring review. The pump specification
reports its pressure binding. Three regression tests failed before the fix.
All four impact tests then passed on Windows, including the generated pump.
Local source checks covered phase1-demo and kits 05–08. Python analysis
remains conservative and requires review.

## Claude review

## Verdict
