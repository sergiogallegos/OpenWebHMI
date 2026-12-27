# Open projects and agent-assisted authoring

The [DX/DY offline prototype](../agent-projects.md) handles simulation scaffolds, migration to standalone workspaces, saved revision merges and local snapshot import. Live shared editing, arbitrary project migration and full project publication remain planned.

Updated 2026-12-26. [Engineering priorities](../roadmap.md#engineering-priorities) make text files, catalogs and CLI operations the primary interface. Every authoring operation needs an editor-independent path with documented inputs, stable diagnostics and repeatable checks. Designer supports visual verification and existing manual edits. Keep CI independent of any model, desktop shell or GUI automation.

Product positioning — **Describe your machine. Generate your HMI. Own your project.**

Start with [requirements and acceptance checks](../requirements.md). Prioritize documented project inputs, reusable components, explicit tag mappings, reproducible generation, offline validation and a reviewable diff. Engineers should be able to iterate with their own coding agent and inspect the result in a lightweight Designer.

Put missing units, unresolved tags and untested conditions in structured reports first. Measure how quickly engineers can reproduce a preview, identify an error and verify the corrected revision.

Public copy must label this workflow planned until DX/DY/DZ/DR pass. Do not claim
market-first status, universal agent compatibility or quantified time savings
without comparative research, interoperability evidence or measured user workflows.

## Requirements milestone · December 2026

The CLI now provides an evidence template and checks reported simulation results against both the brief and generated project revisions. See [review reported simulation results](../requirements.md#review-reported-simulation-results). Preview execution and independent verification of observations remain separate work.

The [version 1 requirements input](../requirements.md#generate-from-a-structured-brief) now drives the offline station generator. The catalog publishes a JSON Schema, the plan identifies missing device addresses, and the project revision can be checked independently of changes to the brief. The sample reproduces the existing assembly snapshot. Users still run the acceptance steps themselves. Typed process signals, commissioning evidence, synchronization of manual changes and integrated deployment remain open.

## Agent-assisted HMI/SCADA engineering

Accepted clarification, 2026-10-18; implementation pending. Engineers will be able
to use external coding agents to create and modify HMI/SCADA interfaces through
documented project formats, component catalogs, validation and preview tools.
The supported workflow covers layouts, tag bindings, controls, alarms, trends,
themes and application scripts. Engineers can inspect the result in a browser and correct the source in any editor. Agent use remains optional and provider-neutral.

The authoring loop is: inspect project and component/tag catalogs, prepare source
changes, validate, inspect the rendered preview, correct findings, and present a
reviewable diff for engineer review and explicit authorized publication. Schema
validity alone does not prove a usable screen. DY/DZ must provide structured
validation and preview diagnostics plus a documented way for an engineer or agent
to inspect or capture the rendered browser preview using trusted browser tooling.
Record the preview revision and synthetic fixture so visual evidence corresponds
to the candidate under review. This does not require a bundled vision model.

### Optional MCP integration

The initial v1 workflow uses project files and the CLI. A future optional Model
Context Protocol (MCP) adapter may expose project context, component/tag catalogs,
validation, revision-checked draft changes and preview feedback to compatible
agent clients. It must reuse the shared application services, diagnostics,
authorization and revision contracts; it must not introduce another project model
or put an AI dependency in the engine or production gateway.

MCP implementation remains deferred. Evaluate it against the pump-screen scenario
below and document which client capability it adds beyond file/CLI access before
promoting it into delivery scope. Any future publication tool requires the same
explicit authorization and expected revision as DR; authoring access never grants
live tag-write, credential-management or publication access.

## Shared project contract

Project source is a documented, versioned directory: `project.toml`, JSON view/tag/
alarm/theme and script metadata, ordinary `.py` sources, and referenced assets.
Retain existing formats where compatible; publish explicit migrations for changes.
Stable artifact/component identifiers, deterministic formatting and relative paths
make projects reviewable in Git. Git is optional and is not the runtime revision
authority. Keep published revisions, audit journals, caches and credentials outside
editable project source; source carries secret references, not resolved secrets.

The directory is authoritative for authoring content. A rebuildable index may
accelerate discovery, but opening a source checkout must not require a copied SQLite
file. Published snapshots and their audit history have their own durable authority;
rebuilding a source index must not invent publication history. Designer, CLI and
gateway use one versioned validation/command contract, with wire conformance checks.
Do not duplicate business rules in a provider-specific agent integration.

Publish machine-readable JSON schemas, a manifest specification, component/property
catalog, binding/expression grammar and Python API documentation/stubs. All required
schemas and documentation resolve offline. Validate references as well as shape:
tags, bindings, view IDs, assets, script registrations, triggers and component types.
Diagnostics include stable codes, severity, file and JSON pointer or line/column
where available. Unsupported schema versions or fields fail explicitly; only
documented extension fields may round-trip. Never silently discard authored data.

Designer saves must preserve supported content outside the selected edit, stable
IDs and Python source. Deterministic formatting applies to structured artifacts;
do not reformat unrelated files or rewrite Python on an unrelated visual edit.
Agents can create layouts, bindings, themes, configuration and scripts using the
same capabilities as engineers. Arbitrary React/TypeScript in a view document is
not a new execution channel. Custom component packages use the shared, versioned
Designer/runtime extension contract and explicit installation/build review; missing
components produce actionable diagnostics rather than silently changing a screen.

## CLI and Designer workflow

Provide a small Rust CLI as an adapter over shared project/application services.
Scaffolding and validation work without a running gateway, account, GUI, Node,
Python interpreter or agent subscription. Script syntax/execution checks that need
Python are separate, explicit commands and report interpreter requirements. Do not
execute project scripts, hooks, package installation or network access while opening
or validating a project. No bundled model SDK or mandatory external AI service.

The following is an illustrative command contract, **not installed commands today**;
final names/options are owned by CODEX-DY:

```text
owhmi project init ./line-a
# Engineer or external agent edits the files using any editor.
owhmi project validate ./line-a --json
owhmi project diff ./line-a --base <revision> --json
owhmi project preview ./line-a
owhmi project publish ./line-a --gateway <name> --expected-revision <revision>
```

Also support inspection/catalog export, explicit migration and deterministic export
of a validated revision. CLI output has a versioned JSON mode, documented exit codes,
noninteractive behavior, bounded resource use and actionable conflicts. Preview
reuses the web Designer/runtime and synthetic tag sources. Export/schema/validation
must not pull the web server into the domain library or start listeners implicitly.
The core generation/edit/validation loop does not require MCP. A future optional
MCP adapter can call the same services if a concrete workflow justifies it; no
provider-specific integration is a v1 dependency.

## Local and remote authoring

**Implemented on Windows, 2026-12-27.** The [CLI workspace preview](../agent-projects.md#preview-a-workspace-in-designer)
serves a read-only machine simulation over authenticated loopback WebSockets.
Designer polls the selected project, checks the last accepted base and retains
the last good screen on validation failure. For existing script-free projects,
[gateway screen review](../screen-revisions.md#pull-and-stage-from-the-cli) supports offline comparison and authenticated staging of titles and static labels. Designer resolves overlapping text edits before staging. Shared undo and full workspace synchronization remain open.

- **Local checkout:** a CLI development service serves the browser Designer and
  watches one explicitly selected workspace. Browser filesystem access is not a
  prerequisite. The service accepts only the selected root, authenticates sessions,
  enforces origin/host checks and binds to loopback by default. It is a separate
  authoring process, not a requirement on a low-resource production gateway.
- **Remote gateway:** the engineer/agent works in a local checkout, pulls or exports
  a revision, and submits a validated changeset through the authenticated gateway
  project protocol. The remote Designer observes accepted draft events. No shared
  network filesystem or SSH access to gateway internals is required.
- **Optional desktop:** a host adapter supplies workspace access but shares the
  project contract, reconciliation rules and renderer with browser authoring.

Raw filesystem edits do not currently go through ProjectStore's save/version/event
path. Watcher notifications therefore cannot be treated as committed revisions.
The development service must reconcile a complete validated snapshot, using content
identity and an expected base revision. Coalesce noisy/duplicate notifications and
detect missed events by rescan; metadata timestamps alone do not establish identity.
Multi-file changes become one accepted draft transaction only after validation and
a stable snapshot check. Watch mode may refresh a valid draft automatically;
explicit reconcile/validate remains available for deterministic agent workflows.

Dirty Designer buffers and external edits need three-way comparison against a known
base. Preserve both variants and show a conflict when they overlap; never use silent
last-writer-wins. Invalid/partial writes or Git merge markers remain visible as
diagnostics while the last valid preview continues. Undo must not revert another
writer's changes without revision checking. Batch renames, deletions and binding
updates use the same transaction/reconciliation path. Reject traversal, symlink
escapes and case-colliding project paths consistently across supported platforms.

## Team source-control workflow

The [team repository contract](project-engineering.md#team-repositories-and-agent-friendly-collaboration)
requires a standalone application checkout, optional Git/GitHub branch and review
workflow, provider-neutral agent instructions, offline CI validation and a
two-developer reconciliation fixture. Engineers can combine visual editing and
external coding agents while reviewing the same text source. Built-in Git UI and
live collaborative co-editing remain separate optional work.

Source review includes validation and rendered-preview evidence identifying the
candidate revision. Pulling or merging source never implicitly publishes it;
deployment permissions and expected gateway revision remain separate. Scaffolding,
conflict handling and clean-checkout reproduction are v1 implementation gates,
not existing supported capabilities.

## Draft, preview and production

Opening/editing files affects source/drafts only. Preview uses mock or recorded data
and does not connect to plant devices, run scripts or write tags implicitly. Explicit
script tests run in an isolated test context; subprocesses alone are not a security
sandbox. Live commissioning remains a separate authenticated and authorized mode.

Publishing is an explicit operation under CODEX-DR: validate the complete candidate,
check the expected revision, authorize the caller, record an audit event and switch
to an immutable published snapshot. Record authenticated principal, revision and
result; a client-supplied agent name is descriptive metadata, not proof of identity.
Editing credentials/roles, writing live tags and publishing are separate capabilities.
An engineer may deliberately grant deployment automation publish access; external
editing itself never grants it. Failed validation/conflicts leave production on its
prior revision. Rollback is an authorized publication, not an edit of audit history.

## Delivery and proof

| Task | Responsibility | Required evidence |
|---|---|---|
| DW | Direction and architecture reconciliation | Consistent plan, vision, architecture and board |
| DX | Portable project contract and offline schemas | Existing-project migration; stable round trips; checkout without private database |
| DY | CLI, scaffolding and local preview service | Headless generation/validation; structured errors; authenticated revision-checked remote submission |
| DZ | Designer external-edit reconciliation | Concurrent editor/agent conflicts, multi-file changes, undo, reconnect and browser workflow |
| DR (existing) | Draft/publish authority | CLI and Designer share atomic publication, authorization and rollback |

DX coordinates with DM schema extraction. DY's offline commands can land before
DR; publish is unavailable until DR's gates pass. DZ shares DQ's browser delivery
and DR's revision protocol. Do not make security fixes wait for authoring features.
MCP, a built-in AI chat interface and dynamic executable plugin loading are deferred.

The release fixture creates a project from terminal tools without launching the
Designer, adds tags/alarms, a custom layout/theme and a Python script, validates it,
and opens the same source in the browser Designer. An external change updates its
preview; a concurrent dirty edit conflicts without data loss. An invalid source
fails with file-level diagnostics. Runtime stays on the prior published revision
until explicit authorized publish; denied/stale publish and rollback are tested.

Run the fixture from a clean application checkout using documented commands. Repeat one change manually and through an agent-authored patch. Compare the resulting project IDs, bindings and validation output. Record elapsed time, interventions and failed checks. Reproduce the checks offline without an agent. CI must fail on an invalid binding even if the previous preview rendered correctly.

### Pump-screen acceptance scenario

The [transfer station](../pump-station.md) covers offline generation, binding validation, synthetic controls, rendered evidence and local package rehearsal. It uses a dedicated browser template and a shared diagnostics component. General layout authoring, concurrent draft reconciliation and authorized gateway publication are still outstanding.

DX/DY/DZ/DR must demonstrate this concrete instance of the release fixture:

1. From a clean source checkout, inspect the component and tag catalogs and create
   a pump screen with running/fault status, start/stop controls, a speed setpoint,
   a high-pressure alarm and a pressure trend. Include its tag/alarm configuration,
   theme and an ordinary Python source file without executing it on open.
2. Validate the project offline. Include an intentionally invalid tag binding,
   check its stable file-level diagnostic and correct it using the shared tools.
3. Open the same source in the browser Designer using synthetic or recorded data.
   Exercise status, controls, alarm and trend against the test fixture. Inspect
   the rendered screen and correct a deliberate layout defect, such as a clipped
   label. Record visual evidence separately from schema-validation results.
4. Keep the Designer open while a terminal edit updates the draft. Confirm that
   preview feedback identifies the accepted revision, invalid intermediate edits
   preserve the last valid preview and overlapping visual/external edits preserve
   both versions for conflict resolution.
5. Present the candidate diff, validation results and preview evidence for engineer
   review. Production remains on its prior revision until explicit authorized
   publish; denied/stale publication and rollback retain the existing release gates.

Use deterministic fixtures in CI without an LLM/API dependency. Record manual
agent-assisted usability and Linux/macOS/Windows browser runs separately from tests.
Before advertising time savings, compare a fixed authoring scenario with and without
agent assistance, including review/correction time and identical correctness criteria.
Record the agent/tool versions and limits rather than implying universal compatibility.

## Current evidence and limits

[ProjectStore](../../crates/project-store/src/store.rs) already loads TOML/JSON and
Python source paths, maintains version metadata in `_index.sqlite`, and broadcasts
changes through `save_artifact`. This is a useful starting point, not a supported
external-edit/CLI synchronization contract. Schemas, offline scaffolding, safe
reconciliation and draft publication above remain implementation tasks.

## Project engineering clarification

The [project engineering plan](project-engineering.md) specifies Git-ready scaffolding,
optional AGENTS.md and CI examples, text-authored interface actions, paired component
extensions, Python jobs/environments and target-aware deployment. The intended
workflow supports a browser preview alongside an external editor or agent in the same checkout. GitHub is optional; no remote creation or push occurs implicitly. DX/DY/DZ
must expose validation, script-test results and preview diagnostics to both clients.
EB/EC provide script testing and environments; ED wraps DR publication for deployment.
All supported project configuration has a text representation; assets may be binary.
TOML/JSON/Python remain the base formats, with TS/TSX/CSS only inside explicit custom
component packages. XML and arbitrary executable view properties are not added.
