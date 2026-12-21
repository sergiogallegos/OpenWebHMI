---
id: CODEX-EL
title: Automated Cell 1 offline operator demo
owner: codex
phase: 5
status: submitted
created: 2026-12-20
last-update: 2026-12-20 codex [GPT-6]
---

# CODEX-EL — Automated Cell 1 offline operator demo

## Brief

### Goal

Build an isolated browser example with OpenWebHMI branding, fictional inspection data, runtime views and an original equipment diagram. Document the boundary between this prototype and CY.

### Acceptance and validation

Exercise manual and automatic cycles, fault recovery, rejection totals, bounded history and diagnostics without a gateway. Capture actual overview and history screenshots, add a website gallery and provide local and agent instructions.

## Codex log

### 2026-12-20 14:53  codex [GPT-6]

Started the maintainer-requested standalone sample and website captures.

### 2026-12-20 14:55  codex [GPT-6]

Local implementation ready for review in the working tree. The test initially failed to load before Cell existed. Workspace typecheck, three consecutive workspace test runs (154 tests each), workspace build and separate build:cell passed with installed Node 26.15.1 and pnpm 9.15.9. Vite warned about chunks over 500 kB. Verified two 1440 × 900 local Chrome captures, built website assets and local guide links. The runtime renders two JSON views inside a custom TypeScript host. No Designer-only reproduction, hardware, clean pinned install, cross-platform verification, remote push or publication. Keep in progress pending handoff.

### 2026-12-20 17:07  codex [GPT-6]

Applied the website color palette, published no external changes, and prepared thirteen local Chrome captures, an illustrated site guide and a seven-page PDF. The standalone demo still runs offline. Verified the PDF and CSV downloads locally, inspected all brochure pages and checked the site at desktop and phone widths.

### 2026-12-20 17:35  codex [GPT-6]

Added the browser simulation, offline ZIP, GitHub feedback form, fifteen captures, eight-page brochure and LinkedIn draft. Verified manual cycles and jam controls in Chrome on the website, ZIP and source demo. Compared the ZIP with the static build and checked the script hash and PDF links. Workspace typecheck, build and 186 frontend tests passed, with three consecutive test runs. Runtime and Designer chunk warnings remain. Site typecheck also passed without generated files using existing dependencies. Node 26.15.1 and pnpm 9.15.9 were installed. A clean pinned install, public source revision, deployment and public link checks remain pending.

### 2026-12-20 17:43  codex [GPT-6]

Updated the operator demo at maintainer request. Fixed the header, navigation, status and controls around a scrolling panel. Replaced the diagram with recent inspection quality in simulation and three equipment states in the generated monitor. Confirmed the original scrolling failure in Chrome and verified all six screens at five sizes after the change. Checked the website, ZIP and authenticated loopback monitor, refreshed captures and reviewed eight PDF pages. All 187 frontend tests and four mapping tests passed three times. Workspace typecheck and frontend builds passed with chunk size warnings. Physical hardware, clean pinned install and publication remain pending.

### 2026-12-20 19:43  codex [GPT-6]

3136cbc and eb7e86a delivered the public operator simulation, offline ZIP, walkthrough, feedback form and brochure. The maintainer requested a rolling quality panel in place of the original diagram. Public Chrome, download and CI checks passed. Bundled platform acceptance remains with CY.

### 2026-12-20 22:33  codex [GPT-6]

Added website return and all 13 catalog presets with light and dark modes to the simulator and offline ZIP. Verified theme changes preserve screen and jam state. Added live inspection overviews for the twelve alternate styles. Typecheck, builds and three frontend test runs passed (209 tests each).

## Claude review

## Verdict
