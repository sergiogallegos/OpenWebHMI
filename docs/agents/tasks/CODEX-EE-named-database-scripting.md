---
id: CODEX-EE
title: Add named project database access for Python scripts
owner: codex
phase: 5
status: in-progress
created: 2026-09-29
last-update: 2026-12-27 codex [GPT-6]
---

# CODEX-EE — Add named project database access for Python scripts

## Brief

### Goal

Provide optional bounded database integration for application scripts, starting with a project-owned local SQLite adapter.

### Context and dependencies

V1 foundation and EB jobs/capabilities; EC environments; CL/CI explicit database deferral; DR revisions; CO coordination where module-owned storage is involved.

Authoritative contract: [project engineering plan](../../planning/project-engineering.md).
Read root/scoped AGENTS.md and VISION.md before implementation. This task must not
represent planning targets as implemented or validated capability.

### Files to create or modify

Optional database service adapter and Python bridge; project connection/permission schema; Designer configuration/stubs; existing scripting/database tests and docs.

### Required behavior

- Use named connections, parameterized queries, explicit read/write grants and secret references; start with project-owned SQLite.
- Define bounded result/statement sizes, timeouts, transaction and cancellation semantics, connection lifecycle and migration/backup responsibilities.
- Keep internal auth/project/historian/audit stores unavailable as arbitrary script databases; data access to core services uses their authorized APIs.
- Expose identical text configuration and diagnostics to agents/Designer with explicit isolated database fixtures for script tests.
- Scope external database and outbound HTTP adapters separately after the local adapter; do not introduce storage dependencies into pure domain code.

### Acceptance and validation

- [x] Parameterized read/write fixture works against a temporary project-owned database; permission and transaction/cancellation tests pass.
- [x] Result limits, malformed parameters, denied paths, secret redaction and internal-database access rejection are tested.
- [ ] Agent-equivalent source edits survive Designer round trips; explicit tests cannot reach production data.
- [x] Optional feature build and required suites pass; deferred external adapters remain labelled deferred.

Use existing test files, deterministic synchronization and ephemeral ports. Behavior
regressions must fail against the pre-fix code. Run checks appropriate to the change
and required workspace validation; record unperformed manual, OS and hardware checks.

### Out of scope

No unrestricted internal gateway SQL, external DB fleet, general HTTP client, MES implementation or mandatory database service in the minimal engine.

### Risks and boundaries

Coordinate shared contract changes with the listed owners before implementation.
Preserve existing formats and wire behavior or provide a paired migration. Never
claim a preview, sandbox, offline package or rollback guarantee without its evidence.

## Codex log

### 2026-12-26 21:07  codex [GPT-6]

Added [optional Linux SQLite records](../../python-databases.md) for managed releases. Verified grants, parameter binding, rollback, cancellation before commit, limits, identity checks and rejected paths. Local SQLite rejects credentials and secret references. External adapters remain deferred.

Three consecutive Linux runs passed all 10 Python environment tests with simulated Modbus and Chromium. The handler recorded 1,234 L/min, live replacement read prior data, rollback retained three batches and authenticated CSV and PDF downloads included the original ID. Designer displayed grants. Offline mock records produced both formats without a database. The gateway without the feature rejected the declaration.

Workspace build, Clippy, formatting, docs and Rust tests passed (253 passed, one hardware test ignored). Workspace TypeScript checks, source tests (227) and builds passed. Editor source tests use mocks. Manual file round trips, full Designer diagnostic parity, Windows, native shell and hardware remain unverified. Backup, retention and schema changes require operator action.

### 2026-12-26 21:14  codex [GPT-6]

Added [offline maintenance](../../python-databases.md#offline-backup) for one managed SQLite connection on Linux. The CLI verifies the release and file identity, previews count-based pruning and restore, requires a matching review digest and saves the previous file before atomic replacement. Shared gateway locks remain held through outstanding database calls.

Three consecutive runs passed all 10 environment tests with loopback Modbus and Chromium. Backed up three batches, retained the newest, restored the original bytes, restored a missing database and reopened it in a pinned gateway to add a fourth record. Verified refusal while live or pinned, on stale review, failed recovery copy, orphan journals, bad checksum, damaged SQLite and mismatched identity. The Rust lock regression and orphan-journal test failed before their fixes.

Workspace build, Clippy, formatting, docs and Rust tests passed (254 passed, one Cell 1 test ignored). The scripting suite without default features passed 11 tests. Pyright passed for the CLI and scripting package. No Windows, physical hardware, manual Designer round trip or power-loss test. Maintenance requires a stopped gateway. Scheduling, schema migration and archive rotation remain separate.

### 2026-12-27 21:57  codex [GPT-6]

Windows now uses a regular lock file for the optional SQLite adapter. The shared lock remains held while releases are open and prevents exclusive maintenance until the last release closes. Unix keeps its directory lock for compatibility with the maintenance CLI. Three Windows database tests failed with access denied before the fix. Three consecutive runs of the 45 targeted gateway and scripting tests passed with `project-db`. Windows maintenance commands, managed database activation and the Designer round trip remain unverified.

## Claude review

## Verdict
