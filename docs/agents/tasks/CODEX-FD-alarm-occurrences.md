---
id: CODEX-FD
title: Persist alarm occurrence identity and coordinate acknowledgments
owner: codex
phase: 4
status: open
created: 2026-12-27
last-update: 2026-12-27 codex [GPT-6]
---

# CODEX-FD — Persist alarm occurrence identity and coordinate acknowledgments

## Brief

### Goal

Extend the alarm lifecycle after CF. Read CA, CE, CF, CU and the [approved review](../../../output/OpenWebHMI_Capability_Review.md) A02–03. CF preserves the existing wire format. This follow-up owns the compatible occurrence contract.

### Required behavior

- Give each occurrence an identity that survives gateway restart and distinguishes recurrence of the same definition. Persist activation, clear and acknowledgment independently with actor, timestamps and optional note.
- Update `crates/alarm-engine`, gateway authorization, `crates/protocol`, `packages/protocol-ts` and Runtime alarm controls together. Reject ambiguous, stale or unauthorized acknowledgments. Require an explicit compatibility and migration policy for historical journals and legacy clients.
- Publish the effective state and genuine signal context to authorized subscribers. Avoid synthetic good values and duplicate journal transitions.

### Acceptance and risks

Trip, clear before acknowledgment, trip again, restart and race two authorized sessions acknowledging the older occurrence. Prove one effective transition, matching active displays and an independent recurrence. Exercise denied access and journal failure. Preserve history through backup and restore. Shelving, routing and analytics stay with later work.

## Codex log

### 2026-12-27 23:58  codex [GPT-6]

Opened with maintainer approval following the capability review. Implementation and acceptance remain pending.

## Claude review

## Verdict
