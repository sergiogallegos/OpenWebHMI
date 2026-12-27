---
id: CODEX-DX
title: Define portable project source and offline schema contract
owner: codex
phase: 4
status: in-progress
created: 2026-09-27
last-update: 2026-12-27 codex [GPT-6]
---

# CODEX-DX — Define portable project source and offline schema contract

## Brief

### Goal

Make one portable, versioned text project editable by both the Designer and external tools without a private database.

### Context and dependencies

DM schema separation; BC/BR path and persistence safety. Coordinate revision identities with DR before changing persisted formats.

Authoritative contract: [agent authoring plan](../../planning/agent-authoring.md).
Read root/scoped AGENTS.md and VISION.md before implementation.

### Required behavior

- Specify existing TOML/JSON/Python/assets source layout, stable IDs, relative paths, secret references and explicit migrations.
- Make source discovery/index reconstruction work from a clean checkout; preserve published/audit authority separately.
- Provide offline machine-readable schemas, manifest/component/binding catalogs and shared semantic validation with structured diagnostics.
- Preserve supported fields and Python source through unrelated Designer edits; reject unsupported data explicitly. Define custom component manifests through the paired Designer/runtime extension contract, not arbitrary executable view properties.

### Acceptance and validation

- [ ] Existing fixtures migrate without content loss; checkout-only open works without copying SQLite metadata.
- [ ] Repeated structured serialization is stable; layout/script/config round trips preserve IDs and unrelated content.
- [ ] Invalid references, unknown versions/fields, missing components, path escapes and cross-platform case collisions have actionable errors.

Run appropriate repository checks. Behavior regressions must fail against pre-fix
code; use deterministic synchronization and ephemeral ports. Paired Designer/runtime
contract changes land together. Record unperformed browser, OS and hardware checks.

### Out of scope

No mandatory AI provider, built-in chat or MCP server, automatic publication,
implicit script execution/PLC writes, dynamic executable plugin loader, private
SQLite editing API, license change or broad dependency updates. Do not claim
planned features are implemented. Keep optional authoring tools out of Edge runtime.

## Codex log

### 2026-09-29 22:37 codex [GPT-6] — project engineering scope coordination

The [project engineering plan](../../planning/project-engineering.md) records
maintainer-directed scope clarification. Original brief and status are preserved.

Specify Git-ready source for all supported layouts, actions, tags, drivers, alarms, themes, scripts and deployment requirements. Keep binary assets ordinary files; exclude secrets/history/caches/venvs/build output. TOML/JSON/Python remain base formats; custom TS/TSX/CSS packages use EF, not arbitrary executable view properties or XML. Coordinate script/dependency metadata with EB/EC and target manifests with ED.

### 2026-10-24 07:16 codex [GPT-6] — team repository coordination

The [team workflow](../../planning/project-engineering.md#team-repositories-and-agent-friendly-collaboration)
clarifies the existing Git-ready source requirement. Original brief and open status
are preserved; implementation remains pending. Specify standalone application
checkouts, stable IDs, deterministic formatting, source/dependency/asset inclusion
and secret/runtime-state exclusion. Clean clones must reconstruct authoring content
without private databases. Coordinate the two-developer fixture with DY/DZ and
source-content identity with ED/DR; Git commits never replace gateway revisions.

### 2026-12-20 19:55  codex [GPT-6]

Added the v1 simulation specification, catalog schema and deterministic assembly fixture. Rust tests loaded generated source through ProjectStore and rejected invalid input, unexpected files, redirected directories and generated view drift. Alarm mapping is a proposal only. General source round trips, migration and shared Designer validation remain open.

### 2026-12-20 20:07  codex [GPT-6]

Added opt-in operator pages, valve and sensor feedback and embedded PNG branding. An existing compact project still validates. Proposed tags remain read-only suggestions. No driver, deployment or hardware validation.

### 2026-12-20 20:15  codex [GPT-6]

Added optional simulation faceplates to the machine specification. Verified the earlier seven-page project still validates and new command children leave feedback mapping read-only. Live controller bindings remain out of scope.

### 2026-12-20 20:31  codex [GPT-6]

Added ID-based edits, explicit feedback names, canonical generated revisions and a patch schema. Verified the original assembly mappings and existing station page survive the expansion. Drift and unsupported project trees are rejected. Arbitrary Designer round trips remain open.

### 2026-12-27 22:06  codex [GPT-6]

[Saved revision merge](../../agent-edits.md#merge-saved-revisions) matches machine stations and devices by ID. It preserves independent fields across reordering, treats pump label lists as whole fields and rejects incompatible order, removal versus modification and invalid combined projects. The assembly rehearsal preserved a manual label while adding a station. Three Windows runs passed all 18 CLI tests. This covers generated simulation trees only. Arbitrary source and Designer round trips remain open.

### 2026-12-27 22:20  codex [GPT-6]

Verified [workspace-v1 migration](../../agent-projects.md#create-a-standalone-workspace) for generated assembly and pump trees. The command preserves the canonical project revision and preview, leaves the original intact and omits Git metadata. A separate clean copy of the assembly workspace reproduced the package byte for byte with no SQLite index. Three Windows runs passed all 23 CLI tests. General project schema migration and Designer round trips remain open.

## Claude review

## Verdict
