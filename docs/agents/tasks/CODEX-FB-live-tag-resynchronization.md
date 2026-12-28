---
id: CODEX-FB
title: Keep live tag snapshots and updates consistent across reconnects
owner: codex
phase: 4
status: in-progress
created: 2026-12-27
last-update: 2026-12-28 codex [GPT-6]
---

# CODEX-FB — Keep live tag snapshots and updates consistent across reconnects

## Brief

### Goal

Close the subscription handoff gap and recover lagged readers on a single gateway. Follow the [approved review](../../../output/OpenWebHMI_Capability_Review.md) G02–03 and [capacity plan](../../planning/engine-and-capacity.md). Coordinate with BG, BU, BZ, CB, FC and DT.

### Required behavior

- In `crates/tag-engine/src/lib.rs` capture the last snapshot and a receiver for subsequent values at one synchronization point. Preserve future-only subscriptions for other users.
- Wire `crates/gateway/src/server.rs` to deliver a consistent initial snapshot followed by ordered updates. Bound memory per reader. Explicitly signal or repair gaps after lag or outbound pressure. Do not hold a store lock while awaiting transport.
- In Runtime, invalidate old quality during reconnect until each subscribed path is refreshed. Restore subscriptions without replaying writes. Preserve existing Designer and wire compatibility.

### Acceptance and risks

Force one change during subscription setup with no subsequent update. Exercise an empty path, unsubscribe and resubscribe, a stalled reader beside a healthy reader, overflow and final-state convergence. Test with deterministic synchronization and an ephemeral gateway. Compare driver requests at one and ten clients under DT. Report skipped values and recovery behavior. Do not imply lossless event history from a latest-value stream. Alarm replay is separate under FD.

## Codex log

### 2026-12-27 23:58  codex [GPT-6]

Opened with maintainer approval following the capability review. Implementation and acceptance remain pending.

### 2026-12-28 00:01  codex [GPT-6]

Started the subscription handoff, reader isolation, reconnect and driver request checks on Windows. The Modbus fixture uses an ephemeral TCP endpoint and one fixed coil.

### 2026-12-28 00:04  codex [GPT-6] — Windows implementation and evidence

The gateway captures a snapshot and receiver under one lock. A lagged forwarder reserves outbound space and refreshes from the latest value. Unsubscribe waits for cancellation. Runtime invalidates cached feedback on disconnect, ignores orphan frames and gates writes to subscribed paths until good feedback returns. Numeric inputs discard pending edits on loss of feedback. No wire change.

The pre-fix handoff lost a single update, a full reader missed its final value and the 300-path test timed out. After the first handoff fix alone, the lagged test observed 1025 instead of 2048. Seven frontend regressions failed before implementation. Windows passed the four forwarding tests and two WebSocket regressions three consecutive times. A 300-tag snapshot with 16 KiB per value completed alongside a healthy reader. A burst of 2,048 updates converged to 2048, skipping 2,047 intermediate values. The separate [Modbus test](../../gateway-drivers.md#verify-shared-modbus-reads) counted three reads in three scan intervals at both one and ten subscribers over three runs. Counting is new instrumentation. The driver was already sharing acquisition.

Targeted Rust checks passed with incremental compilation disabled after a stale simulator build. Gateway library 22, integration 12, tag engine 10 and simulator library 2 tests passed, plus formatting and Clippy. Workspace TypeScript checks and tests passed including Runtime 75 and component library 98. Protocol, components, Runtime and Designer built. No full Rust workspace, physical device, cross-platform or full operator pilot run. Same-socket replacement still relies on message order. Freshness at the source remains separate under FC. Formal review remains pending.

## Claude review

## Verdict
