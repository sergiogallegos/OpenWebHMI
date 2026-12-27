---
id: CODEX-FB
title: Keep live tag snapshots and updates consistent across reconnects
owner: codex
phase: 4
status: open
created: 2026-12-27
last-update: 2026-12-27 codex [GPT-6]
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

## Claude review

## Verdict
