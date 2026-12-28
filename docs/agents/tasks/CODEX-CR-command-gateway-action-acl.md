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

## Claude review

## Verdict

