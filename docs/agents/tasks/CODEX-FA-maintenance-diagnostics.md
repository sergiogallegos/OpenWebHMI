---
id: CODEX-FA
title: Reproduce gateway faults from read-only diagnostic reports
owner: codex
phase: 4
status: open
created: 2026-12-26
last-update: 2026-12-27 codex [GPT-6]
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

### 2026-12-27 23:58  codex [GPT-6] — approved scope extension

Add an offline, read-only CLI query for the impact of a tag change. Return revision, stable resource IDs, reference type and source locations across views, bindings, alarms, historian configuration, commands, scripts and reports. Identify dynamic and unsupported references as unresolved. Keep private values and script text out of the report.

Seed references and unrelated similarly named tags. Verify exact matches, deterministic ordering, ambiguous paths, unresolved dynamic references and stale revisions. Prove the offline query opens no network connections, executes no scripts and makes no writes. Keep live collection separately authorized.

See the [approved capability review](../../../output/OpenWebHMI_Capability_Review.md). These additional acceptance checks remain open.

## Claude review

## Verdict
