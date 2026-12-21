---
id: CODEX-EO
title: P1 Industrial widget pack
owner: codex
phase: 5
status: in-progress
created: 2026-12-20
last-update: 2026-12-20 codex [GPT-6]
---

# CODEX-EO — P1 Industrial widget pack

## Brief

### Goal

Use EF to provide MachineStatusBar, OperatorMessage, CommandBar, ModeSelector, KpiCard, SignalChip, DeviceCard, ResultIndicator, PermissiveList, IoMonitor, CameraViewer, InspectionTable and OperatorSession. Connect EM, ER, ES and ET through explicit capabilities.

### Acceptance and validation

Demonstrate editable bindings, computed conditions, requested versus actual values, alarm detail, session permissions, unavailable quality and pass/fail/pending states in both editors and runtime. Validate themes and pack export/import.

## Codex log

### 2026-12-20 15:47  codex [GPT-6]

Registered SignalChip and PermissiveList and used them in Automated Cell 1 Diagnostics. Verified good, blocked, missing, wrong-type, stale and disconnected values. Other industrial components, theme review and manual Designer smoke remain open.

See [the implementation notes](../../machine-commands.md). Frontend checks passed locally including 165 tests three times. No hardware connection or publication.

### 2026-12-20 16:04  codex [GPT-6]

Added MachineStatusBar, OperatorMessage, ModeSelector, DeviceCard, KpiCard and ResultIndicator to the shared registry and Designer palette. The palette parity test failed before consolidation. Updated the three-page widget, offline demo, adaptation guide and local website screenshots. No new gateway grants.

All 171 frontend tests passed three consecutive times including widget round trip and bad data cases. Typecheck, workspace frontend builds and standalone demo build passed with chunk size warnings. The loopback gateway command test passed three times. Inspected the demo in Chrome at 1280 × 800 and website captures at 1440 × 900. Manual desktop Designer smoke, theme validation and the remaining widgets are open. No full Rust workspace run, equipment connection or publication.

### 2026-12-20 16:18  codex [GPT-6]

Added CommandBar, OperatorSession, IoMonitor, CameraViewer and InspectionTable. The Designer palette includes all thirteen pack components. The six-page widget includes the five new controls. The gallery now shows four simulated screens. Registry and subscription tests failed before implementation. The runtime uses login identity in memory only. Camera frames come from a host capability with a simulated illustration in the example. The standard gateway has no camera adapter. Inspection filters count received observations only.

All 179 frontend tests and the targeted gateway loopback simulator test passed three times. Typecheck, frontend builds and build:cell passed with chunk size warnings. Checked the demo in Chrome at 1280 × 800 and four local website screenshots at 1440 × 900. Manual desktop Designer checks, theme validation, live camera transport and persistent records remain open. No full Rust workspace run, hardware connection or publication.

## Claude review

## Verdict
