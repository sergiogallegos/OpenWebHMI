---
id: CODEX-DZ
title: Synchronize Designer drafts with external project edits
owner: codex
phase: 4
status: in-progress
created: 2026-09-27
last-update: 2026-12-28 codex [GPT-6]
---

# CODEX-DZ — Synchronize Designer drafts with external project edits

## Brief

### Goal

Let engineers and agents edit the same project while preserving source, dirty buffers and production revisions.

### Context and dependencies

DX format; DY local authoring service; DQ browser delivery; DR shared draft/revision protocol. CC owns existing editor integrity fixes.

Authoritative contract: [agent authoring plan](../../planning/agent-authoring.md).
Read root/scoped AGENTS.md and VISION.md before implementation.

### Required behavior

- Reconcile content-identified validated snapshots with revision checks; watcher notifications are hints, with recovery/rescan for missed or duplicate events.
- Support multi-file create/rename/delete transactions and show partial/invalid edits as diagnostics while retaining the last valid preview.
- Use a known base for dirty-buffer comparison; preserve overlapping versions for explicit resolution, and make undo revision-aware.
- Apply the same draft events for remote CLI submissions, local files and visual edits. Keep UI selection/editing stable when unrelated artifacts change.
- Add one end-to-end terminal-to-Designer-to-runtime fixture: author, validate, preview, external update, conflict, explicit publish and rollback.

### Acceptance and validation

- [ ] Deterministic event-driven tests cover external save, partial writes, Git conflict markers, duplicates/missed events, rename/delete and disconnect/reconnect without wall-clock sleeps.
- [ ] Concurrent visual/external edits and undo do not silently overwrite each other; rejected snapshots leave the accepted draft intact.
- [ ] Production stays unchanged on source edits; browser evidence on Linux/macOS/Windows and explicit authorized publish/rollback are recorded separately from unit tests.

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

Acceptance includes keeping the Designer open during agent-equivalent file edits and preserving supported source through manual saves. Cover invalid intermediate multi-file writes, Python formatting, Git merge conflicts and last-valid preview. Surface shared EB test/job diagnostics without executing code on open or passive preview.

### 2026-10-18 23:13 codex [GPT-6] — agent-assisted interface workflow clarification

The maintainer approved the [pump-screen acceptance scenario](../../planning/agent-authoring.md#pump-screen-acceptance-scenario)
as a concrete instance of the existing terminal-to-Designer release fixture.
Original brief and open status are preserved; implementation has not started.

DZ demonstrates rendered status, controls, alarm and trend using synthetic or
recorded data, correction of a deliberate layout defect and preview evidence tied
to the accepted candidate revision. Keep the Designer open during external edits;
cover last-valid preview and overlapping-edit conflicts, then present a reviewable
diff, validation and visual evidence before explicit authorized publication under
DR. Keep deterministic CI evidence separate from actual manual agent/OS sessions.
MCP implementation remains deferred and is not required for this scenario.

### 2026-10-24 07:16 codex [GPT-6] — team repository coordination

The [team workflow](../../planning/project-engineering.md#team-repositories-and-agent-friendly-collaboration)
makes two-developer proof explicit: separate local clones/branches and a temporary
local bare remote, independent edits, overlapping Git edits while Designer buffers
are dirty, conflict diagnostics and last-valid preview, explicit resolution and
clean-checkout reproduction. Preserve candidate-specific validation/preview evidence.
Git operations never implicitly publish. Record actual GitHub/agent/browser smoke
separately from deterministic fixtures. Original brief and open status are preserved;
implementation remains pending.

### 2026-12-26 18:43  codex [GPT-6] — [engineering priorities](../../roadmap.md#engineering-priorities)

Preserve the last valid preview and both conflicting sources when a person and an agent edit concurrently. Support existing unsaved forms without requiring a graphical editor for routine source changes.

### 2026-12-27 22:50 codex [GPT-6]

[Follow agent saves](../../agent-projects.md#follow-agent-saves) connects one
read-only simulation preview to CLI output. The helper rescans a trusted machine
spec, requirements file or generated project and atomically replaces one
temporary file. Designer checks on focus, manually and periodically, keeps the
last valid view on errors, skips identical output and supports pause and resume.
Following is isolated from connected forms and production.

The new Designer and CLI regressions failed before implementation. All 42
Designer and 23 CLI tests passed on Windows, along with Designer build and
typecheck, script typecheck, CLI formatting and Clippy. Three headless Chrome
runs used a picker substitute backed by a disk file to verify same-tab recovery
from Git markers to a corrected revision. Helper tests covered missing, restored
and drifted resources. Native picker, Linux, macOS, authenticated draft events,
dirty forms, undo, transaction isolation, two-clone collaboration and authorized
publication and rollback remain open. No hardware or full workspace run.

### 2026-12-27 23:02 codex [GPT-6]

[Connected Python source conflicts](../../../apps/designer/README.md#resolve-python-source-conflicts)
now preserve the base, local draft and incoming source. Windows tests covered
gateway notifications with a mock editor and a separate real WebSocket
stale-save rejection three consecutive times. The writer lock covers changes
through the same store. Direct filesystem races, legacy unconditional saves,
other forms, shared revision-aware undo and the full publication fixture remain
open. No manual browser or PLC run.

### 2026-12-27 23:16  codex [GPT-6]

[Guarded screen edits](../../../apps/designer/README.md#resolve-screen-edits)
now compare the last accepted typed screen under the project-store writer
lock. The gateway rejects stale replacements, create collisions and unsupported
source fields. An integral browser number such as 320 matches a stored 320.0.
Conflict resolution compares whole screens and rechecks the reviewed base.
Incomplete JSON blocks both replacement and discard for its screen.

Windows regressions reproduced false numeric conflicts, silent extension loss,
delayed widget data loss and unsafe actions during unfinished JSON editing.
Designer workbench tests used a mocked gateway. The separate real WebSocket
screen guard passed three consecutive runs. Project-store, Rust protocol and
eight gateway project protocol tests passed with targeted Clippy and formatting.
Direct filesystem races, legacy unconditional writes, other form types, shared
undo, two-session browser verification and the complete publication exercise
remain open. No hardware or full Rust workspace run.

### 2026-12-27 23:26  codex [GPT-6]

[Workspace preview](../../agent-projects.md#preview-a-workspace-in-designer)
now polls the CLI directly with the last accepted revision. Windows tests
covered stale responses, timeouts, duplicate revisions, pause and recovery.
Three Chrome runs retained the last good simulation during Git markers and
partial multi-file changes. The unchanged revision preserved a cycle and the
corrected candidate started fresh. The CLI fixture uses a disposable copy and
an actual loopback service. No manual browser, physical controller, remote
gateway, cross-platform or full Rust workspace run. Two-editor resolution and
shared undo remain open.

### 2026-12-27 23:35  codex [GPT-6]

Designer compares original, local and incoming text by view and component ID. An author chooses overlapping edits before applying locally. A new published version blocks staging and retains unsaved text for copying. Five revision tests failed on the previous panel and passed after implementation. Windows passed 65 Designer tests, workspace TypeScript tests and typechecks, and protocol, components, Designer and Runtime builds. Concurrent browser sessions, shared undo and reconnect recovery remain open.

### 2026-12-27 23:51  codex [GPT-6]

Added an explicit review after reconnect. On access loss, the panel hides edits until the original authorized account returns. Windows passed 68 Designer tests, workspace typechecks and tests, and four affected builds. The recovery regression failed before implementation in frontend tests. Three final Chrome 159 runs with `node scripts/test_screen_sessions.ts` exercised two accounts, independent and overlapping edits, stale choice invalidation, TCP loss and invalid sessions after test-key rotation. An account with identical credentials and a different user ID could not restore edits. One extra attempt overlapped a rebuild and lost dist/index.html. Reruns used a completed build. No pre-change browser bundle was available. Reload still loses unsaved text and new published versions require manual recovery.

### 2026-12-28 23:04  codex [GPT-6]

Designer user administration supports DraftAuthor as an exclusive role
and preserves existing assignments on password changes. Runtime, Designer
and live inspection explain the access restriction. The draft slot remains
shared. A fresh pull can replace another author's changes after review.
See DR for Operator reload checks.

## Claude review

## Verdict
