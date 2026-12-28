---
id: CODEX-EP
title: P1 Equipment templates and machine profiles
owner: codex
phase: 5
status: in-progress
created: 2026-12-20
last-update: 2026-12-28 codex [GPT-6]
---

# CODEX-EP — P1 Equipment templates and machine profiles

## Brief

### Goal

Extend CP and CQ with shared views, commands, tag mappings, alarms, reports and profile-specific equipment lists, device navigation, endpoints and history scope. Preserve one logical application across profiles.

### Acceptance and validation

Clone one machine into two configurations with different device counts. Verify generated pages, independent record stores, validation of incompatible tags, update propagation, versioned rollback and explicit deployment.

## Codex log

### 2026-12-20 17:07  codex [GPT-6]

Added versioned profile generation, project-scoped tags, selectable device lists and immutable export fixtures. A namespace regression failed before matching the Rockwell driver ID to the logical tag prefix. Cloning and regeneration passed. Durable record stores, automatic migration and managed rollback remain open.

### 2026-12-28 23:22  codex [GPT-6]

Added the vfd equipment type to the offline machine generator and Designer
preview. The previous CLI and Designer rejected this example. Three Windows
CLI test runs verified separate bindings and actions, the checked-in preview,
reordering, cloning to one device and invalid identities and tags. Three
Chrome runs each captured 18 screens at 1366 and 1024 pixels wide. Both
drives ran at 30 Hz in Auto. Manual operation switched each drive between
30 and 60 Hz with its neighbor at zero. Passive cards have no device actions.
Frequency stays in simulation. No PLC commands, deployment, physical drive,
independent record stores or managed rollback were tested.

## Claude review

## Verdict
