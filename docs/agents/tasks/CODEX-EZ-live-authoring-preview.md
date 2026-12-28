---
id: CODEX-EZ
title: Read-only live values in the authoring canvas
owner: codex
phase: 5
status: in-progress
created: 2026-12-20
last-update: 2026-12-28 codex [GPT-6]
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

### 2026-12-28 03:37  codex [GPT-6]

Added [live inspection](../../agent-projects.md#inspect-live-bindings) to the shared Designer machine preview. The CLI workspace allows an exact loopback preview address only when requested. Separate login yields no bearer token. The [gateway](../../architecture.md#read-only-preview-sessions) requires tag read permission, limits each session to at most 64 active paths and rejects everything outside the preview allowlist. The browser scopes subscriptions to the displayed page, header and command bar. Unpublished paths require a fresh subscription after publishing. KPI units come from the draft when present. A good sample ages out after ten seconds. A login that stalls for 15 seconds closes only that editor's socket.

Before implementation the gateway accepted a normal query token on the preview path, the CLI rejected the new option and Designer had no inspection button. Tests also caught missing page notifications, rejected unit metadata and a stalled login. Windows checks verified anonymous and administrative restrictions, independent editors, stale values, page changes, disconnect, relogin and draft replacement. A paired Chrome 159 test mapped one Rockwell simulator tag to `cell/cycles`, confirmed that Start was disabled and verified the published view stayed unchanged in the operator browser and on disk. Other bindings remained unavailable. Physical PLCs, remote TLS and non-Windows browsers were not exercised.

The final build passed 363 Rust workspace tests and 341 TypeScript tests. Three consecutive paired Chrome runs and the default offline workspace check passed. The separately enabled authenticated CLI publication test also passed three times. The physical bench test was skipped. Gateway and CLI Clippy, formatting, workspace type checks and both browser builds passed. The broken system pnpm shim required the cached pnpm 9 runner for recursive checks against installed dependencies. No lockfile changes. Vite reported a 501.2 kB Designer bundle warning.

## Claude review

## Verdict
