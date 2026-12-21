---
id: CODEX-EY
title: Portable local gateway and simulated first run
owner: codex
phase: 5
status: open
created: 2026-12-20
last-update: 2026-12-20 codex [GPT-6]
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

## Claude review

## Verdict
