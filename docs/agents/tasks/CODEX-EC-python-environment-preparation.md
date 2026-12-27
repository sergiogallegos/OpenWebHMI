---
id: CODEX-EC
title: Prepare reproducible optional Python project environments
owner: codex
phase: 4
status: in-progress
created: 2026-09-29
last-update: 2026-12-27 codex [GPT-6]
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

### 2026-12-26 20:50  codex [GPT-6]

Added opt-in [live Python activation](../../python-environments.md#publish-and-roll-back-live-on-linux) for Linux release stores. The gateway checks the local owner, selection generation, reviewed release, non-Python configuration, environment integrity and module readiness. Prepared handlers subscribe after the old supervisors stop. The gateway refuses cutover while reports are queued or running. Completed artifacts are discarded on success.

Three consecutive runs of all eight environment tests passed with a disposable gateway, Modbus simulator and Chromium. A worker changed from 2468 to 2469 after live dependency replacement. Restart recovered the selected release and live rollback restored 2468. Tests rejected incompatible input addresses, stale generations, missing imports, absent handlers and a missing report entry point. The simulator teardown now uses SIGTERM after a background run ignored SIGINT.

Workspace formatting, build, Clippy, Rust docs, 249 Rust tests (one hardware test ignored), frontend checks and builds, 227 frontend source tests, script typechecking and Pyright passed. The clean source snapshot passes the license self-test. Six local ignored station-diff images still trigger the working-tree license check.

The switch can interrupt handlers and miss samples. Module initialization is trusted code and previous writes remain effective. No external environment support, native package qualification, remote activation, other OS or hardware checks ran.

### 2026-12-27 21:57  codex [GPT-6]

Added [Windows pinned handler preparation and restart-based selection](../../python-environments.md#reproduce-the-windows-test). Four offline tests failed against the Unix environment layout. The preparer now locates the Windows virtual environment interpreter and packages. The gateway sends its embedded verifier through stdin after the command-line version hit WinError 206. Verification remains isolated and subject to the existing timeout.

The Windows fixture uses CPython 3.12.10, pip 26.0.1, a local pure Python wheel and simulated Modbus. Verified a disabled project with a missing interpreter, rejected enabled startup without a release, observed 2468 → 2469 → 2468 across pinned restarts and rejected a missing verifier and tampered source. The fixture terminates Windows gateway processes. Graceful Windows shutdown, native wheels, live publication, production hardware and browser integration remain open. No Linux rerun.

## Claude review

## Verdict
