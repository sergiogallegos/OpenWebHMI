---
id: CODEX-FA
title: Reproduce gateway faults from read-only diagnostic reports
owner: codex
phase: 4
status: open
created: 2026-12-26
last-update: 2026-12-26 codex [GPT-6]
---

# CODEX-FA — Reproduce gateway faults from read-only diagnostic reports

## Brief

### Goal

Let engineers and coding agents diagnose an application revision from the same documented report. Follow the [maintenance plan](../../planning/project-engineering.md#maintenance-from-a-reviewed-revision). Reuse CJ health signals, DR revision identity and ED target metadata.

### Required behavior

- Provide a versioned, bounded CLI report for an explicitly selected and authorized target. Include the active revision, observation time, driver health, signal quality changes and script failures. Mark unavailable inputs explicitly.
- Use an allowlist for exported fields. Exclude secrets, script source, raw production values and private endpoints. Keep reports local and provide a readable summary and structured diagnostics.
- Supply a documented offline fixture that reproduces a stale binding, shows how to prepare a candidate fix and checks recovery. Reuse DY validation. Keep activation and rollback under DR and ED.

### Acceptance and validation

Add deterministic tests for denied access, missing signals, stale revisions, redaction and bounded output. Demonstrate a failing fixture before the correction and recovery afterward. Verify no controller calls, script execution, alarm acknowledgment, deployment or other mutation during collection and offline replay. Record commands, revision IDs and observations with the fixture.

## Codex log

### 2026-12-26 18:43  codex [GPT-6]

Opened under the agent-first engineering direction. Implementation and validation remain pending.

## Claude review

## Verdict
