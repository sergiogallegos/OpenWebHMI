---
id: CODEX-EY
title: Portable local gateway and simulated first run
owner: codex
phase: 5
status: in-progress
created: 2026-12-20
last-update: 2026-12-28 codex [GPT-6]
---

# CODEX-EY — Portable local gateway and simulated first run

## Brief

### Goal

Let an evaluator start a working gateway and browser UI without installing build tools. See the [delivery plan](../../planning/first-run-and-drivers.md).

### Required behavior

- Start with a Windows x64 archive and document Linux host requirements. Include the same demo, quick start, source information and dependency notices. Keep configuration and persistent data outside replaceable files.
- Bind locally by default, require authenticated setup and make simulation explicit. Include stop, restart, backup and recovery steps.
- After validating the unpacked path, package the same version in a non-root container with persistent volumes and an offline transfer path.

### Acceptance and validation

On clean machines verify a first cycle without internet, failure diagnostics for a busy port, project persistence after restart and recovery after a failed update. Record tested platforms and release checksums. Keep unverified downloads off the site.

## Codex log

### 2026-12-20 21:25  codex [GPT-6]

Planned at maintainer request. Implementation and validation are pending.

### 2026-12-28 03:21  codex [GPT-6]

Built the unsigned x64 evaluation kit at `target/portable/OpenWebHMI-windows-x64.zip` from `39129baf24b78760441128e19e049f90550e013c`. The executable, both HTML entries and source archive identify that revision. This 43,302,734-byte ZIP has SHA-256 `14b3f1277fcdbe54acf8d6aed17e2311362a496f3beac94cc24da76e1d8c3c40`. Rebuilds produce separate checksums. See [build instructions](../../planning/first-run-and-drivers.md#build-the-windows-evaluation-kit) and [first run](../../deployment/portable-windows.md).

The gateway previously rejected the portable flag and the old binary failed the package busy-port check. The Runtime regression failed before the portable login was implemented. After implementation, 16 gateway binary tests and 88 Runtime tests passed, together with gateway binary Clippy and Runtime type checks. The gateway binds before creating an account and runs the sample without a driver or script host. Login stays in browser memory. The separate Automated Cell 1 simulation cannot issue gateway commands.

Three consecutive ZIP runs passed on the Windows x64 development machine with Chrome 159, fresh profiles, paths containing spaces and an empty gateway tools path. Checks covered the archive manifest, port conflict before setup, anonymous refusal, real login, changing signals, an inspection cycle, an authenticated edit, restart, a second extraction and cold restore. Update recovery used a failed bind with the same build. Cross-version migration, clean disconnected PCs and the [Linux container recipe](../../deployment/portable-linux.md) remain unverified. No container engine was present in Windows or Ubuntu WSL. No downloads were published.

The Windows Rust workspace passed 360 tests with simulators enabled. The separately enabled authenticated CLI publication and rollback test timed out once while the workspace was running, then passed three consecutive isolated runs. The physical Automated Cell 1 test was skipped. Formatting, license checks and board validation passed.

## Claude review

## Verdict
