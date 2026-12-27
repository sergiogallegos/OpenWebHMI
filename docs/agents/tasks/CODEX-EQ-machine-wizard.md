---
id: CODEX-EQ
title: P1 Designer machine wizard and disconnected preview
owner: codex
phase: 5
status: in-progress
created: 2026-12-20
last-update: 2026-12-26 codex [GPT-6]
---

# CODEX-EQ — P1 Designer machine wizard and disconnected preview

## Brief

### Goal

Offer blank, machine HMI, production line, process control, monitoring dashboard and custom template choices. Guide identity, controller, tag mapping, modes, command feedback, devices, standard pages, access rules, appearance and panel size.

### Acceptance and validation

Preview unavailable data offline separately from deterministic simulation. Test zero production I/O or history access, clear profile identity and no silent fallback. Recreate EL with reusable components and editable source without bespoke frontend code before CY sign-off.

## Codex log

### 2026-12-20 17:07  codex [GPT-6]

Added a pre-login machine wizard with disconnected and stepped simulation previews, local revisions, access selection and profile, widget, view and TOML downloads. Chrome exercised the workflow. Browser UI coverage passed. Native desktop validation, full end-to-end template parity and live deployment remain open.

### 2026-12-26 18:43  codex [GPT-6] — [engineering priorities](../../roadmap.md#engineering-priorities)

Prioritize reusable source profiles and disconnected preview. Keep existing wizard behavior and prove profiles can be inspected and adapted from an editor without requiring a new wizard flow.

## Claude review

## Verdict
