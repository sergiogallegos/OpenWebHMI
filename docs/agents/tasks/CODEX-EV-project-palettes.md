---
id: CODEX-EV
title: Project palettes and machine branding
owner: codex
phase: 5
status: submitted
created: 2026-12-20
last-update: 2026-12-20 codex [GPT-6]
---

# CODEX-EV — Project palettes and machine branding

## Brief

### Goal

Keep official materials on OpenWebHMI colors. Provide named project palettes, local branding, mode selection and agent-friendly theme export without editing example projects.

### Acceptance and validation

Check light and dark contrast, preservation of the widget pack, optional logo validation, export and runtime rendering. Coordinate ongoing accessibility work with CD.

## Codex log

### 2026-12-20 19:32  codex [GPT-6]

Added the OpenWebHMI default and 11 optional palettes, machine branding and standalone theme export. Verified all 12 palette selections in the browser wizard, an embedded PNG and exported theme against their source bytes and data, and the dark Tide palette through the authenticated loopback monitor. No hardware test or publication. Frontend typecheck and build passed with chunk size warnings. All 196 frontend tests and two graphics CLI tests passed three consecutive runs. Pending review.

### 2026-12-20 19:43  codex [GPT-6]

Submitted with the palette and branding diff. All 12 presets have light and dark values. Fixed a reproduced canceled-preview preference leak. Checked logo and theme exports, palette contrast and the local gateway monitor. Full Designer manual checklist and alternate pack coverage remain open.

### 2026-12-20 21:48  codex [GPT-6]

Added optional Process as palette 13 in both modes, shared display rules, export, persistence and Runtime coverage. See docs/process-display.md for ISA-101 scope and site review. No conformance claim. Typecheck, builds and three frontend test runs passed (207 each).

### 2026-12-20 22:33  codex [GPT-6]

Preset frames now vary navigation, icons and control styles. Runtime recognizes unmodified preset pairs without changing saved projects. Custom pairs keep generic styling unless marked Process. Automated Cell 1 supplies its own inspection layouts. These do not insert widgets in customer projects. No ISA conformance claim.

## Claude review

## Verdict
