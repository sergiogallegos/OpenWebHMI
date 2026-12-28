---
id: CODEX-EM
title: P0 Operator commands and permissive feedback
owner: codex
phase: 5
status: in-progress
created: 2026-12-20
last-update: 2026-12-28 codex [GPT-6]
---

# CODEX-EM — P0 Operator commands and permissive feedback

## Brief

### Goal

Pair Designer and runtime controls with CR and BF. Author request, independent PLC feedback, mode, role, permissive expressions, confirmation, timeout and audit policy. Provide Start, Stop, Reset, Home and guarded manual actions with disabled reasons.

### Acceptance and validation

Test denied roles, stale and missing tags, disconnected static targets, pending requests, rejection, timeout, duplicate requests and reconnect without replay (BT). Show actual state separately from acceptance. PLC owns interlocks and safety.

## Codex log

### 2026-12-20 15:18  codex [GPT-6]

MachineCommand resolves host actions, checks permissive and feedback quality, and presents host results independently. Static Button disconnect tests failed before the fix in both packs. Only the simulator supplies handlers. CR/BF authorization, audit, timeout enforcement, Home and live PLC integration remain open.

Workspace typecheck and build, build:cell and three consecutive frontend test runs (160 each) passed with the installed toolchain. Vite reported a chunk size warning. No hardware tests or publication.

### 2026-12-20 15:47  codex [GPT-6]

Connected runtime MachineCommand to single-use gateway offers and correlated results. Tested stale sockets, duplicate requests, timeout and independent feedback. The dedicated-login regression test failed before correcting the socket guard. Home, richer Designer policy authoring and physical equipment verification remain open.

See [the implementation notes](../../machine-commands.md). Frontend checks passed locally including 165 tests three times. No hardware connection or publication.

### 2026-12-28 01:24  codex [GPT-6]

Runtime reviews numeric setpoints and separates requested, accepted and actual values. Read-only sessions follow decisions. An open view retains unresolved IDs across transport loss for lookup without replay. Reload, sign-out and view closure end local tracking.

Windows passed 332 TypeScript tests, type checks and Runtime and Designer builds. Three consecutive Chrome checks with two Operators and one Viewer confirmed a single accepted setpoint, audit attribution and independent feedback. A separate concurrent Rockwell test timed out once as recorded under CR. Hardware, gateway crash during dispatch and general Designer policy authoring remain open.

### 2026-12-28 22:17  codex [GPT-6]

Runtime now identifies an interrupted gateway command as **Outcome unknown** and prompts the operator to check actual state. Four frontend regressions caught missing interruption guidance. A full run exposed a change to the generic station timeout message. Restored that message and reran all 414 frontend and protocol tests, type checks and builds successfully.

Three consecutive Windows [Chrome checks](../../machine-commands.md#gateway-interruption-during-dispatch) each observed one Start, automatic lookup of the original ID and independent false feedback after a forced process exit. A fresh Viewer profile recovered the same ID with Start disabled. The relay counted one applied write per run. Setpoint interruption used component and audit fixtures. Physical equipment, Home and broader policy authoring remain open.

## Claude review

## Verdict
