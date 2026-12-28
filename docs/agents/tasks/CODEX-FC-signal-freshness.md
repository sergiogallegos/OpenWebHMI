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

## Claude review

## Verdict
