---
id: CODEX-FD
title: Persist alarm occurrence identity and coordinate acknowledgments
owner: codex
phase: 4
status: in-progress
created: 2026-12-27
last-update: 2026-12-28 codex [GPT-6]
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

### 2026-12-28 01:04  codex [GPT-6]

Implemented project-scoped occurrence UUIDs, independent activation, normal and acknowledgment times, atomic SQLite state and transition writes, outstanding replay and exact-ID acknowledgment. See [migration and recovery](../../architecture.md#alarm-journal-migration-and-recovery). A good return to normal freezes the earlier trip's value while a new trip can activate. Runtime retains open trips even when they outnumber the completed-history limit. The gateway rejects anonymous, Viewer, definition-only, unknown and duplicate requests. Legacy history stays readable without inferred IDs.

Pre-fix tests reproduced dropped protocol IDs, missing station event IDs, a published acknowledgment after a forced SQLite failure and absent migration columns. Further regressions caught identical recovery snapshots rejected on restart, anonymous acknowledgment, hidden pending trips with a one-row limit and rejected notes disappearing. The station script uses disposable projects and simulated Rockwell data.

Windows checks passed for alarm-engine, protocol, backup and gateway, workspace formatting and Clippy, strict script typechecking, 320 TypeScript tests, typechecks and builds of the protocol, components, Runtime and Designer. The [station exercise](../../station-production.md) passed three consecutive runs in each mode. After restart two authenticated WebSocket callers raced on the older jam. One won and the other received `alarm.stale`. Two observers agreed. Chrome 159 Operator and Viewer profiles showed both trips and then only the recurrence. Eight journal transitions and three completed occurrences matched. The script sent both acknowledgment requests over WebSocket and checked the resulting displays in Chrome.

One earlier plain run timed out clearing low air and one earlier browser run timed out clearing the recurrent jam after both displays converged. The cause remains unconfirmed. Diagnostics now separate injector feedback from station event waits. Formal review, physical hardware and the broader shared pilot remain open. Restart the gateway after replacing the journal. CR command arbitration is next.

## Claude review

## Verdict
