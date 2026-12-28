---
id: CODEX-DR
title: Add revision-checked drafts and atomic project publishing
owner: codex
phase: 4
status: in-progress
created: 2026-09-27
last-update: 2026-12-28 codex [GPT-6]
---

# CODEX-DR — Add revision-checked drafts and atomic project publishing

## Brief

### Goal

Prevent incomplete authoring work from silently changing operator runtime screens.

### Context and dependencies

BC/BR persistence safety; CC editor fixes; DM schema boundary; DN engine; DQ delivery integration.

Authoritative contract: [engine and capacity plan](../../planning/engine-and-capacity.md).
Read root/scoped AGENTS.md and VISION.md before implementation. This task must not
represent planning targets as measured product capability.

### Required behavior

- Define versioned draft, published revision, preview and rollback semantics with paired Rust/TS messages and project-format migration.
- Use optimistic revision checks for concurrent editors; show actionable conflicts without overwriting another editor silently.
- Validate a complete revision before atomic publish, authorize the action, journal its result, and let runtime clients switch coherently.
- Define crash/restart/backup behavior and compatibility for existing projects that currently save/hot-reload immediately; no PLC writes from a passive design preview.

### Acceptance and validation

- [ ] Two-editor conflicts, partial-save failures, unauthorized publish, crash recovery, rollback and old-project migration tests fail before the new behavior.
- [ ] Runtime keeps the prior published revision through incomplete/failed edits; publish switches all relevant artifacts together.
- [ ] Paired designer/runtime smoke and wire fixtures prove preview isolation and explicit result feedback.

Run checks proportionate to the changes plus required workspace validation.
Behavior regressions must demonstrably fail without their fix. Mechanical code
changes require compile and three consecutive existing-suite passes. Use existing
test files, deterministic synchronization and ephemeral ports. Record hardware,
browser and cross-platform checks that were not performed by name.

### Out of scope

Do not implement adjacent tasks under this task's completion claim. No clustering,
MES expansion, license change, unbounded queues, telemetry, stub drivers or broad
Cargo dependency update. Preserve existing project/wire compatibility or ship an
explicit paired migration. Do not claim a performance gain without measurement.

## Codex log

### 2026-09-27 15:32 codex [GPT-6] — open authoring scope addendum

The [agent authoring plan](../../planning/agent-authoring.md) adds external editors
and terminal agents as peer authoring clients. DX owns portable source/offline
schemas, DY the CLI/local service, DZ reconciliation and conflicts. Coordinate
shared format/validation with DM and browser delivery with DQ; DR remains the only
publication authority for both CLI and Designer. Original brief/status preserved;
no external-edit feature is implemented by this addendum.

### 2026-09-29 22:37 codex [GPT-6] — project engineering scope coordination

The [project engineering plan](../../planning/project-engineering.md) records
maintainer-directed scope clarification. Original brief and status are preserved.

Remain the sole publication authority for ED Designer/CLI workflows. Activation binds project revision to compatible prepared EC environment identity. Preparation failure preserves the prior revision; rollback/drain policy retains required environments and does not claim to reverse external side effects. No parallel publisher in ED.

### 2026-12-20 21:21  codex [GPT-6]

Implemented authenticated revision checks and SQLite publication for existing view titles and static Labels. Verified stale edits, permission denial, draft isolation, rollback, version-zero migration and injected journal failure. Local Chrome Designer and Runtime showed the staged, published and restored label. Three workspace runs passed (203 Rust and 205 frontend tests each). Full resource publication, script environments, rejection journaling, cross-platform, physical hardware and power-loss tests remain open.

### 2026-12-26 20:00  codex [GPT-6]

Extended the existing SQLite revision transaction to cover ordered views, tags and alarms on fixed device mappings. Verified recovery after journal failure, isolation from screen-only edits, rollback after reopening and a backup restore with inline tags and a pending draft. Linux workspace checks passed with 242 Rust tests (one hardware test ignored) and 225 frontend source tests. Services reload asynchronously. Power loss, rejection journaling and general project replacement remain open.

### 2026-12-26 20:07  codex [GPT-6]

Added a read-only Modbus input policy to the existing application revision transaction. The monitor accepts permutations within startup groups and an explicit polling interval. Verified a polling-only change notification, rejection of invalid mappings, store reopen and active configuration backup restoration. Fixed historian filtering of recovery to an unchanged value. Workspace tests passed on Linux with 244 Rust tests (one hardware test ignored) and 225 frontend source tests.

### 2026-12-27 23:35  codex [GPT-6]

Verified the CLI against a disposable authenticated gateway on Windows. The previous binary rejected pull. The revised binary passed three consecutive runs of all nine project protocol tests, including token and password login, overwrite and tampering protection, denied and stale submissions, pending draft preservation and administrator publication and rollback. Operator view reads confirmed the original, published and restored titles. Set `OWHMI_TEST_CLI` to the built executable and run `cargo test --locked -p openwebhmi-gateway --test project_protocol -- --include-ignored`. No external endpoint, browser, controller or full Rust workspace test.

### 2026-12-27 23:51  codex [GPT-6]

Exercised authenticated read-only reconciliation before and after stage, on competing edits and after administrator activation and rollback. Three consecutive Windows runs of the project protocol suite passed. The lost reply was injected separately at a local WebSocket test peer. An observed content match does not prove the identity of the author. No PLC operations were involved in the revision test.

### 2026-12-28 23:04  codex [GPT-6]

Added the standalone DraftAuthor role. The gateway restricts it to the
configured script-free project. The screen snapshot includes complete view
trees and bindings. Review omits rollback content. Only administrators can
publish or restore. Three Windows runs of
`node scripts/verify_shared_pilot.ts --draft-browser` verified CLI staging,
an unchanged Operator screen after reload, activation and rollback. The
journal attributed Stage to draft-bot and both other changes to admin.
Each run used a temporary Modbus simulator and recorded zero writes.

## Claude review

## Verdict
