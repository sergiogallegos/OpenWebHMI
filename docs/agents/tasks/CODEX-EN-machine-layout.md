---
id: CODEX-EN
title: P0 Persistent machine layout and navigation
owner: codex
phase: 5
status: in-progress
created: 2026-12-20
last-update: 2026-12-20 codex [GPT-6]
---

# CODEX-EN — P0 Persistent machine layout and navigation

## Brief

### Goal

Define configurable header, company logo slot defaulting to OpenWebHMI, grouped rail, main view, command bar, session, clock, messages, alarm count and connection/quality footer. Support touch targets, light/dark themes, resolution presets and nested detail views.

### Acceptance and validation

Round-trip through Designer and runtime. Navigate during a fault without losing controls, subscriptions or the highest priority operator instruction. Verify keyboard operation, constrained panel sizes, theme contrast and stale state.

## Codex log

### 2026-12-20 15:18  codex [GPT-6]

Registered MachineLayout and shared MachineFrame, added a two-page JSON sample and Designer widget. Verified import/export with the simulated namespace, keyboard navigation, fault persistence and Chrome at 1280 × 800. Grouped and nested navigation, theme and panel presets and the manual Designer gateway smoke remain open.

Workspace typecheck and build, build:cell and three consecutive frontend test runs (160 each) passed with the installed toolchain. Vite reported a chunk size warning. No hardware tests or publication.

## Claude review

## Verdict
