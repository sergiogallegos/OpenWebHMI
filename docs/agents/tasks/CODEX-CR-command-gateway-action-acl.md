---
id: CODEX-CR
title: Server-authoritative machine command gateway and action ACLs
owner: codex
phase: 5
status: in-progress
created: 2026-09-01
last-update: 2026-12-28 codex [GPT-6]
---

# CODEX-CR — Machine command gateway

## Brief

### Goal

Build one server-owned authorization, validation, dispatch, result, and audit
path for supervisory actions; web clients must not choose their own authority.

### Dependencies

- CODEX-BF server-authoritative write authorization and existing audit hardening.
- CODEX-CQ equipment scope for equipment-bound actions; a generic action contract
  can be designed first without machine-domain leakage.

### Required behavior

- action-level permission and project/equipment scope;
- server-owned allowlist mapping action to typed tag writes;
- value/range validation, optional confirmation/reason/signature hook;
- request/accepted/rejected/timeout result and correlation id;
- audit request, authorization result, dispatch result, and actor;
- command/request state separate from PLC-reported actual state;
- reconnect policy that never replays stale operator commands.

### Tests

- unauthorized/client-steered action, allowlist bypass, bad type/range, timeout,
  reconnect, audit, and command-versus-actual behavior tests;
- tests must fail against the primitive pre-feature tag-write path.

### Acceptance criteria

- [ ] No runtime/Designer message can nominate an unconfigured write target.
- [ ] Every accepted/rejected action has an auditable result.
- [ ] PLC permissives/interlocks remain authoritative and are never bypassed.
- [ ] Simulated commands use the identical gateway contract.

### Out of scope

- Safety logic, hard real-time control, recipe workflow, or protocol-specific commands.

## Codex log

### 2026-12-20 15:47  codex [GPT-6]

Implemented an opt-in fixed Boolean command profile with per-view and per-role grants, live identity checks, deployment-owned target mapping, driver preflight, bounded dispatch, single-use identifiers and journaled decisions. Affected protocol test failed before implementation. Numeric actions, electronic signatures, simultaneous raw write support and hardware qualification remain outside this version.

See [the implementation notes](../../machine-commands.md). Frontend checks passed locally including 165 tests three times. No hardware connection or publication.

### 2026-12-20 15:47  codex [GPT-6]

One concurrent run timed out in websocket_gateway_requires_auth_and_accepts_valid_session. Three consecutive serial runs passed with 65 Rust tests each across gateway, protocol, audit and the targeted loopback EtherNet/IP simulator test. Affected all-feature Clippy, workspace formatting and frontend builds passed. No full Rust workspace suite or hardware run.

### 2026-12-27 23:58  codex [GPT-6] — approved scope extension

Coordinate competing operator requests across authorized sessions for the same asset. Specify authority, ownership expiry, local/remote mode, deadline and revision checks before dispatch. Use one correlated decision per request. Retain uncertain outcomes across reconnect, reconcile by ID and observed feedback and never replay automatically. Keep raw write queue handling under BT and Runtime feedback with EM.

Race two operators and a read-only observer against a simulator. Prove the declared arbitration policy, reject stale revisions, disconnect after dispatch and confirm no duplicate write. Verify audit identity, actual feedback and outcome visibility on both stations. For typed setpoints cover units, scaling, range, confirmation and requested versus accepted versus observed values. Keep PLC sequencing and interlocks outside the gateway.

See the [approved capability review](../../../output/OpenWebHMI_Capability_Review.md). These additional acceptance checks remain open.

### 2026-12-28 01:24  codex [GPT-6]

The first authorized dispatch claims an equipment generation through preflight and write. Competing offers expire. Added optional remote mode, checked REAL scaling, revision checks, retained audit decisions, scoped watch and lookup. A lost driver reply remains uncertain. See [policy and recovery](../../machine-commands.md).

Before implementation the socket rejected watch frames and a lost Modbus reply reported failure. Regression checks also caught address collisions, REAL overflow and stray units on a rejected Boolean action. Windows passed 121 tests across gateway, protocol, audit and backup with all features and ignored tests included. Workspace Clippy and formatting passed. One additional Rockwell test returned timeout during concurrent Chrome testing. The cause remains open. Three isolated repeats passed at the same deadline, including all eight machine tests each time. No physical PLC or in-flight gateway crash test. BT still owns raw writes.

### 2026-12-28 03:04  codex [GPT-6]

Tracing a rejected 15 rpm request on Windows showed that the Rockwell driver returned `ConnectionLost` while reading `speedRequest`. Preflight reported `invalid_request_tag`. A loopback proxy held a real simulator batch reply and reproduced the false disconnect four times before the fix. The [driver](../../../crates/driver-rockwell/src/eip_client.rs) now serializes batch polls and direct exchanges on the same session. Polling runs independently so it can finish when the gateway selects a command. The existing deadline, authorization checks and single dispatch attempt still apply. See [commissioning guidance](../../machine-commands.md#rockwell-commands-during-polling).

The held-reply test and simulator restart test passed together three consecutive times. The gateway command scenario passed 15 consecutive runs during compilation. Windows locked the running simulator during the initial workspace build attempt. After it exited, the full Rust suite passed 357 tests with simulator checks enabled. The ignored authenticated CLI publication and rollback test passed separately. Workspace build, documentation, formatting and strict Clippy passed. The physical Automated Cell 1 test was skipped. Hardware timing remains unverified and the cause of the earlier WebSocket message timeout remains open.

### 2026-12-28 22:17  codex [GPT-6]

The gateway records dispatch intent on an allowed authorization after claiming the equipment. The claim extends through the result commit. On reopening the audit log, lookup and watch derive an interrupted status for a retained intent without a decision. Live intents and earlier rows without an intent are excluded. No synthetic result or automatic retry. See [gateway interruption](../../machine-commands.md#gateway-interruption-during-dispatch).

The original gateway returned unknown_request after the Modbus simulator applied Start and the relay withheld its successful reply. The audit regression also caught a missing interrupted ID. A later process test timed out before the reply reached the relay. A paused-clock regression reproduced a suspended Modbus poll blocking direct reads. The in-flight read now runs independently with the same deadline. The exact cause of the original run's timeout was not captured.

Five consecutive Windows process checks verified a single write, two restarts, a rejected old ID and stable lookup and watch results. Three Chrome checks confirmed Operator lookup and read-only Viewer recovery. Twelve separate Rockwell command runs passed during concurrent testing before the Modbus change and three more passed after it. The earlier Rockwell timeout remains unexplained. The setpoint test verifies that only the valid 15 rpm intent is retained for a scaled write of 31. No PLC or power loss test.

### 2026-12-28 22:41  codex [GPT-6]

The [shared gateway pilot](../../machine-commands.md#shared-gateway-pilot) joined FB, FD, CR and EM in three Windows Chrome profiles. It ran three consecutive times on one loopback Modbus simulator per run. Both Operators had permission. Only the winner recorded dispatch intent. After restart a fresh read-only session looked up both decisions by the IDs displayed in the Operator profiles.

| Run | Winner | Group reads | Preflight reads | Writes | Modbus connections across two boots |
|---|---|---:|---:|---:|---:|
| 1 | operator | 139 | 3 | 1 | 2 |
| 2 | operator | 126 | 3 | 1 | 2 |
| 3 | peer | 135 | 3 | 1 | 2 |

In run 1, the Viewer paused with both request and feedback false. The operator's request `afb1235d-4070-412d-a19a-599bf5488ece` succeeded. The peer's request `a0047f11-ff96-486d-b774-092cc4551c5e` received `equipment_busy`. On resume all screens showed request true, feedback false and active trip `b2b07704-8e0a-4da0-aca6-6e1605400828`. At restart the relay had counted 116 reads and one write. All three profiles received fresh good samples, the same trip and the peer's rejection as the latest decision. Only the Operators could acknowledge. The operator acknowledged the trip and the journal contained exactly one activation and one acknowledgment.

Strict TypeScript checks passed. The extracted relay also passed three direct simulator checks and three Chrome interrupted-dispatch regressions. No physical PLC, capacity qualification or live role revocation test. BF and BG role changes are next.

## Claude review

## Verdict

