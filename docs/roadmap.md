# OpenWebHMI — Roadmap

> The December 26 engineering priorities supersede earlier Designer delivery assumptions. Phase history records how the current software developed. The [board](agents/board.md) tracks implementation and review.

> Phased plan to **OpenWebHMI 1.0**: an Ignition-class open-source SCADA/HMI platform. Each phase has a single, testable exit criterion. **Until physical PLC hardware is available to the project, phases 1 through 3 exit on a documented EtherNet/IP simulator** (see Phase 1). Real-hardware validation is a hard gate before tagging 1.0 — see [Real-hardware validation gate](#real-hardware-validation-gate-pre-10).

This is a **plan**, not a contract. Sequencing reflects what unlocks the next phase, not what would feel completion-shaped to ship in isolation. See [`docs/architecture.md`](architecture.md) for the system being built.

The [Automated Cell 1 walkthrough](machine-profiles.md) covers the current offline sample, wizard and simulator-tested monitoring export. Physical hardware qualification, complete screen parity and managed deployment remain open.

## Where we are · December 2026

- **Available for evaluation.** The [four demo kits](../README.md#try-the-demos) illustrate EtherNet/IP assembly, OPC UA cooling, TwinCAT ADS packaging and virtual CNC milling. Each separates offline simulation from connected commissioning.
- **Experimental authoring.** The [requirements workflow](requirements.md#generate-from-a-structured-brief) compiles a versioned station brief into an offline plan, project and Designer snapshot. Proposed addresses remain unverified. The CLI does not execute acceptance checks.
- **Pump acceptance.** The [transfer template](pump-station.md) supports offline CLI generation, Chromium checks, a Python daily CSV and local target rollback. The [Linux gateway check](pump-station.md#verify-a-selection-on-a-local-gateway) verifies Modbus inputs, alarms, history and authenticated screen rollback. The [deployment CLI](application-deployment.md) stages, publishes and restores screen text, numeric alarm limits and historian settings together on a running gateway. A [read-only Modbus TCP monitor](application-deployment.md#deploy-read-only-modbus-mappings) also supports input swaps and polling changes. General driver replacement and collaborative draft editing remain open.
- **CPython releases.** [Offline preparation](python-environments.md) pins trusted source and local pure Python wheels on Linux. [Live Python deployment](python-environments.md#publish-and-roll-back-live-on-linux) switches handlers, dependencies and reports locally while preserving the running gateway and driver configuration.
- **Next priorities.** Make the same change reproducible from an editor, a coding agent and offline CI. Extend mapping, rendered acceptance checks and revision comparison.
- **Release work.** Driver recovery, command correctness, secure publishing, workload measurements and sustained hardware validation remain open. The historical phase descriptions below do not establish production readiness.

## Engineering priorities

Accepted 2026-12-26. Priority indicates where engineering effort goes. [Task status](agents/board.md) and release evidence are tracked separately.

| Priority | Work | Evidence required |
|---|---|---|
| P0 | Gateway, commands and drivers · BC–BH, BI–BQ, DA, CR | Authorization, quality loss, reconnect, resource limits and the existing hardware gate pass independently of UI work. |
| P0 | Source and CLI · DW–DZ | A clean checkout supports manual and agent edits, stable IDs, machine-readable catalogs, file diagnostics and reproducible drafts. Conflicting edits preserve both versions. |
| P0 | Components and simulation · CD, EF, EL, EU, EV | Run the [pump scenario](planning/agent-authoring.md#pump-screen-acceptance-scenario) with a deliberately bad binding and clipped label. Record corrected behavior and screenshots against the reviewed revision. |
| P1 | Optional CPython · CL, EC, EB | Linux worker upgrade and rollback passed with a local wheel. [Read-only report jobs](python-reports.md) passed Linux CLI and browser downloads. [Scheduled application jobs](python-jobs.md) support declared tag reads, owner cancellation and offline tests. [On-demand jobs](python-on-demand.md) support [role-filtered catalogs](python-on-demand.md#configure-a-job-catalog), [typed job inputs](python-on-demand.md#declare-typed-job-parameters), independent queues, searchable private history across release changes, automatic browser progress checks and authenticated cancellation. [Mixed-load trials](python-capacity.md) covered all eight queues, report generation and one simulated tag handler. [Project limits](python-capacity.md#configure-calculation-limits) control fair access to shared calculation slots, queue depth and worker budgets. [Persistent scheduled history](python-jobs.md#inspect-schedule-history), opt-in retries and missed-run policies passed Linux simulator checks. Sustained load qualification remains open. Validate additional target platforms separately. |
| P1 | Portable delivery and browser inspection · EY, DQ, CN, EZ | Start locally without a developer toolchain. Prove CLI and browser review on all three OS targets. Show loss of live quality and reject preview writes. |
| P1 | Publication and maintenance · DR, ED, CJ, FA | Reject stale or unauthorized candidates, verify the active revision and reproduce a fault from redacted diagnostics. Rehearse rollback. |
| P2 | Optional visual editing | Maintain existing form edits. Consider enhancements after evidence of a specific review or inspection problem. |

Desktop packaging (DV), a standalone IDE, drag-and-drop authoring and expansion of embedded code editors are deferred. Preserve existing installations and file compatibility. The CLI and shared services must cover the workflow without automating Designer. Browser tests still verify what operators see.

## Shared-server pilot

Accepted 2026-12-27 following the [capability review](../output/OpenWebHMI_Capability_Review.md). Exercise one gateway and a loopback controller simulator with two Runtime operators and a read-only observer. Record independent screen state, device request counts, authorization decisions and the audit trail through a stalled browser, reconnect, alarm trip, competing commands and gateway restart. The two-Designer recovery exercise covers engineering drafts only.

| Order | Work | Required evidence |
|---|---|---|
| 1 | P0 · FB · Live subscriptions | Force a single change during snapshot handoff, then silence. Both clients converge. Overflow one reader and recover it from a fresh snapshot while the other stays current. |
| 2 | P0 · FC · Signal freshness | Freeze a periodic source with its connection open. Distinguish zero, unchanged healthy data, stale data and loss across displays, alarms, history and scripts. Test recovery and change-only sources separately. |
| 3 | P0 · FD · Alarm occurrences after CF | [Windows simulator](station-production.md) verified separate trips after restart. Two operators raced to acknowledge the earlier trip and two observers agreed on the result. The Viewer caught up after a browser stall. Both Chrome screens followed the jam and low-air clears. A separate gateway restored all eight transitions and three occurrence records. The [combined pilot](machine-commands.md#shared-gateway-pilot) passed three Windows runs with two Operators and a Viewer. Each recovered the same active trip after restart and displayed its acknowledgment. The [live demotion check](machine-commands.md#change-an-operator-to-a-viewer) stopped a pending Start before dispatch. Signing back in as Viewer preserved the alarm and disabled acknowledgment. |
| 4 | P0 · CR with EM and BT · Command arbitration | Windows [simulator checks](machine-commands.md#reproduce-without-hardware) covered equipment arbitration, stale revisions, lost replies and retained outcomes. Two Operators raced confirmed, scaled setpoints with a read-only Viewer. BT verified [raw write rejection](gateway-drivers.md#raw-writes-across-reconnects) across Modbus reconnect. A [gateway crash during Modbus dispatch](machine-commands.md#gateway-interruption-during-dispatch) left one applied write. Operator and Viewer recovered its unknown outcome without replay. The earlier concurrent Rockwell timeout did not recur in twelve repeats. |
| Parallel | P1 · FA with DY · Offline reverse references | Locate a tag's uses in views, bindings, alarms, history, commands, scripts and reports by revision, stable ID and source location. Mark dynamic references unresolved. Prove no script execution, network calls, writes or activation. |

Keep the following work in the existing briefs.

- **Delivery and access.** EY/BV cover clean Windows installation, kiosk and service restart. ED/BE must time a clean-host restore including identity, certificate references, journal and history. The [draft-only screen pilot](screen-revisions.md#give-an-agent-draft-access) passed three Windows runs with CLI staging, administrator publication and rollback, an Operator browser and no simulator writes. Full application deployment remains separate.
- **Reusable examples.** EP verified [two instances of one VFD template](agent-projects.md#simulate-two-variable-frequency-drives) in offline simulation, including reordering, isolated manual speed changes and automatic feedback. Three [cooling simulator runs](../examples/projects/cooling-plant/README.md#verify-source-loss-and-recovery) verified missing measurements, trend gaps and recovery. Three Windows [PackML checks](gateway-drivers.md#packml-recovery-on-loopback) verified hold, heartbeat loss, counters and two interruptions per run on loopback ADS/TCP. TwinCAT router recovery is unverified. CD retains touch, units and accessible status.
- **History and capacity.** Keep durability in DS, bounded queries in CG and load measurements in DT. Compare actual device requests with one and ten subscribers. The [nine-station trial](planning/nine-station-capacity.md) delivered all expected updates to 1, 5 and 20 clients on Windows loopback. Each ten-second run published 18,000 synthetic updates across 2,000 tags and stored 1,800 changes. The [eight-pen trial](planning/month-trend.md) returned 16,000 verified averages in 2.51 seconds at the median while writing about 1,000 samples/s in an optimized build. The [batched writer trial](planning/month-trend.md#batched-ingestion) recovered 450,000 samples at scheduled rates of 2,500/s and 5,000/s. One burst query took 6.68 seconds. The gateway now supports [opt-in retention and a disk reserve](historian.md#retention). The [combined trial](planning/month-trend.md#live-recording-during-maintenance) exercised the live recorder during eight queries, pruning and backup. A [five-minute Windows trial](planning/month-trend.md#burst-recovery-under-continued-recording) verified 900,000 publications after reopening and cleared the burst backlog in 8.76 seconds while recording continued. Restore used a 1.11 GB WAL. Next exercise storage pressure and the 72-hour soak on reference hardware. Profile certification remains open.

Full English/Spanish localization stays post-v1 unless a deployment requires it sooner. The pilot leaves canvas expansion, recipes, clustering, distributed failover, ERP, MES, OEE, genealogy, compliance certification and an extension marketplace outside v1.

## Gateway integration order

[First run and driver delivery](planning/first-run-and-drivers.md) prioritizes Rockwell EtherNet/IP hardware validation, then OPC UA, Modbus TCP/RTU, MQTT and Beckhoff ADS. Native Siemens S7 follows those five as a post-v1 extension. The [gateway routes all five project driver types](gateway-drivers.md). A mixed simulator test covers OPC UA loss while Modbus TCP continues. Local tests cover OPC UA restart recovery and an encrypted client read with mutual certificate trust. The North Loop kit adds a CompactLogix OPC UA bench exercise. Broader server compatibility and sustained hardware qualification remain open.

## Beta planning horizon — updated 2026-10-24

The planning assumption is **at least another year before a public beta**:
October 2027 or later, subject to scope, contributor capacity and validation.
This is a planning horizon, not an announced release date. The original per-phase
month estimates below are historical sequencing estimates, not a current calendar
forecast or evidence of release readiness.

A beta is a deliberately bounded evaluation release, separate from production
1.0. Before announcing it, publish the supported drivers, platforms and measured
workloads; resolve security and command-correctness blockers for that scope; and
prove the browser authoring/runtime flow, reconnect behavior, restart recovery,
and backup/restore with a repeatable demo. Record hardware evidence and known
limitations explicitly. Private simulator demos and feedback can precede beta.
The full v1.0 capacity, platform and 24-hour Rockwell hardware gates remain in
force before 1.0. Edge + cloud and manufacturing expansion do not block the
initial local SCADA/HMI beta.

## Accepted restart program (2026-09-27)

The [engine and capacity plan](planning/engine-and-capacity.md) replaces the old
10K ceiling with a **50K-tag / 50-client Medium target**, 30-day selected history,
and a separate low-resource Edge profile. These are unproven release targets.
The reusable Rust engine is a first-class deliverable; the gateway must be its
consumer rather than the only usable host.

Delivery order: baseline/research (DK/DL); measurement harness (DT); existing
security and driver fixes; schema/domain extraction (DM) and service context (BX);
engine API (DN); minimal feature profiles (DO); Axum transport (DP); browser
delivery (DQ) and safe publishing (DR); historian ingestion/retention (DS with CG);
frontend upgrades (DU); final capacity and platform proof (DT/CK/CN). Desktop
packaging and performance work (DV) is deferred. Existing Phase 0–4
sections below describe the original feature ladder, not evidence that this
restart program is complete.

Release requires a second engine consumer, actual Edge hardware, three-platform
gateway/browser evidence, Medium load and month-sized historian tests, backup
restore, a mixed-load soak and the existing 24-hour Rockwell hardware gate.
Manufacturing expansion remains behind these foundation gates.

Agent-assisted authoring is a v1 requirement: [open authoring plan](planning/agent-authoring.md).
DW records the decision; DX defines portable project source and offline schemas;
DY adds terminal scaffolding/validation and the local browser preview service; DZ
adds external-edit reconciliation and conflicts. DR owns shared publication for
the CLI and any browser client. A source-to-runtime fixture with browser verification is a release gate. The [pump-screen scenario](planning/agent-authoring.md#pump-screen-acceptance-scenario)
proves layout/control creation, bindings, alarms, trends, validation correction,
rendered preview inspection and engineer review before authorized publication.
Optional MCP may expose the same authoring services to compatible clients; its
implementation and built-in AI chat remain deferred.

The [team repository workflow](planning/project-engineering.md#team-repositories-and-agent-friendly-collaboration)
clarification (2026-10-24) requires standalone local HMI project repositories,
optional GitHub branches/pull requests, provider-neutral coding-agent instructions,
offline CI validation and two-developer conflict/clean-checkout proof under
DX/DY/DZ. ED/DR publish only an explicitly authorized validated candidate; Git
push/merge is never implicit deployment. A built-in Git client is not required.

The [project engineering plan](planning/project-engineering.md) (2026-09-29) adds
Git-ready manual/terminal-agent workflows, optional bounded Python jobs and basic
PDF/CSV artifacts (EB), reproducible Python environments (EC), and target-aware
publish/offline transfer (ED around DR). CL retains existing scripting API/trigger
ownership; EF owns the paired custom component authoring/package contract;
EE remains Phase 5. The experimental [SQLite adapter](python-databases.md) passed Linux simulation and is disabled by default. Full platform qualification remains open. Engine extraction serves internal modularity;
AGPL-compliant reuse is accepted. DV and native UI work are deferred.

---

## Phase 0 — Foundations (target: ~1 month)

**Goal:** the gateway, designer shell, and runtime client all build, start, and exchange one message end-to-end. No real PLC yet.

Deliverables:
- Cargo workspace populated: `gateway`, `protocol`, `tag-engine`, `driver-api` crates with skeleton APIs and unit tests.
- pnpm workspace populated: `apps/runtime-web`, `apps/designer`, `packages/protocol-ts`, `packages/component-library` with skeleton apps.
- Gateway binary: starts, opens SQLite, binds WebSocket, accepts a connection, responds to a ping.
- TS protocol package: types generated from Rust via `ts-rs`.
- Tag engine: in-memory store, pub/sub, **simulated provider** producing a sin wave + counter at 1Hz.
- Web runtime: connect, log in (hardcoded creds), subscribe to `system/sim/sin`, display value live.
- Designer: Tauri app launches, connects to gateway, shows tag list.
- CI: GitHub Actions running `cargo test`, `cargo clippy`, `pnpm lint`, `pnpm typecheck` on push.

**Exit criterion:** a sin-wave value flows `simulated provider → tag engine → WebSocket → web runtime` and updates in the browser at 1Hz. The Tauri designer launches on Mac and Windows and successfully authenticates.

---

## Phase 1 — Vertical slice: PLC tag in browser (target: ~2 months)

**Goal:** prove the platform end-to-end with one real driver. This is the hardest, most de-risking phase. After this, every later phase is mostly additive.

> **No physical PLC available during this phase.** Phase 1 therefore exits on a **simulated EtherNet/IP target** (a `pylogix`-compatible Python simulator, a recorded session, or `driver-rockwell` pointed at a Rockwell software emulator like Studio 5000 Logix Emulate). The driver code path is the *real* code path — only the wire endpoint is simulated. Bench-PLC validation is a hard gate before 1.0 (see [Phase 4](#phase-4--10-release-target-3-months) and [Real-hardware validation gate](#real-hardware-validation-gate-pre-10)).

Deliverables:
- `driver-api` finalized: `Driver` trait, `TagAddress`, `TagValue`, `Quality`, error types, supervisor.
- `driver-rockwell` wraps `rust-ethernet-ip` for connection, reads, writes and grouped subscriptions. [Polls and direct operations share a session](machine-commands.md#rockwell-commands-during-polling). The gateway supervises reconnection with backoff. Browsing remains pending.
- Driver supervisor in gateway: spawn, monitor, restart on panic.
- Gateway-side driver config UI in the designer (form-based; no visual canvas yet): host, slot, route path, polling rate.
- Tag binding model: a project with one view containing one `ValueDisplay` component bound to a tag.
- Tag write path: a `Button` component writes a hardcoded value to a tag, gateway authorizes, value reaches the simulated PLC.
- Quality propagation visible in the UI: on simulator disconnect, the value display shows a bad-quality state.
- A standing **EtherNet/IP simulator harness** in `examples/sim-rockwell/` so contributors without hardware can run the full Phase 1 flow.
- `wiki/drivers/rust-ethernet-ip-integration.md` filled in: supported PLCs, data types, known limitations, upgrade workflow, simulator-vs-hardware caveats.

**Exit criterion:** with the simulator running, a tag value updates live in the browser at the configured poll rate. A button click writes back and the simulator confirms the new value. Killing the simulator shows bad quality within 5s; restarting it restores good quality automatically. Demo recorded for the README.

---

## Phase 2 — Designer MVP (historical)

The form-based editor, tag browser and shared components remain available. The earlier canvas stretch goals have no v1 release dependency. Current acceptance starts with a versioned project, validates it offline and compares the simulated screen with operator requirements. Existing form edits must preserve the same file and runtime contracts.

## Phase 3 — Core SCADA features (target: ~3 months)

**Goal:** the platform is now SCADA, not just HMI. Alarms, history, scripting, auth.

Deliverables:
- **Alarm engine:**
  - Alarm config UI (per-tag conditions, priorities, messages).
  - State machine + persistence to SQLite.
  - `AlarmTable` component (live filtering, ack from UI).
  - Acknowledgement workflow + audit fields (who, when, note).
- **Historian:**
  - Per-tag logging config (rate, deadband).
  - SQLite-backed time-series store with `(tag_id, ts)` index.
  - Read API + aggregations (`raw, avg, min, max, count, first, last`).
  - `Trend` component (live + historical, multi-pen, zoom/pan).
- **Auth:**
  - Login UI for runtime; admin UI for users/roles in designer.
  - Roles include `Administrator`, `Designer`, `Operator`, `Viewer` and standalone `DraftAuthor`.
  - Per-view ACLs.
  - TLS via rustls (cert paths in gateway config).
- **Scripting (CPython worker subprocesses):**
  - Worker subprocess pool, JSON-RPC IPC.
  - Tag-change, timer and alarm handlers tracked by CL; UI-invoked job lifecycle by EB.
  - Explicit supported `system.tag`, `system.alarm`, `system.util` APIs. Named database/HTTP connectors are post-v1; unsupported APIs must not appear as working completions.
  - Typed Python API examples and test fixtures for code editors and agents. Maintain the existing script editor.
  - Per-script resource limits.

**Exit criterion:** the simulator-backed HMI from Phase 2 now (a) raises a high-temperature alarm, (b) trends a process variable for the last 24h, (c) requires login with an `Operator` role to write tags, and (d) runs a Python script that writes a derived setpoint based on two inputs.

---

## Phase 4 — 1.0 release (target: ~3 months)

**Goal:** prove a complete source-to-deployment workflow for a small plant, including the plugin SDK, documentation, browser review and release gates. Graphical editor expansion is deferred.

> **Driver scope expansion (2026-04-30).** The original Phase 4 plan listed OPC UA as the only second driver. Per maintainer direction, Phase 4 now ships **four new drivers** alongside Rockwell: OPC UA, Modbus (TCP+RTU), MQTT (generic + Sparkplug B), and Beckhoff ADS. Each lands as a real driver crate + simulator harness + simulator-driven CI integration tests + wiki entry + designer manual smoke step. Real-hardware validation remains the pre-1.0 gate for `driver-rockwell` only; the simulator-validation bar is the merge gate for the others. See the gateway integration order above for commissioning priorities.

Deliverables:
- **Four new drivers** (committed v1 scope, tracked separately):
  - `crates/driver-opcua` — [CODEX-W](agents/tasks/CODEX-W-driver-opcua.md). Validates the `Driver` trait against a fundamentally different protocol from EtherNet/IP. Opens up Siemens / Schneider / Beckhoff via OPC UA endpoints.
  - `crates/driver-modbus` — [CODEX-X](agents/tasks/CODEX-X-driver-modbus.md). TCP + RTU in one crate. The most common legacy protocol — every Schneider, Eaton, AB Micro, GE Versamax speaks it.
  - `crates/driver-mqtt` — [CODEX-Y](agents/tasks/CODEX-Y-driver-mqtt.md). Generic topic-to-tag mapping + Sparkplug B (the IIoT MQTT spec used in cloud-deployed Ignition). The required protobuf wire fields are implemented as first-party Rust `prost` message types against the public specification.
  - `crates/driver-ads` — [CODEX-Z](agents/tasks/CODEX-Z-driver-ads.md). Beckhoff TwinCAT (PLC + NC + I/O symbol access via ADS device notifications).
- **More components** (target: 25+ total): `Gauge, Pie/Bar/Line charts, AlarmBanner, MultiState, ProgressBar, Slider, Dropdown, Tabs, DataGrid`, etc.
- **Plugin SDK** (`packages/sdk` + Rust crate templates):
  - `cargo generate` template for a new driver crate.
  - `pnpm create` template for a new component package.
  - SDK docs page (`wiki/sdk/`).
- **Backup / restore:** project export to `.owhmi` archive; gateway-level backup including historian + alarm history.
- **Audit log:** every project change, alarm ack, manual tag write recorded with `(user, ts, action, target)`.
- **Reporting (lightweight):** bounded Python PDF/CSV jobs with authenticated downloads (EB), prepared optional environments (EC), and target-aware project export/publish (ED/DR). No ML platform or unrestricted access to internal gateway databases.
- **Docs site:** `docs.openwebhmi.org` (or repo-wiki for now) covering: installation, source editing, simulation, Python, deployment and maintenance.
- **Performance baseline:** documented results for 1k / 5k live tag scenarios.

**Exit criterion:** tagged `1.0.0` release on GitHub. Verify the gateway, project CLI, browser preview and runtime, alarms, history, scripting, five drivers, plugin SDK and documentation. A community contributor can submit a driver or component without core-team hand-holding.

### Real-hardware validation gate (pre-1.0)

Before tagging `1.0.0`, `driver-rockwell` **must** be validated end-to-end against real Rockwell hardware (CompactLogix or ControlLogix) for at least 24 hours of continuous operation. The validation run records: tag update rate vs configured poll rate, write round-trip latency p50/p95/p99, reconnect behavior across deliberate cable pulls, and any data-type or addressing edge case from `wiki/drivers/rust-ethernet-ip-integration.md` not exercised by the simulator. Findings land in `wiki/releases/1.0.0-validation-synthesis.md`.

If real hardware is still unavailable when the rest of Phase 4 completes, the release is held — we do not ship a 1.0 SCADA platform that has never seen a real PLC.

---

## Phase 5+ — Post-1.0 horizons

Phase 5+ does not change the v1.0 exit gate. The authoritative manufacturing
capability, dependency, storage, quality, packaging, and safety plan is
[`planning/manufacturing-platform.md`](planning/manufacturing-platform.md); the
built-in starter project is specified in
[`planning/manufacturing-demo.md`](planning/manufacturing-demo.md).

### Foundation release — planned after v1.0

- module contribution and module-owned storage/migration contracts;
- versioned project templates and deterministic scenario simulation;
- server-authoritative action/command authorization and audit;
- optional equipment hierarchy;
- semantic manufacturing facts, rebuildable projections, and quality metadata;
- manufacturing component pack and interactive line layout;
- initial Basic Machine HMI / Manufacturing Demo template.

### Manufacturing release — planned after the foundation

- production counters, targets, model context, machine state, and timelines;
- alarm/fault analytics built on the existing alarm journal and semantic facts;
- reproducible reporting data sources, definitions, PDF/CSV, and metadata;
- versioned downtime/loss policy, reason capture, corrections, and recalculation;
- OEE only after equipment boundaries, targets/planned time, production,
  downtime policy, and data-quality contracts are proven.

### Optional engineering services

- DV remains deferred pending a concrete desktop requirement.
- EE: named project-owned SQLite scripting, then separately scoped external connectors.
- ML and model-serving infrastructure remain deferred; ordinary application scripts and reports do not depend on them.

### Edge + cloud direction — accepted 2026-10-24

Preserve an evolution from one PC running gateway and browser, to a local server
with LAN clients, to independent gateways at sites around the world connected to
optional central services. Those services may be self-hosted or offered as a
managed cloud service. This is post-1.0 direction, not a shipped capability or a
dated delivery commitment, and remains independent of the manufacturing track.

| At each site / edge | Optional central services |
|---|---|
| PLC connectivity, local HMI, alarms and operational scripts | Authorized remote dashboards and visibility across sites |
| Local selected history and bounded outbound buffering | Central selected history, analytics, reporting and business logic across sites |
| Startup, authentication and operation without internet | Gateway health, backups and controlled project deployment management |

PLCs retain machine control. Logic needed for local operation stays local;
cross-site calculations and scheduled reporting may execute centrally. Each
gateway remains authoritative for local actions and deployed project state.
Central services show connectivity and data freshness explicitly, including
source quality and gaps. A network outage must not stop local operation.

**Preparation during v1:** retain storage/transport adapter boundaries, versioned
project and wire contracts, source timestamps and quality, and explicit
publication. Document future gateway/site/tag identity boundaries without adding
tenancy or distributed infrastructure to the v1 engine. The low-resource Edge
profile is a local workload target; it does not imply cloud connectivity.

**Implementation sequence after v1.0:**

1. Pilot selected telemetry from one gateway over an explicitly enabled, secure
   outbound connection. Define versioned event identities, acknowledgements,
   duplicate handling and ordering; use a durable outbound queue with bounded
   disk use, retention and visible overflow/gap policy. Prove recovery after
   internet loss and process restart. MQTT/Sparkplug is a candidate transport;
   the existing MQTT driver is not a complete export or synchronization service.
2. Add multiple gateways and sites with enrollment, certificate rotation and
   revocation, customer/site access isolation, consistent units and source
   timestamps, site time zones, freshness indicators and configurable data export.
   Size central ingestion, retention and queries independently of per-gateway
   capacity. Regional hosting and data-residency requirements need an explicit
   deployment decision before a worldwide hosted offering.
3. Add fleet health, recoverable backups and revision-checked project deployment.
   Keep telemetry upload, project publication and operator commands as separate
   contracts. Remote commands require a later explicit scope decision, local
   authorization, deadlines, audit and outcomes; reconnect never replays stale
   setpoints. Shared multi-customer hosting needs its own isolation validation.

Cloud/provider accounts are never required for standalone use. Do not select a
mandatory cloud provider, central database or cluster architecture before the
pilot workload and operating requirements justify it.

### Later — exploratory or deferred

- recipes/changeover and maintenance/PM are strong candidates after the command
  and module-storage contracts;
- part/process data precedes SPC and traceability;
- SPC, energy/sustainability, and equipment health require their own validated
  domain models and remain exploratory;
- traceability, Andon, MES integration/execution, and advanced ML are deferred
  until their identity, event, and evidence prerequisites exist;
- responsive/PWA runtime, redundancy, more drivers, historian backends, and
  Designer assistance remain independent post-1.0 tracks. Optional hosted
  management follows the edge + cloud direction above.

All modules preserve Linux, macOS, and Windows support for the gateway, CLI and browser tools. Platform-specific integrations remain optional adapters.

---

## Cross-cutting principles

These hold across every phase:

1. **Simulator validation before merge; hardware validation before 1.0.** Driver work merges to `main` after end-to-end validation against a documented simulator (the `examples/sim-rockwell/` harness for the Rockwell driver, equivalent harnesses for future drivers). Real-hardware validation against a physical PLC is a **hard gate before tagging 1.0** — see Phase 4's [Real-hardware validation gate](#real-hardware-validation-gate-pre-10). This rule replaces an earlier "real hardware before merge" stance, which was inconsistent with the simulator-first reality of Phase 1.
2. **Browser-first.** Until 1.0, every UI feature lands in the web runtime first. Desktop runtime is post-1.0.
3. **One process per gateway.** No microservices, no clustering before 1.0.
4. **Two-language rule for plugins.** Drivers are Rust; components are TS; scripts are Python. Don't add a fourth.
5. **Project artifacts are JSON files in a directory.** No proprietary blob format. Git-friendly.
6. **Wiki is updated when behavior is learned, not when a PR ships.** The wiki is for synthesized knowledge — see [`wiki/AGENTS.md`](../wiki/AGENTS.md).

---

## How phases compose

Each phase **builds on** the previous one without invalidating it. Phase 0's simulated provider continues to be useful for testing through 1.0 (driver-less CI). Phase 1's `driver-rockwell` is the canonical reference implementation that all future drivers (Phase 4+) are measured against. Phase 2's component schema is the contract that Phase 4's plugin SDK formalizes.

We do **not** front-load architecture for hypothetical future needs. If a Phase 5 capability requires reshaping a Phase 1 boundary, we reshape it then, not now.
