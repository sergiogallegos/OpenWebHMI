---
id: CODEX-DY
title: Add headless project CLI and local browser preview service
owner: codex
phase: 4
status: in-progress
created: 2026-09-27
last-update: 2026-12-28 codex [GPT-6]
---

# CODEX-DY — Add headless project CLI and local browser preview service

## Brief

### Goal

Enable engineers and terminal agents to generate, inspect, validate, preview and submit the same projects used by the Designer.

### Context and dependencies

DX project contract; DN shared services where needed; DQ preview assets. Offline commands can land first; DR gates all remote publication.

Authoritative contract: [agent authoring plan](../../planning/agent-authoring.md).
Read root/scoped AGENTS.md and VISION.md before implementation.

### Required behavior

- Build a small Rust CLI adapter with init, inspect/catalog, validate, diff, explicit migrate/export and preview operations. Final command naming is documented with examples.
- Provide versioned JSON results and exit codes; core offline commands require no GUI, running gateway, Node, Python, model SDK or network. Separate explicit Python checks from project validation.
- Scaffold example source and concise provider-neutral project instructions, schemas and Python API documentation; a specific agent product is not required.
- Serve the browser editor for an explicitly selected local workspace using loopback defaults, authenticated sessions, origin/host checks and bounded/path-safe access. Use synthetic preview data; never run scripts or contact PLCs implicitly.
- Pull/submit revisions via the existing authenticated project protocol; publish requires explicit action, capability and expected revision under DR. Do not implement a parallel transport or private database writer.

### Acceptance and validation

- [x] Deterministic headless fixture creates a complete project with layout, bindings, alarms and a Python source file; invalid inputs produce stable JSON errors.
- [x] Offline validation/scaffolding opens no network connections and executes no project code, hooks or installs. Missing Python is reported only for commands requiring it.
- [ ] Local service access/path/origin tests and paired browser smoke pass; stale or denied publication leaves runtime unchanged.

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

Scaffold README, provider-neutral AGENTS.md, .gitignore, sample test/simulation data and optional CI validation instructions. Do not create/push remotes or run hooks implicitly. Expose shared EB script-test/log results and ED target/export/preflight operations with structured CLI output; core offline commands still need no Python/Git/agent.

### 2026-10-18 23:13 codex [GPT-6] — agent-assisted interface workflow clarification

The maintainer approved the explicit [agent-assisted HMI/SCADA workflow](../../planning/agent-authoring.md#agent-assisted-hmiscada-engineering)
and [pump-screen acceptance scenario](../../planning/agent-authoring.md#pump-screen-acceptance-scenario).
Original brief and open status are preserved; implementation has not started.

DY supplies catalog inspection, offline diagnostic/correction results and a documented
way to inspect or capture the rendered browser preview with trusted browser tooling.
Preview diagnostics/evidence identify the candidate revision and synthetic fixture.
The pump screen includes status, start/stop controls, speed setpoint, high-pressure
alarm and pressure trend. Validation must expose an intentionally invalid binding
and support its correction. No LLM is required in CI. MCP remains a deferred optional
adapter over these same services and permissions, not a DY implementation dependency.

### 2026-10-24 07:16 codex [GPT-6] — team repository coordination

The [team workflow](../../planning/project-engineering.md#team-repositories-and-agent-friendly-collaboration)
clarifies scaffolding for an independent HMI application repository, provider-neutral
README/AGENTS.md, ignore rules, offline schemas/catalogs, simulation and optional CI.
Document explicit developer Git initialization/remote/push actions and structured
agent validation/preview results. Prove clean-checkout reproduction with DX/DZ;
no implicit hooks, network access, production credentials or LLM are required.
Original brief and open status are preserved; implementation remains pending.

### 2026-12-20 19:55  codex [GPT-6]

Added offline project init, catalog, inspect, validate and preview with versioned JSON diagnostics. Verified synthetic controls in local Chrome on macOS. Rust workspace and three frontend runs passed. Authenticated workspace service, diff, migration, revision submission, other OS/browser checks and physical PLC testing remain pending.

### 2026-12-20 20:07  codex [GPT-6]

Exercised the seven-page assembly snapshot, manual cycles, synthetic rejects, fault history, I/O, maintenance, PNG logo and compact import in Chrome on macOS. Rust workspace passed 194 tests. All 199 frontend tests passed three times. Builds passed with frontend chunk warnings. Individual faceplates, live data and cross-browser validation remain pending.

### 2026-12-20 20:15  codex [GPT-6]

Verified motor, cylinder and valve controls, read-only camera and sensor cards, Stop across pages and fault release in Chrome on macOS. Rust workspace passed 194 tests. All 202 frontend tests and two graphics catalog tests passed three times. Builds passed with frontend chunk warnings. No hardware, other browsers or MCP integration tested.

### 2026-12-20 20:31  codex [GPT-6]

Added project edit, diff, preview --base and reviewed apply to a fresh directory. Verified eight pages and twelve signals in macOS Chrome. The Logix baseline correctly reported four missing tags. Workspace tests passed (197 Rust, 202 frontend and 11 offline inventory tests, the latter two suites three times). Frontend chunk warnings remain. No physical PLC, concurrent editing, remote publication or other browsers tested.

### 2026-12-26 18:43  codex [GPT-6] — [engineering priorities](../../roadmap.md#engineering-priorities)

Prioritize the CLI as the primary interface for editors, agents and CI. The [walkthrough](../../engineering.md) exercised a label edit, plan, generation, validation, snapshot export and evidence review. Review correctly reported incomplete observations and seven unmapped devices. No visual checks ran for this example.

### 2026-12-26 19:36  codex [GPT-6]

Added the [pump template](../../pump-station.md) and Linux acceptance workflow. Three Chromium runs passed binding quality, duty transfer, manual speed and stop, pressure alarm recovery, deliberate clipping detection and hourly comparison over a simulated day. The unrelated Cell 1 Windows screenshot baselines differed on Linux by the same amounts with the original and extracted browser harness. Both passed layout checks at all 11 sizes in each theme. No baseline updates, Windows run or physical testing.

### 2026-12-27 22:06  codex [GPT-6]

Added [project merge](../../agent-edits.md#merge-saved-revisions) for three saved projects. The command validates the inputs, reports overlapping fields with all three revision IDs and writes a clean result to a new directory. Review and apply use the current engineering revision as their base. The three new tests failed on the previous CLI. Three Windows runs passed all 18 CLI tests plus targeted formatting and Clippy checks. The assembly command rehearsal produced three stations and 12 signals with matching merge, diff and preview review IDs. No browser rendering, live draft service, PLC connection or publication ran.

### 2026-12-27 22:20  codex [GPT-6]

Verified the first two acceptance items for the offline simulation scaffold. The machine fixture includes a disabled alarm proposal and disabled Python example. The loader sees no active alarms or drivers. The code paths use local file operations with no interpreter, hook, installation or network calls. Tests run the CLI with a cleared environment. A separate clean-copy rehearsal rejected a modified script without creating its execution marker. No network packet capture ran.

Added JSON command discovery, machine planning, revision validation, [workspace migration](../../agent-projects.md#create-a-standalone-workspace) and [evidence export and review conditions](../../requirements.md#review-reported-simulation-results). The new behaviors failed against the earlier CLI. All 23 Windows CLI tests passed three consecutive runs, plus targeted build, formatting and Clippy. The sample correctly blocked on incomplete evidence and seven omitted addresses. The browser workspace service, authenticated pull and submission, and full publication acceptance remain open. No browser, equipment, Linux, macOS or full workspace run in this pass.

### 2026-12-27 22:37  codex [GPT-6]

Added [automated machine browser verification](../../agent-projects.md#verify-the-rendered-machine) with the built Designer, CLI revision checks, screenshots, simulated readings and JSON diagnostics. The regression caught the incorrect default station layout before Designer forwarded the selected palette to the shared renderer. A long station label failed the layout check and a CLI rename fixed it. Three Windows Chrome runs verified the correction, five device states, stale and drifted project rejection and output reuse refusal. The separate merged inspection candidate returned 12 device readings per state and 18 verified screenshot hashes across two viewport sizes.

Designer, Runtime, component library and protocol TypeScript checks, tests and builds passed. Strict checks passed for the two browser scripts. This uses a disposable browser and loopback static assets. No authenticated workspace, external-edit watcher, gateway submission, physical PLC or other OS validation ran.

### 2026-12-27 23:26  codex [GPT-6]

Added [project serve](../../agent-projects.md#preview-a-workspace-in-designer)
for a selected generated machine and a separate trusted Designer build. The CLI
opens a random loopback port, serves a fixed asset set and checks host, origin
and a per-process capability on WebSocket upgrades. Each request reads a
bounded simulation snapshot after two matching validations. The selected
directory and all source paths stay under CLI control. A filesystem writer
can still race validation. Use a trusted local checkout.

Windows passed 26 CLI tests, targeted formatting, Clippy and a debug build.
The existing locked tungstenite 0.30.0 package is now a direct CLI dependency
under MIT or Apache-2.0. No dependency versions changed. The startup and
missing-entry regressions failed before implementation. The Windows Chrome
fixture rejected bad host, origin, credential, extra project selector, static
source access and a nested directory junction. Three runs measured median
authenticated exchanges of 13.38, 13.36 and 13.96 ms over seven samples each
on the assembly fixture. Measurements include CDP, WebSocket setup, validation,
reply and close, excluding polling and rendering. Remote pull, submission and
publication checks remain open.

### 2026-12-27 23:35  codex [GPT-6]

Added `project pull`, offline `project changes` and `project submit --reviewed` for existing script-free gateway screens. The review includes pending edits and binds the candidate to the endpoint and both revision counters. Submission stages only. CLI discovery and authenticated pull failed before wiring. A rehashed file with credentials in its endpoint exposed them in offline output before validation was added. Windows passed 34 CLI tests, formatting, Clippy and debug build. TLS uses the locked rustls 0.23.46 and platform roots. No dependency versions changed. Live WSS and full workspace synchronization remain open.

### 2026-12-27 23:51  codex [GPT-6]

Added read-only `project reconcile DRAFT.json --reviewed ID` for a lost staging acknowledgement. The original CLI returned usage. Tests cover a dropped reply, unchanged baseline, matching draft, competing author, changed local file, denied role, publication and rollback. Windows passed 36 CLI tests and targeted formatting and Clippy. A child process using isolated test roots verified a successful WSS pull, unknown issuer and wrong IP against a local TLS test peer. No deployed endpoint or external trust changes.

### 2026-12-28 23:04  codex [GPT-6]

Exercised CLI pull, offline changes, reviewed submit and reconciliation
with a standalone DraftAuthor in the Windows shared pilot. The gateway
returns the schema, identity, version and published screens needed by the
existing CLI. No new source format or CLI command. See DR for browser
and journal evidence.

## Claude review

## Verdict
