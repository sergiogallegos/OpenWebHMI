---
id: CODEX-DQ
title: Deliver offline browser designer and configured gateway routing
owner: codex
phase: 4
status: in-progress
created: 2026-09-27
last-update: 2026-12-27 codex [GPT-6]
---

# CODEX-DQ — Deliver offline browser designer and configured gateway routing

## Brief

### Goal

Make the browser build a deployable authoring product across supported browsers and operating systems.

### Context and dependencies

DP transport; CC editor integrity; CN browser matrix; BZ connection behavior; DK browser build baseline.

Authoritative contract: [engine and capacity plan](../../planning/engine-and-capacity.md).
Read root/scoped AGENTS.md and VISION.md before implementation. This task must not
represent planning targets as measured product capability.

### Required behavior

- Serve designer/runtime static assets under a documented same-origin HTTPS/WSS deployment; remove hardcoded production localhost assumptions and preserve configurable remote gateways.
- Bundle Monaco loader/workers/fonts/assets locally with no startup CDN or telemetry calls; define and test a restrictive usable CSP.
- Separate desktop capabilities behind host adapters; browser import/export works without Tauri. Keep source/license surfaces accessible offline.
- Document setup, authentication/session expiry, reconnect and troubleshooting; add numbered manual-smoke steps.

### Acceptance and validation

- [ ] Browser network-denial test proves no third-party requests; Python editor loads and saves offline against a local gateway.
- [ ] Chrome/Edge, Firefox and Safari perform connect/open/edit/save/preview/reconnect with recorded OS/browser versions; automated evidence where supported.
- [ ] HTTPS/WSS origin and session tests pass; no default credentials or unsecured backup side channel.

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

### 2026-12-26 18:43  codex [GPT-6] — [engineering priorities](../../roadmap.md#engineering-priorities)

Prioritize offline browser delivery for simulation, inspection and diagnosis. Retain configured gateway routing, local assets and existing form compatibility. Source validation must work without launching a browser.

### 2026-12-27 23:26  codex [GPT-6]

Started [local workspace browser delivery](../../agent-projects.md#preview-a-workspace-in-designer).
The CLI serves a fixed Designer build on loopback. The isolated entry consumes
the private launch fragment before React mounts, connects only to the same
loopback host and omits login and file import controls. A reload requires the
original link. No gateway or editor assets are required by the simulation.
The browser regression failed before implementation. Windows Chrome
159.0.8154.113 passed three automated runs. Full pnpm typecheck and tests
passed, plus builds for Designer, Runtime, components and protocol. Offline
Monaco, production HTTPS/WSS routing, remote session expiry and the wider
browser matrix remain open.

## Claude review

## Verdict
