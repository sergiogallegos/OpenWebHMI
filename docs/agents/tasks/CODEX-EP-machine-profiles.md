---
id: CODEX-EP
title: P1 Equipment templates and machine profiles
owner: codex
phase: 5
status: in-progress
created: 2026-12-20
last-update: 2026-12-20 codex [GPT-6]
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

## Claude review

## Verdict
