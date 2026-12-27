---
id: CODEX-EZ
title: Read-only live values in the authoring canvas
owner: codex
phase: 5
status: open
created: 2026-12-20
last-update: 2026-12-26 codex [GPT-6]
---

# CODEX-EZ — Read-only live values in the authoring canvas

## Brief

### Goal

Let an author verify tag bindings against an authorized source while editing an unpublished draft. See the [delivery plan](../../planning/first-run-and-drivers.md).

### Required behavior

- Use a gateway-enforced read-only session with bounded subscriptions for visible bindings. Show value, units, quality, source and timestamp. Make the distinction between live and simulated data persistent.
- Deny commands, scripts and writes server-side. Disconnect must visibly invalidate stale values without fallback. Reuse the shared renderer and keep preview state separate from published views.

### Acceptance and validation

Test rejected writes, stale data, reconnect, denied access, cleanup and multiple editor sessions. Prove with paired browser tests that preview and draft changes cannot change the operator runtime.

## Codex log

### 2026-12-20 21:25  codex [GPT-6]

Planned at maintainer request. Implementation and validation are pending.

### 2026-12-26 18:43  codex [GPT-6] — [engineering priorities](../../roadmap.md#engineering-priorities)

Use the shared browser preview for read-only binding inspection. Canvas authoring is unnecessary. Preserve server-side denial of commands, writes and scripts and explicit stale quality.

## Claude review

## Verdict
