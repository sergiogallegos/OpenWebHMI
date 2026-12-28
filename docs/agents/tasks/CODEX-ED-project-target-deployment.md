---
id: CODEX-ED
title: Add target-aware project publishing and offline deployment
owner: codex
phase: 4
status: in-progress
created: 2026-09-29
last-update: 2026-12-28 codex [GPT-6]
---

# CODEX-ED — Add target-aware project publishing and offline deployment

## Brief

### Goal

Expose preview, selected-gateway publication and offline project transfer through one Designer/CLI workflow.

### Context and dependencies

DX portable format; DY CLI/local preview; DQ routing; DR sole atomic publisher; EC Python readiness; BE backup transport safety; CK release artifacts. Read Ignition references in the project engineering plan as workflow references only.

Authoritative contract: [project engineering plan](../../planning/project-engineering.md).
Read root/scoped AGENTS.md and VISION.md before implementation. This task must not
represent planning targets as implemented or validated capability.

### Files to create or modify

Designer target/export/import/setup flows; shared CLI adapters; gateway preflight/project transfer APIs; protocol Rust/TS pairs; existing deployment and backup tests/docs.

### Required behavior

- Define named target profiles without resolved secrets; check schema/engine/component versions, drivers/services, Python readiness, storage and expected revision.
- Present resource manifest/diff and explicit authorized publication; distinguish project artifacts from gateway-wide users, credentials, certificates, connections and history.
- Assemble deterministic versioned .owhmi exports and safely import bounded packages with referenced assets/dependencies. Reuse backup/path protections; no traversal or silent gateway-wide replacement.
- Invoke DR for activation/rollback; add post-publish readiness and revision verification without PLC writes. Report interruptions, failed/stale/denied operations and retained prior revision accurately.
- Provide separate gateway setup guidance for selected OS/architecture with verified release/package retrieval, prerequisites and connection checks. Clearly distinguish download/setup from publishing a project.
- Offer equivalent structured CLI results for optional agents and automation; permissions remain shared. Document supported offline, local and remote-installed-gateway workflows.

### Acceptance and validation

- [ ] Clean checkout -> preview -> export -> compatible offline import -> publish -> verify -> rollback fixture passes without an LLM or internet.
- [ ] Denied/stale publication, missing dependencies/secrets, version mismatch, partial upload, corrupt/path-escaping package and insufficient capacity leave prior production intact.
- [ ] Export/import resource manifest preserves project content and never includes resolved secrets or silently overwrites gateway-wide state.
- [ ] Paired Designer/CLI fixtures use the same DR authority; target setup/download and browser workflow evidence is recorded on supported OSes.
- [ ] Regression tests fail before the change; required Rust/TS checks pass; installation and project deployment are documented separately.

Use existing test files, deterministic synchronization and ephemeral ports. Behavior
regressions must fail against the pre-fix code. Run checks appropriate to the change
and required workspace validation; record unperformed manual, OS and hardware checks.

### Out of scope

No competing publication authority, automatic remote OS provisioning, privilege escalation, cloud/fleet management, implicit live writes or assertion that rollback reverses external side effects.

### Risks and boundaries

Coordinate shared contract changes with the listed owners before implementation.
Preserve existing formats and wire behavior or provide a paired migration. Never
claim a preview, sandbox, offline package or rollback guarantee without its evidence.

## Codex log

### 2026-10-24 07:16 codex [GPT-6] — team repository coordination

The [team workflow](../../planning/project-engineering.md#team-repositories-and-agent-friendly-collaboration)
clarifies publication of a reviewed application candidate. Associate source-content
identity and optional Git commit with validation/preview/export evidence; verify
the activated candidate through DR using the expected gateway revision. Git
push/merge is not publication authority. Explicitly granted deployment automation
uses the shared authorization path; stale/denied requests preserve production.
Original brief and open status are preserved; implementation remains pending.

### 2026-12-20 20:44  codex [GPT-6]

Implemented deterministic simulation packages, CLI import and inspection, local target preflight, reviewed install, verification and rollback, plus Designer preview. Workspace Rust tests passed (201), frontend tests passed three times (203 each). In local Chrome the added station appeared at generation 2 and disappeared after rollback at generation 3. Authenticated gateway publication through DR, real host checks and hardware validation remain pending.

### 2026-12-26 18:43  codex [GPT-6] — [engineering priorities](../../roadmap.md#engineering-priorities)

Expose planning, target checks and revision-specific authorization through shared CLI services. Preserve the same permissions in browser review. Keep local package rehearsal distinct from gateway publication.

### 2026-12-26 19:36  codex [GPT-6]

Rehearsed [transfer station selection](../../pump-station.md#rehearse-installation-and-rollback) on a fresh local target. Chromium verified generations 1, 2 and 3 with the original 80% revision, a 90% candidate and rollback. No running gateway was changed. Live publication and commissioning remain open.

### 2026-12-26 19:47  codex [GPT-6]

[Linux gateway check](../../pump-station.md#verify-a-selection-on-a-local-gateway) passed on fresh loopback gateways for the original, revised and restored pump selections. Chromium verified ten good readings, pump failover and live title publication and rollback. A Viewer session verified pressure alarm transitions and historian samples. Viewer publication, stale publication and a mismatched selection were rejected. Modbus driver and simulator suites passed three consecutive runs. Workspace checks passed on Linux with 240 Rust tests (one Cell 1 hardware test ignored) and 224 frontend tests. The browser runner used Node 26.13.1 and Chromium 159. Full project publication, installed gateway upgrades, other operating systems and hardware remain unverified.

### 2026-12-26 20:00  codex [GPT-6]

The [deployment CLI](../../application-deployment.md) preflights a complete application and checks a separate review ID per mutation. Linux Chromium passed the original, edited and restored Clearwater selections. Each running gateway published a title, flow history and a numeric pressure limit together at version 3 and restored configuration at version 4. The live pressure test crossed the revised limit at 340 kPa. Viewer activation, changed routing and stale plan attempts failed. Used Node 26.13.1 and Chromium 159 on loopback. Remote TLS, hardware, other operating systems, driver changes and scripts remain unverified.

### 2026-12-26 20:07  codex [GPT-6]

The [monitor workflow](../../application-deployment.md#deploy-read-only-modbus-mappings) passed Chromium checks on three loopback Clearwater selections. The open browser showed tank levels 70/30, 30/70 and 70/30 across publication and rollback, with ten good inputs at each checkpoint. Verified configured polling of 100, 200 and 100 ms. Actual cadence, physical equipment, remote TLS, other operating systems, other drivers and writable configuration deployment remain unverified.

### 2026-12-26 20:50  codex [GPT-6]

Verified [Linux Python-only publication](../../python-environments.md#publish-and-roll-back-live-on-linux) against prepared revisions in a private local store. Runtime and browser Designer kept the report dialog open across publication and rollback in three Chromium trials. Refresh showed the changed title and then the original title. The CLI exercised the revised calculation. This uses OS owner authorization on the gateway host. Full application replacement, remote deployment and hardware remain open.

### 2026-12-28 23:04  codex [GPT-6]

Verified the screen activation boundary with a separate DraftAuthor and
administrator in the Windows pilot. The administrator session compared the
complete staged screens before publishing and restored the original version
of the text through rollback. See DR for the journal checks. This exercise
did not cover full application deployment or clean-host restore.

## Claude review

## Verdict
