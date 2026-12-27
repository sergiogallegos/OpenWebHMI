---
id: CODEX-EC
title: Prepare reproducible optional Python project environments
owner: codex
phase: 4
status: in-progress
created: 2026-09-29
last-update: 2026-12-26 codex [GPT-6]
---

# CODEX-EC — Prepare reproducible optional Python project environments

## Brief

### Goal

Make Python dependencies explicit, reproducible and deployable offline without making Python mandatory for basic projects.

### Context and dependencies

DX project metadata; EB execution identities/jobs; DO minimal profiles; DR immutable revisions and rollback; ED deployment preflight.

Authoritative contract: [project engineering plan](../../planning/project-engineering.md).
Read root/scoped AGENTS.md and VISION.md before implementation. This task must not
represent planning targets as implemented or validated capability.

### Files to create or modify

Project dependency schemas and scripting environment adapter; CLI/Designer preparation UI; gateway activation integration; existing project/scripting tests and deployment docs.

### Required behavior

- Specify Python version constraints, resolved dependency versions/hashes and target OS/architecture metadata. Select packaging tooling with compatibility/license evidence rather than adding competing package managers.
- Create managed per-project environments keyed by resolved dependency/runtime identity through an explicit preparation operation. Opening or validating a project never downloads or runs installation hooks.
- Recreate target environments rather than copying .venv. Offer offline wheel bundles with integrity metadata and interpreter requirements, plus explicit use of preprovisioned environments.
- Preflight missing/incompatible packages, interpreter and disk space before activation; bound preparation resources and clean partial failures. No silent network fallback for offline mode.
- Tie environment identity to published revisions; retain prior environments for rollback and in-flight jobs with a documented drain/cancel/cleanup policy.
- Keep dependency state and secrets outside source; track dependency declarations and locks. No interpreter or installer is required when scripting is disabled.

### Acceptance and validation

- [ ] No-Python open/validate/minimal-build fixture passes; explicit script checks report a missing interpreter clearly.
- [ ] Offline preparation succeeds on recorded supported targets and fails cleanly for wrong architecture, hash, interpreter, missing wheel and insufficient capacity.
- [ ] Preparation failure leaves active revision/environment intact; upgrade and rollback preserve correct job/environment identities.
- [ ] Deterministic tests use controlled local packages and no public registry; actual Windows/macOS/Linux native-wheel proof is recorded separately.
- [ ] No dependency lock drift beyond chosen tooling; applicable Rust/TS checks and inbound license gate pass.

Use existing test files, deterministic synchronization and ephemeral ports. Behavior
regressions must fail against the pre-fix code. Run checks appropriate to the change
and required workspace validation; record unperformed manual, OS and hardware checks.

### Out of scope

No bundled ML stack, global Python mutation, automatic package execution on open, general-purpose dependency registry or guarantee that arbitrary packages are sandboxed.

### Risks and boundaries

Coordinate shared contract changes with the listed owners before implementation.
Preserve existing formats and wire behavior or provide a paired migration. Never
claim a preview, sandbox, offline package or rollback guarantee without its evidence.

## Codex log

### 2026-12-26 20:16  codex [GPT-6]

Implemented [managed Linux releases](../../python-environments.md) for file-based projects. A reviewed source snapshot selects an environment keyed by the pinned target, interpreter binary and wheel lock. The gateway verifies it before opening drivers, blocks edits and passes the prepared interpreter to isolated workers. A separate smoke operation loads trusted modules explicitly.

Six environment tests passed three consecutive runs on Linux x86_64 with CPython 3.14.10 and pip 26.2.2. A local pure Python fixture wheel transformed Modbus simulator input 1234 into 2468, then 2469 after upgrade and 2468 after restart with the prior release. Confirmed disabled startup without an available interpreter and rejection of missing or altered inputs. The CLI plan, prepare, verify and smoke sequence passed. Workspace checks passed with 245 Rust tests (one hardware test ignored) and 225 frontend source tests.

This is local, restart-based activation. Designer integration, publication through DR, arbitrary external managed environments, job draining, native wheels, other operating systems and hardware remain open. The preparation budget checks available space and limits input sizes and tool time. There is no resource sandbox.

## Claude review

## Verdict
