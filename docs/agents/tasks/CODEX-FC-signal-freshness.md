---
id: CODEX-FC
title: Propagate signal age and quality across acquisition and consumers
owner: codex
phase: 4
status: in-progress
created: 2026-12-27
last-update: 2026-12-28 codex [GPT-6]
---

# CODEX-FC — Propagate signal age and quality across acquisition and consumers

## Brief

### Goal

Distinguish stale input, failed input, valid zero and healthy unchanged data. Read FB, CE, DS and the [approved review](../../../output/OpenWebHMI_Capability_Review.md) T02, A01, H01 and U07.

### Required behavior

- Trace driver updates through `crates/gateway/src/project.rs` and TagStore. Preserve source timestamps when available and document server observation time separately. Define a configurable freshness policy for periodic sources and explicit health or refresh semantics for change-only sources.
- Propagate invalid quality to Runtime, alarms, script events and history. Preserve the last typed observation where meaningful. A diagnostic string, stale sample or lost connection must never be mistaken for a valid process value or false alarm clear.
- Define recovery, invalidation and clock-skew behavior. Keep the schema compatible and pair changes across Rust and TypeScript. Document opt-in configuration and default behavior.

### Acceptance and risks

Use virtual time to freeze a periodic source with the socket open, keep a healthy change-only value constant, lose a driver, then recover with the same value. Verify one quality transition per boundary and no invented zero or alarm clear. Check timestamp provenance, gaps and recovery across consumers. Include restart and unsubscribe tests. PLC interlocks and machine sequencing remain outside this task.

## Codex log

### 2026-12-27 23:58  codex [GPT-6]

Opened with maintainer approval following the capability review. Implementation and acceptance remain pending.

### 2026-12-28 00:40  codex [GPT-6]

Implemented [optional periodic expiry](../../gateway-drivers.md#monitor-signal-freshness), separate gateway and driver times, retained typed observations, alarm state protection, quality-aware history, Python samples and Runtime feedback. Initial regressions reproduced missed expiry, loss of typed zero, invalid alarm clears, lost timestamps and misleading trend continuity. WebSocket updates omit unsafe integer timestamps so browsers can still read the sample.

Windows validation covered the seven affected Rust packages with all features and ignored tests enabled, formatting, Clippy, TypeScript checks, builds and 315 frontend and protocol tests. Both Modbus integration tests passed three consecutive runs. An open connection delivered the same false coil before and after expiry to existing and late readers. Focused tests cover cold acquisition restart, subscription cancellation, aliases, skew, change-only silence and wrong-type alarm input. The WebSocket integer boundary and expanded cold-start case ran separately after the package suite.

Browser smoke, process-level restart and physical PLC validation remain open. History retains one sample per gateway millisecond per tag. A repeating source can mask a frozen PLC. CF still owns acknowledgment transitions and FD owns occurrence identity.

### 2026-12-28 22:01  codex [GPT-6]

Seven frontend regressions exposed misleading default or invalid readings. Gauge, ProgressBar and Indicator now identify unavailable, stale and bad feedback. Four ADS regressions caught lost notification timestamps and empty BOOL samples decoded as false. Both ADS transports preserve valid device times and reject malformed sizes. All 30 ADS tests passed three times with fixtures.

The [Windows simulator checks](../../gateway-drivers.md#monitor-signal-freshness) passed three consecutive process runs and three consecutive Chrome runs after correcting an overly strict timestamp assertion. Catch-up polls can share a scan millisecond. The check requires a later gateway recovery time and a subsequent advancing driver time. Two boots per process check verified cold subscriptions, late readers, unchanged zero recovery and six raw history points. Enabling expiry on the reference driver deliberately failed the check. Both connections use periodic Modbus. Change-only behavior has separate unit coverage. Chrome also checked a cold restart and source loss.

Windows passed 401 Rust workspace tests, the separately enabled CLI publication and rollback test, 410 frontend and protocol tests, builds, type checks, formatting, strict Clippy and Rust documentation. Physical PLC timing and the Automated Cell 1 bench remain unverified.

### 2026-12-28 23:30  codex [GPT-6]

Three Windows runs of `node scripts/cooling_plant.ts --quality` used the
built North Loop Viewer, a temporary gateway and a loopback OPC UA server.
All 13 readings became unavailable, including the genuine zero on pump B.
The same Viewer recovered all readings, a visible break in the supply trend
and separate supply loss and restoration events. Regression tests cover
short outages, same-millisecond recovery, partial data and missing valve
feedback. The browser retains up to 602 observations over five minutes.
No controller was connected.

### 2026-12-28 23:37  codex [GPT-6]

The PackML Viewer now requires a changing Good heartbeat on initial
connection and after heartbeat quality loss. A stalled heartbeat hides
counts even with a connected socket. Stopped equipment retains genuine
zero counts without suggesting movement. Three Windows Chrome runs
passed both the heartbeat stall and ADS/TCP interruption scenarios.
See BM for the fixture scope.

## Claude review

## Verdict
