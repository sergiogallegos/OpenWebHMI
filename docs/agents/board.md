# Agent Task Board

> Snapshot of every cross-agent task. Update the row whenever a task's status changes. Authoring rules: see [`README.md`](README.md).

## Delivery and review queue

Updated 2026-12-28 codex [GPT-6] after checking all task briefs against the board. Results below come from bench reports and task logs. [Task files](tasks/) track formal review separately.

**159 briefs** · 57 merged · 16 submitted · 49 in progress · 36 open · 1 rejected (AP). The open count includes superseded BB.

**[Engineering priorities](../roadmap.md#engineering-priorities)** · Start with [editable files and CLI checks](../engineering.md). Use Designer for browser verification and existing forms. The latest Codex scope notes clarify older Designer briefs. Deferral changes priority only.

**Awaiting review** · Gateway and drivers (BI, BJ, BK, BO, BP) · planning and authoring (CM, DL, DW, EA) · toolchain and dependencies (DK, DU, EG, EH) · demos and graphics (EL, EU, EV).

| Priority | Work | Evidence and next action |
|---|---|---|
| P0 | Shared gateway · FB, FC, CF, FD, BF, BG, CR, EM, BT, BS, BU, BV, BR | [Approved capability review](../../output/OpenWebHMI_Capability_Review.md). FB passed Windows handoff, 300-path recovery, overflow and [shared Modbus scans](../gateway-drivers.md#verify-shared-modbus-reads) with one and ten readers. Intermediate updates can be skipped. FC verified [periodic expiry](../gateway-drivers.md#monitor-signal-freshness) and unchanged recovery over an open Modbus connection. Windows Chrome and process restart checks covered zero, silence, unchanged recovery and source loss. ADS timestamp and malformed payload checks used fixtures. Physical validation remains open. CF verified immediate clearing of normalized latches and duplicate acknowledgment handling. FD passed three consecutive [station simulator](../station-production.md) runs with restart, competing operators and two observers. Three Chrome runs verified both clears after pausing the Viewer during acknowledgment. A separate restore matched eight transitions and three occurrences. The earlier simulator clear timeouts did not recur and remain unexplained. Three Windows [shared gateway pilots](../machine-commands.md#shared-gateway-pilot) verified one write, three reconnecting Chrome profiles, both decisions and a single alarm occurrence through restart. BF and BG [live demotion](../machine-commands.md#change-an-operator-to-a-viewer) stopped a pending Start with zero Modbus writes in three Windows Chrome runs. A fresh Viewer session showed the same alarm with acknowledgment disabled. CR and EM passed three [Chrome races](../machine-commands.md) with two Operators and a Viewer. A [Modbus crash test](../machine-commands.md#gateway-interruption-during-dispatch) verified one applied write, no replay and matching Operator and Viewer reports of an unknown outcome. Twelve Rockwell repeats passed during concurrent testing. The earlier timeout remains unexplained. BT [Modbus reconnect tests](../gateway-drivers.md#raw-writes-across-reconnects) verified that fresh writes flow while offline writes stay discarded. BS verified [explicit script write targets](../gateway-drivers.md#python-write-targets) through a Windows Python worker. BU verified [connection lifecycle](../architecture.md#connection-lifecycle) with listener retries, full queues, idle peers and backup expiry. BV verified [persistent data paths](../deployment/gateway-data.md) across Windows restarts from different folders. BR verified [single-file saves](../architecture.md#single-file-saves) under contention and file locks on Windows. CR now [serializes Rockwell polls and commands](../machine-commands.md#rockwell-commands-during-polling) on one session. A held reply reproduced the collision and 15 Windows command reruns passed after the fix. Hardware timing and the separate message timeout need follow-up. |
| P0 | Source and CLI · DX, DY, DZ | The Windows CLI passed 47 tests. [Standalone checkout](../agent-projects.md#create-a-standalone-workspace), [saved merges](../agent-edits.md#merge-saved-revisions) and [CI review conditions](../requirements.md#review-reported-simulation-results) cover offline simulation projects. [Follow agent saves](../agent-projects.md#follow-agent-saves) retains the last valid simulation through invalid edits. [Connected Python drafts](../../apps/designer/README.md#resolve-python-source-conflicts) now compare against gateway source before autosave (CC, DZ). [Screen drafts](../../apps/designer/README.md#resolve-screen-edits) reject stale replacements and retain unfinished JSON across navigation. Windows automated checks covered reconnect and input races. [Authenticated local preview](../agent-projects.md#preview-a-workspace-in-designer) passed three Windows Chrome runs. [Screen text synchronization](../screen-revisions.md#pull-and-stage-from-the-cli) passed three Windows runs against a disposable gateway, including access denial, staging, administrator publication and rollback. [Interrupted submission recovery](../screen-revisions.md#recover-an-interrupted-submission) is read-only. Three Windows Chrome runs verified two Designer sessions through conflicts, disconnect and renewed sign-in. Local WSS tests covered trust and IP matching. Three [DraftAuthor pilots](../screen-revisions.md#give-an-agent-draft-access) on Windows kept the original Operator screen through CLI staging, verified administrator publication and rollback on reload and recorded zero simulator writes. Production routing and broader project editing remain open. See [parallel assignments](#parallel-engineering-assignments) and [backlog analysis](#backlog-analysis). |
| P0 | Rendered acceptance · DY, CD, EF | [Machine previews](../agent-projects.md#verify-the-rendered-machine) passed three Windows Chrome correction runs. The eight-page candidate produced 18 captures and all 13 dark assembly palettes passed device-label contrast checks. [Transfer station](../pump-station.md) passed Linux Chromium simulation and package rollback. [PressureBadge](../component-authoring.md) passed Windows Chrome checks with a packaged simulation in Designer and a live simulated tag in Runtime. General layouts, live draft reconciliation and full project publication remain open. |
| P0 | Operator demo · EL | [Station 01](../../examples/projects/cell1-station/README.md) adds the [Compact design system](../design/README.md) and a 67-signal EtherNet/IP kit in `cc98e2a`. The isolated CompactLogix bench confirmed all 67 signals across a client reconnect, mode changes, device commands and a single cycle with simulated equipment. Network outage testing below applies to the separate 59-signal kit. |
| P0 | Graphics and palettes · EU, EV | [Catalog](../graphics-catalog.md), 42 graphics including PressureBadge, 13 palettes and logo export. The interactive demo has 13 operator layouts. CD [keyboard controls and alarm selection](../widget-packs.md#keyboard-checks) passed Windows Chrome checks in both packs. Screen reader verification remains open. |
| P0 | Rockwell demo · DA, CR | **Demo acceptance complete** on [5069-L330ERM/A 37.11](../../examples/projects/cell1/README.md#physical-bench-results) with rust-ethernet-ip 1.2.1. Passed 59 tags, six commands, two fault scenarios and three Ethernet pulls. Allow about 10.5 s for loss detection in this setup. |
| P0 | OPC UA bench · BP | **Read-only demo passed** on the [same physical controller](../../examples/projects/cell1-opcua/README.md). All 53 signals were good over SignAndEncrypt. Both faults recovered automatically. Clock corrected and verified against laptop UTC. All 53 recovered automatically on three cable pulls. Loss detection took 24–30 s. Certificate replacement tested on simulator only. |
| Deferred | EtherNet/IP qualification · DA, CR | Controller power cycle, interrupted request recovery and the [24-hour continuous hardware run](../../VISION.md#v10-commitments--implementation-and-validation-required) remain pending by maintainer choice. Keep the release gate and distribution review open. |
| P0 | Modbus TCP · BO | **Read-only hardware validation complete.** [Loopback checks](../gateway-drivers.md#reproduce-modbus-tcp-recovery) passed hostname resolution, short responses and recovery after a silent socket. [Cell 1](../../examples/projects/cell1-modbus/README.md) passed 53 signals, word-order checks and three simulator recoveries. The private 5069-L330ERM/A project passed the same 53 read-only mappings and both word orders over TCP. After a listener failure the revised bench project recovered on three A1 cable pulls. |
| Deferred | Modbus qualification | Hardware writes, power cycle, 24-hour endurance and serial RTU remain untested. |
| P0 | MQTT · BL | [Cell 1](../../examples/projects/cell1-mqtt/README.md) recovered all 53 signals from Good through Bad to Good in three plaintext loopback broker swaps. The [retry checks](../gateway-drivers.md#mqtt-broker-recovery) now use virtual time. Three isolated Chrome runs matched all signals against independent snapshots before and after broker replacement. TLS, hardware and endurance remain unverified for this demo. |
| P0 | ADS · BM, BN | TwinCAT simulation passed [Cell 1](../../examples/projects/cell1-ads/README.md) monitoring (53 tags) and Stop, Start and Reset alarm. [PackML](../../examples/projects/packml-ads/README.md) showed 21 good signals and four accepted cartons in five cycles. [TCP notification routing and checked integer conversions](../gateway-drivers.md#ads-notifications-and-integer-limits) passed 28 tests three times. Three Windows [PackML recovery checks](../gateway-drivers.md#packml-recovery-on-loopback) exercised two interruptions each, a stalled heartbeat, counts updated during loss and a restart at zero. The ADS/TCP fixture recorded zero writes. Router recovery remains unverified. Physical validation remains open. |
| P0 | Gateway hardening · BC–BH | Local Windows acceptance passed after the JWT startup fix in `6410770`. Three runs each covered HTTPS restore, Operator readback on a simulator and packaged Chrome recovery. [Audit checkpoints](../deployment/gateway-data.md#verify-audit-history) identified an older snapshot. Native Linux migration and independent review remain open. BD retains historical text matches. |
| P1 | OPC UA kits · BP | [North Loop](../../examples/projects/cooling-plant/README.md) recorded 13 read-only measurements and a temperature excursion and recovery on CompactLogix with simulated equipment. [Orbit CNC](../../examples/projects/cnc-opcua/README.md) verified seven nodes and authenticated encrypted reads on CODESYS Control Win. Three Windows [cooling interruption checks](../../examples/projects/cooling-plant/README.md#verify-source-loss-and-recovery) matched 13 lost and restored measurements to the Viewer, a gap in the supply trend and raw history for supply and standby pump speed. The interruption used a loopback simulator. |
| P1 | [Gateway integration](../planning/first-run-and-drivers.md) · BJ, BI, BP | Local certificate trust and restart tests passed. Verify external identities across targets, physical OPC UA certificate renewal and sustained recovery. |
| P1 | Python on Linux · CL, EC, EB | [CPython workers](../../crates/scripting/README.md) support tag-change handlers, reads, writes, logging and time. [Managed releases](../python-environments.md) passed offline preparation, worker upgrade and rollback on Linux with a local wheel. [Bounded reports](../python-reports.md) passed Linux CLI, Runtime and browser Designer downloads. [Live activation](../python-environments.md#publish-and-roll-back-live-on-linux) passed handler, dependency and report rollback on Linux. Experimental [SQLite batch records](../python-databases.md) (EE, Phase 5) survived live rollback and appeared in both report formats. [Offline backup, pruning and restore](../python-databases.md#offline-backup) passed a Linux gateway restart. [Scheduled jobs](../python-jobs.md) passed simulated tag reads, SQLite inserts, cancellation and timeout recovery. [On-demand jobs](../python-on-demand.md) returned matching private results in Runtime, Designer and the CLI. [Private job history](../python-on-demand.md#search-private-job-history) survived deployment and restart. Both browser clients refreshed active runs automatically and supported [role-filtered job catalogs](../python-on-demand.md#configure-a-job-catalog) with separate queues. [Typed inputs](../python-on-demand.md#declare-typed-job-parameters) passed offline, CLI and browser batch calculations. [Six capacity trials](../python-capacity.md) kept a 50 ms Modbus handler active alongside eight jobs and one report. Two logical CPUs had little spare capacity. [Project calculation limits](../python-capacity.md#configure-calculation-limits) now support shared slots, per-worker budgets and administrator diagnostics. [Scheduled history](../python-jobs.md#inspect-schedule-history) records attempts across restarts with optional retries, missed-period policies and shared calculation budgets. Additional targets and native packages remain open. |
| P1 | Python on Windows · EB, EC, EE | [Pinned handlers](../python-environments.md#reproduce-the-windows-test) passed offline installation and restart-based upgrade and rollback with a local wheel and simulated Modbus (2468 → 2469 → 2468). Rust tests cover SQLite maintenance locks, history, retries and queued cancellation across restart. The formatter test checks 24 PDF rows and CSV quoting. Windows worker budgets, live publication, database maintenance CLI and browser job execution remain open. |
| P1 | Portable setup and browser inspection · EY, DQ, CN, EZ | [Windows kit](../deployment/portable-windows.md) from `39129ba` passed Chrome sign-in, live signals, browser simulation and recovery on a developer PC. [Checksum and limits](tasks/CODEX-EY-portable-first-run.md#codex-log). Clean offline hosts and container verification remain open. EZ [read-only inspection](../agent-projects.md#inspect-live-bindings) passed paired Chrome checks on Windows with a simulated Rockwell tag and independent operator and draft sessions. Hardware and other platforms remain unverified. |
| P1 | Maintenance · CJ, FA | CJ [gateway probes and JSON logs](../architecture.md#gateway-observability) and FA [authenticated reports, offline tag impact and stale binding recovery](../diagnostic-replay.md) passed Windows loopback and fixture checks. Missing-tag reports retain the source revision and unresolved locations. Python references require manual review. Linux live release switching is excluded from diagnostic collection. |
| Deferred | Desktop and editor expansion · DV | Retain existing forms and compatibility. Standalone IDE, canvas and desktop packaging work remain deferred. |
| P1 | Logix inventory · EW | [Offline comparison](../logix-inventory.md) tested with synthetic L5X and both feedback contracts. Native ACD verification awaits a qualified Windows host. |
| P1 | Deployment · DR, ED | [Deployment CLI](../application-deployment.md) passed authenticated preflight, staging, publication and rollback on a running [Linux transfer station](../pump-station.md#verify-a-selection-on-a-local-gateway). A [read-only Modbus monitor](../application-deployment.md#deploy-read-only-modbus-mappings) can also swap compatible input mappings and change polling. Python-only publication uses a local owner-only CLI. Other drivers, endpoint changes and full project replacement remain open. |
| P1 | Reusable machines · EM–EQ | Initial runtime, profiles and wizard shipped in 3136cbc. Full template parity, command coverage, component packaging and managed rollout remain open. |
| Post-v1 | Native Siemens S7 · EX | After the five v1 targets, qualify direct S7 against a documented CPU and firmware matrix. |
| P2 | Production · ER–ET | [Station 01](../station-production.md) records observed parts in SQLite, exports CSV and PDF and displays gateway alarm history. Gaps in observations can leave serial history incomplete. Production acceptance, physical imaging and maintenance workflows remain open. |

[Deployment guides](https://openwebhmi.com/demo/) and the [product overview](../../output/pdf/OpenWebHMI-Product-Overview.pdf) summarize the demos. Use the linked project reports for test conditions and limits.

**Historical toolchain tasks.** BB is superseded. The repository pins Rust 1.100.0 in 34b8cb9. Earlier upgrade briefs are historical review items. Do not downgrade.

## Backlog analysis

The 2026-12-27 audit found 85 briefs open or in progress. BB is superseded, leaving 84 for planning before deferrals. The 16 submitted briefs are a separate review queue. A completed demo or passing fixture does not close a release gate.

| Scope | Open | In progress | Submitted | Merged | Rejected |
|---|---:|---:|---:|---:|---:|
| Phases 0–3 | 0 | 0 | 0 | 22 | 0 |
| Phase 4 | 21 | 34 | 12 | 35 | 1 |
| Phase 5 | 14 | 16 | 4 | 0 | 0 |

**Retained recommendations.** Use EY, BV, BE and ED for clean installation, service restart and full-host recovery. EP verified [two generated drives](../agent-projects.md#simulate-two-variable-frequency-drives) in three Windows Chrome runs at two panel sizes. Use the cooling loop for quality gaps and machine examples for operating behavior. Keep retention under DS, queries under CG and capacity trials under DT. CD covers accessible controls and touch. Retain ES/EN localization for post-v1 alongside recipes and MES. Clustering, federation, standby, ERP and sector certification stay outside the v1 release. See the [approved sequence](../../output/OpenWebHMI_Capability_Review.md).

### Parallel engineering assignments

Use these roles when planning parallel milestones. The senior architect is the
single point of contact for the maintainer. Formal brief ownership and independent
review remain in the task rows below.

| Role | Ongoing responsibilities | Next assignment |
|---|---|---|
| Senior architect and engineering manager | Architecture, priorities, task assignments, integration review, board updates and communication with the maintainer | Compare bounded SQL downsampling against the CG and DT baseline |
| Backend and core engineer | Rust core, reusable libraries, CLI, gateway, drivers, storage, protocols and performance | Bound historian rows returned to Rust and preserve the existing aggregation contract |
| Frontend and UX engineer | TypeScript, React, Designer, Runtime, shared components, visual design, accessibility and interaction behavior | Replay the SQL results through Trend and check the same timestamps and gaps |
| System QA engineer | Independent testing across CLI, gateway, drivers, browser and runtime, including regression, integration, performance and end-to-end checks | Verify materialized row counts, parity for every mode and the month benchmark before and after |

**Milestone handoff.** The architect assigns distinct files and identifies shared
contracts before parallel work begins. Backend and frontend engineers pair Rust
and TypeScript protocol changes and test their own changes. QA independently
reproduces failures and verifies the combined workflow. Each engineer reports
changes, checks run, unresolved risks and decisions needed. The architect reviews
the integrated result, updates the board and brings decisions to the maintainer.
Record simulator, browser and hardware evidence separately.

**Kit integration · 2026-12-29** — The four roles reviewed [Kits 05–08 and Orbit 03](../training-kits.md). Backend verified four read-only simulator paths. Frontend refreshed the CNC console and checked Designer edits. QA verified offline exercises and Viewer recovery. Integration covers the Runtime, shared station panels, offline packaging and the eight-kit website. Mesa and Arroyo passed isolated CompactLogix S01 replays. Rio and Luma hardware checks remain open. This work does not change formal brief counts or the historian queue.

**Recommended sequence for authoring**

1. **Finish DY with DQ and DZ.** The offline CLI can plan, generate, validate, inspect, compare, merge, export and check observations. Read-only file following passed same-tab recovery in Windows Chrome with an automated picker. The local CLI service passed host, origin, session, project boundary and same-tab recovery checks. Screen text now supports concurrent review and authenticated staging. Test revision-aware undo, native file selection and broader project synchronization.
2. **Prove source fidelity with DX, CC and EF.** Round-trip a project through files and existing Designer forms. Preserve Python source, IDs and unrelated settings. Run the binding and clipping scenarios against the resulting revision. Current migration covers generated machine and pump layouts only.
3. **Prove submission with DR and ED.** Use the existing authenticated revision protocol. Reject stale or denied drafts, verify the active revision and rehearse rollback. A local simulation package or successful review grants no publication authority.

Keep the separate P0 gateway and driver checks visible. BC–BH have local acceptance evidence and still need independent review. BL, BM and BN have local regression evidence. The [nine-station baseline](../planning/nine-station-capacity.md) measured complete delivery for one, five and twenty subscribers on Windows. Startup queue pressure and clock limitations are recorded. The [month baseline](../planning/month-trend.md) verifies 500 averages from 2,592,000 samples. CG reduced the single-tag debug median to 3.20 seconds and peak working set to 9.16 MiB. Eight pens returned 16,000 verified points in 2.51 seconds at the median during writes in an optimized build. DS recovered all 450,000 acknowledged samples in the [batched trial](../planning/month-trend.md#batched-ingestion). A burst query missed five seconds. DS verified [opt-in age and row retention](../historian.md#retention) and the disk reserve on a Windows fixture. The [combined recorder trial](../planning/month-trend.md#live-recording-during-maintenance) measured eight trends during live recording, backup and pruning. The [five-minute trial](../planning/month-trend.md#burst-recovery-under-continued-recording) recovered 900,000 publications after reopening and cleared the backlog in 8.76 seconds. Physical disk pressure, the 72-hour soak and the full reference dataset remain open. Track the existing briefs before opening another milestone for these tasks.

## Phase 4 — 1.0 release (in progress)

The dated planning notes below describe scope at the time of each decision. See the [delivery queue](#delivery-and-review-queue) for current evidence and the task tables for review status.

**Team application repositories and external agents (2026-10-24):** the
[team workflow](../planning/project-engineering.md#team-repositories-and-agent-friendly-collaboration)
clarifies standalone local HMI project repositories, optional GitHub branches and
pull-request review, shared visual/agent source, offline CI and two-developer
conflict/clean-checkout proof under DX/DY/DZ. ED/DR preserve candidate identity and
explicit authorized deployment; Git push/merge never publishes implicitly.
DX and DY support standalone simulation workspaces and saved revision merges. Live team editing and full project publication remain pending.

**Beta horizon and future edge + cloud direction (2026-10-24):** the
[roadmap](../roadmap.md#beta-planning-horizon--updated-2026-10-24) records at least
another year before public beta (October 2027 or later), subject to scope and
validation, with no announced date. The
[post-1.0 direction](../roadmap.md#edge--cloud-direction--accepted-2026-10-24)
preserves independent local gateways and optional self-hosted/managed central
dashboards, selected history, analytics, business logic and fleet management across
sites. Preparation retains existing boundaries; cloud implementation is deferred
and does not expand v1.0 or the initial beta. Existing task statuses are unchanged.

**Toolchains and engineering handbook (2026-10-21):** EG/EH/DU submit the verified stable upgrade: Rust/Cargo 1.99.1, product TypeScript 7.0.2, website TypeScript 6.0.2 (latest Astro-check-supported compiler), Node 24.22.1 LTS and pnpm 12.14.0. Full Rust/frontend validation and macOS unsigned debug bundling passed; upstream-bound dependency/advisory limits and unperformed hardware/cross-platform checks are recorded in the [upgrade evidence](notes/2026-10-dependency-upgrade.md). The maintainer approved committing and pushing this implementation to main; independent review and task verdicts remain pending. DO retains feature/profile extraction ownership; EI guidance, EJ local handbook and EK Bun trials remain open. pnpm remains authoritative.

**Restart baseline (2026-09-27):** CODEX-DK adopts Rust 1.98.1 and supersedes CODEX-BB’s old 1.96 version direction. Do not downgrade to execute BB; its historical brief awaits disposition. DL records the accepted [engine and capacity plan](../planning/engine-and-capacity.md): 50K-tag Medium target, 30-day selected history, low-resource Edge and reusable engine. DM–DU implement the foundation; DV is optional desktop work. DT baselining starts before optimization; security fixes do not wait for extraction. All capacity budgets are unproven.

**Open authoring (2026-09-27):** [DW–DZ](../planning/agent-authoring.md) add portable project source, offline schemas/CLI and conflict-aware external-agent editing. DR remains the shared publish authority; no source edit implicitly changes production. The delivery queue tracks implementation.

**Agent-assisted HMI/SCADA engineering (2026-10-18):** DY/DZ prove the
[pump-screen workflow](../planning/agent-authoring.md#pump-screen-acceptance-scenario):
create status/controls, bindings, alarm and trend; correct validation and rendered
layout findings; preserve concurrent edits; present revision-specific preview evidence
for engineer review before authorized publication under DR. Optional MCP integration
remains deferred. The end-to-end acceptance scenario remains open.

**Project engineering (2026-09-29):** [EA plan](../planning/project-engineering.md)
clarifies internal engine modularity with AGPL-compliant reuse, Git-ready external
agent/Designer editing and measured Tauri hosts. EB adds bounded application jobs
and PDF/CSV artifacts; EC manages optional Python environments; ED adds target-aware
publish/offline transfer around DR. CL/CI retain existing API/docs ownership;
DX/DY/DZ and EF integrate source/SDK contracts. EE local database scripting is
Phase 5; ML, native UI rewrites and remote OS provisioning remain deferred.
See ED and DR for deployment progress.

**Driver scope expansion (2026-04-30).** Phase 4 now ships **four new drivers** (in addition to Rockwell from Phase 1): OPC UA, Modbus TCP/RTU, MQTT (incl. Sparkplug B), and Beckhoff ADS. Each lands as a real driver crate + simulator harness + simulator-driven CI integration tests + wiki entry + designer manual smoke step. Real-hardware validation remains the pre-1.0 gate. Driver work can proceed independently. Follow the [gateway integration sequence](../planning/first-run-and-drivers.md) for commissioning.

| Id | Title | Owner | Status | Last update | File |
|---|---|---|---|---|---|
| CODEX-EG | Upgrade Rust and Cargo to verified stable 1.99 | codex | submitted | 2026-10-21 codex [GPT-6] | [`CODEX-EG-rust-stable-toolchain.md`](tasks/CODEX-EG-rust-stable-toolchain.md) |
| CODEX-EH | Audit and upgrade Rust dependencies with measured feature budgets | codex | submitted | 2026-10-21 codex [GPT-6] | [`CODEX-EH-cargo-dependency-audit.md`](tasks/CODEX-EH-cargo-dependency-audit.md) |
| CODEX-EI | Adopt Google TypeScript guidance and staged conformance checks | codex | open | 2026-10-11 codex [GPT-6] | [`CODEX-EI-google-typescript-guidelines.md`](tasks/CODEX-EI-google-typescript-guidelines.md) |
| CODEX-EJ | Build local architecture HTML handbook excluded from website publishing | codex | open | 2026-10-11 codex [GPT-6] | [`CODEX-EJ-local-architecture-html.md`](tasks/CODEX-EJ-local-architecture-html.md) |
| CODEX-EK | Evaluate and standardize compatible frontend tooling on Bun | codex | open | 2026-10-11 codex [GPT-6] | [`CODEX-EK-bun-tooling-compatibility.md`](tasks/CODEX-EK-bun-tooling-compatibility.md) |
| CODEX-EA | Reconcile project engineering scripting and deployment direction | codex | submitted | 2026-09-29 codex [GPT-6] | [`CODEX-EA-project-engineering-direction.md`](tasks/CODEX-EA-project-engineering-direction.md) |
| CODEX-FA | Reproduce gateway faults from read-only diagnostic reports | codex | in-progress | 2026-12-29 codex [GPT-6] | [`CODEX-FA-maintenance-diagnostics.md`](tasks/CODEX-FA-maintenance-diagnostics.md) |
| CODEX-FB | Keep live tag snapshots and updates consistent across reconnects | codex | in-progress | 2026-12-28 codex [GPT-6] | [`CODEX-FB-live-tag-resynchronization.md`](tasks/CODEX-FB-live-tag-resynchronization.md) |
| CODEX-FC | Propagate signal age and quality across acquisition and consumers | codex | in-progress | 2026-12-28 codex [GPT-6] | [`CODEX-FC-signal-freshness.md`](tasks/CODEX-FC-signal-freshness.md) |
| CODEX-FD | Persist alarm occurrence identity and coordinate acknowledgments | codex | in-progress | 2026-12-28 codex [GPT-6] | [`CODEX-FD-alarm-occurrences.md`](tasks/CODEX-FD-alarm-occurrences.md) |
| CODEX-EB | Implement bounded Python jobs and PDF CSV report artifacts | codex | in-progress | 2026-12-27 codex [GPT-6] | [`CODEX-EB-script-jobs-report-artifacts.md`](tasks/CODEX-EB-script-jobs-report-artifacts.md) |
| CODEX-EC | Prepare reproducible optional Python project environments | codex | in-progress | 2026-12-27 codex [GPT-6] | [`CODEX-EC-python-environment-preparation.md`](tasks/CODEX-EC-python-environment-preparation.md) |
| CODEX-ED | Add target-aware project publishing and offline deployment | codex | in-progress | 2026-12-26 codex [GPT-6] | [`CODEX-ED-project-target-deployment.md`](tasks/CODEX-ED-project-target-deployment.md) |
| CODEX-EF | Prove paired custom component authoring and packaging | codex | in-progress | 2026-12-28 codex [GPT-6] | [`CODEX-EF-component-authoring-contract.md`](tasks/CODEX-EF-component-authoring-contract.md) |
| CODEX-DW | Record open project and agent-assisted Designer architecture | codex | submitted | 2026-09-27 codex [GPT-6] | [`CODEX-DW-agent-authoring-direction.md`](tasks/CODEX-DW-agent-authoring-direction.md) |
| CODEX-DX | Define portable project source and offline schema contract | codex | in-progress | 2026-12-27 codex [GPT-6] | [`CODEX-DX-portable-project-contract.md`](tasks/CODEX-DX-portable-project-contract.md) |
| CODEX-DY | Add headless project CLI and local browser preview service | codex | in-progress | 2026-12-27 codex [GPT-6] | [`CODEX-DY-project-cli-authoring.md`](tasks/CODEX-DY-project-cli-authoring.md) |
| CODEX-DZ | Synchronize Designer drafts with external project edits | codex | in-progress | 2026-12-27 codex [GPT-6] | [`CODEX-DZ-designer-external-edits.md`](tasks/CODEX-DZ-designer-external-edits.md) |
| CODEX-DL | Accepted engine foundation, capacity research and restart program | codex | submitted | 2026-09-27 codex [GPT-6] | [`CODEX-DL-accepted-engine-capacity-plan.md`](tasks/CODEX-DL-accepted-engine-capacity-plan.md) |
| CODEX-DM | Extract pure domain and storage-independent wire schema | codex | open | 2026-09-29 codex [GPT-6] | [`CODEX-DM-domain-schema-boundaries.md`](tasks/CODEX-DM-domain-schema-boundaries.md) |
| CODEX-DN | Expose embeddable engine and prove independent public-API consumer | codex | open | 2026-09-29 codex [GPT-6] | [`CODEX-DN-embeddable-engine-api.md`](tasks/CODEX-DN-embeddable-engine-api.md) |
| CODEX-DO | Implement minimal engine and Edge Standard Medium feature profiles | codex | open | 2026-10-11 codex [GPT-6] | [`CODEX-DO-minimal-runtime-profiles.md`](tasks/CODEX-DO-minimal-runtime-profiles.md) |
| CODEX-DP | Replace custom HTTP transport with Axum Hyper adapters | codex | open | 2026-09-27 codex [GPT-6] | [`CODEX-DP-axum-transport.md`](tasks/CODEX-DP-axum-transport.md) |
| CODEX-DQ | Deliver offline browser designer and configured gateway routing | codex | in-progress | 2026-12-27 codex [GPT-6] | [`CODEX-DQ-browser-designer-delivery.md`](tasks/CODEX-DQ-browser-designer-delivery.md) |
| CODEX-DR | Add revision-checked drafts and atomic project publishing | codex | in-progress | 2026-12-27 codex [GPT-6] | [`CODEX-DR-draft-publish-integrity.md`](tasks/CODEX-DR-draft-publish-integrity.md) |
| CODEX-DS | Implement bounded durable historian ingestion and thirty-day retention | codex | in-progress | 2026-12-29 codex [GPT-6] | [`CODEX-DS-historian-ingest-retention.md`](tasks/CODEX-DS-historian-ingest-retention.md) |
| CODEX-DT | Establish Edge Standard Medium capacity and resource evidence | codex | in-progress | 2026-12-29 codex [GPT-6] | [`CODEX-DT-capacity-resource-harness.md`](tasks/CODEX-DT-capacity-resource-harness.md) |
| CODEX-DU | Upgrade frontend tool families with compatibility and footprint checks | codex | submitted | 2026-10-21 codex [GPT-6] | [`CODEX-DU-frontend-toolchain-modernization.md`](tasks/CODEX-DU-frontend-toolchain-modernization.md) |
| CODEX-DK | Rust 1.98.1 / TypeScript baseline and web-first architecture restart review | codex | submitted | 2026-10-11 codex [GPT-6] | [`CODEX-DK-modernization-baseline.md`](tasks/CODEX-DK-modernization-baseline.md) |
| CODEX-BB | Rust 1.96 toolchain bump — 1.95.0 → 1.96.0 + one assert_matches! example conversion | codex | open | 2026-10-11 codex [GPT-6] | [`CODEX-BB-rust-1.96-toolchain-bump.md`](tasks/CODEX-BB-rust-1.96-toolchain-bump.md) |
| CODEX-BC | Identifier sanitization at the ProjectStore boundary — close path-traversal / arbitrary file R/W | codex | in-progress | 2026-12-28 codex [GPT-6] | [`CODEX-BC-identifier-sanitization.md`](tasks/CODEX-BC-identifier-sanitization.md) |
| CODEX-BD | Refuse to boot without an explicit JWT signing secret — remove the hardcoded fallback | codex | in-progress | 2026-12-28 codex [GPT-6] | [`CODEX-BD-jwt-secret-boot-refusal.md`](tasks/CODEX-BD-jwt-secret-boot-refusal.md) |
| CODEX-BE | Backup HTTP side-channel hardening — pre-auth body cap, header-first auth, TLS parity | codex | in-progress | 2026-12-28 codex [GPT-6] | [`CODEX-BE-backup-http-hardening.md`](tasks/CODEX-BE-backup-http-hardening.md) |
| CODEX-BF | Server-authoritative tag-write authorization — replace client-steerable view ACL | codex | in-progress | 2026-12-28 codex [GPT-6] | [`CODEX-BF-server-authoritative-write-acl.md`](tasks/CODEX-BF-server-authoritative-write-acl.md) |
| CODEX-BG | Auth + connection hardening — login rate-limit/lockout, connection caps, message/subscription limits | codex | in-progress | 2026-12-28 codex [GPT-6] | [`CODEX-BG-auth-rate-limit-conn-caps.md`](tasks/CODEX-BG-auth-rate-limit-conn-caps.md) |
| CODEX-BH | Audit hash-chain tamper-evidence — HMAC keyed digest + external anchor option | codex | in-progress | 2026-12-28 codex [GPT-6] | [`CODEX-BH-audit-hmac-hash-chain.md`](tasks/CODEX-BH-audit-hmac-hash-chain.md) |
| CODEX-BI | Gateway driver dispatch — route driver_type to the correct driver and adopt DriverSupervisor | codex | submitted | 2026-12-20 codex [GPT-6] | [`CODEX-BI-gateway-driver-dispatch.md`](tasks/CODEX-BI-gateway-driver-dispatch.md) |
| CODEX-BJ | DriverUpdate connection-state signal — distinguish one bad tag from a lost connection | codex | submitted | 2026-12-20 codex [GPT-6] | [`CODEX-BJ-driverupdate-connection-state.md`](tasks/CODEX-BJ-driverupdate-connection-state.md) |
| CODEX-BK | Rockwell rust-ethernet-ip 0.7 → 1.2 upgrade + target-type-aware writes | codex | submitted | 2026-08-25 codex [gpt-5] | [`CODEX-BK-rockwell-ethernet-ip-1.2-typed-writes.md`](tasks/CODEX-BK-rockwell-ethernet-ip-1.2-typed-writes.md) |
| CODEX-BL | MQTT driver event-loop resilience — survive broker hiccups, propagate Bad on loss | codex | in-progress | 2026-12-28 codex [GPT-6] | [`CODEX-BL-mqtt-eventloop-resilience.md`](tasks/CODEX-BL-mqtt-eventloop-resilience.md) |
| CODEX-BM | ADS notification fan-out fix — stop MPMC sample theft across subscriptions | codex | in-progress | 2026-12-28 codex [GPT-6] | [`CODEX-BM-ads-notification-fanout.md`](tasks/CODEX-BM-ads-notification-fanout.md) |
| CODEX-BN | ADS write range-checking — reject out-of-range integers instead of silent truncation | codex | in-progress | 2026-12-28 codex [GPT-6] | [`CODEX-BN-ads-write-range-checking.md`](tasks/CODEX-BN-ads-write-range-checking.md) |
| CODEX-BO | Modbus robustness — hostname/DNS, per-request timeouts, bounds-checked decode | codex | submitted | 2026-12-21 codex [GPT-6] | [`CODEX-BO-modbus-hostname-timeout-bounds.md`](tasks/CODEX-BO-modbus-hostname-timeout-bounds.md) |
| CODEX-BP | OPC UA driver correctness + security — dead-session detect, subscription cleanup, security config, addressing | codex | submitted | 2026-12-28 codex [GPT-6] | [`CODEX-BP-opcua-correctness-security.md`](tasks/CODEX-BP-opcua-correctness-security.md) |
| CODEX-BQ | Sparkplug B conformance — signed-int datatype decode, DEATH stale-marking, command writes | codex | open | 2026-07-12 claude [Fable 5] | [`CODEX-BQ-sparkplug-conformance.md`](tasks/CODEX-BQ-sparkplug-conformance.md) |
| CODEX-BR | Atomic artifact writes — real rename atomicity, fsync, non-colliding temp files | codex | in-progress | 2026-12-28 codex [GPT-6] | [`CODEX-BR-atomic-artifact-writes.md`](tasks/CODEX-BR-atomic-artifact-writes.md) |
| CODEX-BS | Explicit memory-tag namespace + honest write results for unknown drivers | codex | in-progress | 2026-12-28 codex [GPT-6] | [`CODEX-BS-memory-tag-namespace-write-honesty.md`](tasks/CODEX-BS-memory-tag-namespace-write-honesty.md) |
| CODEX-BT | Reconnect write-queue safety — don't replay stale operator setpoints after reconnect | codex | in-progress | 2026-12-28 codex [GPT-6] | [`CODEX-BT-reconnect-write-queue-safety.md`](tasks/CODEX-BT-reconnect-write-queue-safety.md) |
| CODEX-BU | Gateway lifecycle hardening — non-fatal accept, reliable RPC replies, WS keepalive, backup-download TTL sweep | codex | in-progress | 2026-12-28 codex [GPT-6] | [`CODEX-BU-gateway-lifecycle-hardening.md`](tasks/CODEX-BU-gateway-lifecycle-hardening.md) |
| CODEX-BV | Config-driven data paths — stop hardcoding sqlite files into the working directory | codex | in-progress | 2026-12-28 codex [GPT-6] | [`CODEX-BV-config-driven-data-paths.md`](tasks/CODEX-BV-config-driven-data-paths.md) |
| CODEX-BW | Tag-engine scaling — sharded locking, slot GC, update coalescing for thousands of sub-second tags | codex | open | 2026-07-12 claude [Fable 5] | [`CODEX-BW-tag-engine-scaling.md`](tasks/CODEX-BW-tag-engine-scaling.md) |
| CODEX-BX | Gateway service-context refactor — replace process-global OnceLock singletons, split handle_connection | codex | open | 2026-07-12 claude [Fable 5] | [`CODEX-BX-gateway-service-context-refactor.md`](tasks/CODEX-BX-gateway-service-context-refactor.md) |
| CODEX-BY | Runtime error boundaries — one throwing widget must not blank the operator HMI | codex | open | 2026-07-12 claude [Fable 5] | [`CODEX-BY-runtime-error-boundaries.md`](tasks/CODEX-BY-runtime-error-boundaries.md) |
| CODEX-BZ | Gateway client robustness — socket teardown, write/ack feedback, request timeouts, error correlation | codex | open | 2026-07-12 claude [Fable 5] | [`CODEX-BZ-gateway-client-robustness.md`](tasks/CODEX-BZ-gateway-client-robustness.md) |
| CODEX-CA | Alarm subscription lifecycle — add alarm.unsubscribe, stop re-subscribe churn | codex | open | 2026-07-12 claude [Fable 5] | [`CODEX-CA-alarm-subscription-lifecycle.md`](tasks/CODEX-CA-alarm-subscription-lifecycle.md) |
| CODEX-CB | Runtime subscription + render architecture — scale to hundreds of sub-second tags | codex | open | 2026-07-12 claude [Fable 5] | [`CODEX-CB-runtime-subscription-render-scaling.md`](tasks/CODEX-CB-runtime-subscription-render-scaling.md) |
| CODEX-CC | Designer editing integrity — script-source cross-contamination, uneditable JSON props, input races, reconnect | codex | in-progress | 2026-12-27 codex [GPT-6] | [`CODEX-CC-designer-editing-integrity.md`](tasks/CODEX-CC-designer-editing-integrity.md) |
| CODEX-CD | Component theming + accessibility — CSS-variable adoption, configurable labels, keyboard/switch semantics | codex | in-progress | 2026-12-28 codex [GPT-6] | [`CODEX-CD-component-theming-accessibility.md`](tasks/CODEX-CD-component-theming-accessibility.md) |
| CODEX-CE | Alarm deadband/hysteresis + on/off delay — stop analog-alarm chattering | codex | open | 2026-07-12 claude [Fable 5] | [`CODEX-CE-alarm-deadband-delay.md`](tasks/CODEX-CE-alarm-deadband-delay.md) |
| CODEX-CF | Alarm ack state-machine fix — ack re-evaluates, no stuck-active on a stalled tag, no spurious transitions | codex | in-progress | 2026-12-28 codex [GPT-6] | [`CODEX-CF-alarm-ack-state-machine.md`](tasks/CODEX-CF-alarm-ack-state-machine.md) |
| CODEX-CG | Historian read-path SQL downsampling — bucket server-side instead of loading all raw rows | codex | in-progress | 2026-12-29 codex [GPT-6] | [`CODEX-CG-historian-sql-downsampling.md`](tasks/CODEX-CG-historian-sql-downsampling.md) |
| CODEX-CH | Audit query SQL pushdown — filter/paginate in SQL using the existing indexes | codex | open | 2026-07-12 claude [Fable 5] | [`CODEX-CH-audit-query-sql-pushdown.md`](tasks/CODEX-CH-audit-query-sql-pushdown.md) |
| CODEX-CI | Docs-vs-code reconciliation — make architecture.md / README / feature-matrix match the shipped surface | codex | open | 2026-10-11 codex [GPT-6] | [`CODEX-CI-docs-code-reconciliation.md`](tasks/CODEX-CI-docs-code-reconciliation.md) |
| CODEX-CJ | Gateway observability — /health + /metrics endpoints and optional structured logging | codex | in-progress | 2026-12-28 codex [GPT-6] | [`CODEX-CJ-gateway-observability.md`](tasks/CODEX-CJ-gateway-observability.md) |
| CODEX-CK | CI hardening — multi-platform matrix, --all-features alignment, supply-chain gate, release workflow | codex | open | 2026-07-12 claude [Fable 5] | [`CODEX-CK-ci-hardening.md`](tasks/CODEX-CK-ci-hardening.md) |
| CODEX-CL | Scripting system.* library gap — implement or formally defer the documented RPC surface + triggers | codex | in-progress | 2026-12-26 codex [GPT-6] | [`CODEX-CL-scripting-system-library-gap.md`](tasks/CODEX-CL-scripting-system-library-gap.md) |

### Phase 4 dependency graph

```
(v1.0 feature ladder complete — AE/AF/AI/AG/AD/AH/AC merged)
        │
        ├── quality follow-ups (review pass 2 — Rust 1.95 idioms vs tokio/axum/ripgrep)
        │       ├── CODEX-AJ  async hygiene                      ← merged 8022426
        │       ├── CODEX-AK  tokio handle ergonomics            ← merged 3bde658
        │       ├── CODEX-AL  API polish                         ← merged 79ee864
        │       └── CODEX-AM  stdlib + deps modernization        ← merged 823d7a1
        │
        ├── v1.x improvements (competitor feature-parity sweep — opened 2026-05-25)
        │       ├── CODEX-AN  audit-log CFR21 framing + hash chain         ← merged 66d9e76 (top priority — pharma/medical procurement gate)
        │       ├── CODEX-AO  Theme Editor UI (v0.2 Stretch pulled forward) ← merged 428a9cf
        │       ├── CODEX-AP  Recipes (process-control management)          ← REJECTED 2026-05-25 (Claude brief error vs VISION.md L37; planning notes already at roadmap.md L146)
        │       ├── CODEX-AQ  Historian capacity + retention callout        ← merged 411f449
        │       ├── CODEX-AR  Raspberry Pi deployment guide                 ← merged 411f449
        │       ├── CODEX-AS  Widget export/import between projects         ← merged a225aa7
        │       └── CODEX-AT  Material Design widget pack (demo subset)     ← merged 428a9cf (Option C / hand-rolled per Codex log; depends on AO for shared CSS-variable contract)
        │
        ├── CI hygiene (unblock main CI — opened 2026-05-25)
        │       ├── CODEX-AU  ci: install Tauri Linux build deps             ← merged 4e9bc9b
        │       └── CODEX-AV  ci: resolve pnpm version conflict              ← merged 4e9bc9b
        │
        └── CI hygiene follow-ups (downstream failures exposed as earlier blockers cleared)
                ├── CODEX-AW  gateway WS script-event integration test timeout  ← merged cc2e1f7
                ├── CODEX-AX  component-library cannot resolve @openwebhmi/protocol  ← merged 47da4ea
                ├── CODEX-AY  ci: install Tauri Linux build deps in Node job too  ← merged 7505a62
                └── CODEX-AZ  ci: AppImage bundling fails with 'failed to run linuxdeploy'  ← merged bd3d006 (Path B; 🎉 CI fully green for the first time across AU+AV+AW+AX+AY+AZ)

Website refresh (surface AN..AR features on openwebhmi.com — opened 2026-05-27)
        └── CODEX-BA  website refresh — landing + docs + download pages    ← merged a7ba50a (🎉 closes Phase 4 — all 22 in-flight tasks merged + AP rejected for VISION scope)

Tier 5 mechanical cleanups (drift-on-bump — opened 2026-05-29)
        └── CODEX-BB  Rust 1.96 toolchain bump + one assert_matches! example  ← open (mirrors CODEX-AM shape; scope-locked)
```

### v1.0 hardening backlog (whole-repo review — opened 2026-07-12)

A whole-repo review (five parallel review passes: core runtime, drivers, services/security, frontend, architecture) opened **36 tasks (BC..CL)**. The full validation matrix was green at review time — every finding below is latent, not caught by the existing suite. Priority tiers (business/risk order, not dependency order):

```
Tier 1 — Security (v1.0 blockers; small contained fixes; ship first)
        ├── CODEX-BC  ProjectStore identifier sanitization (path traversal → arbitrary file R/W)   ← CRITICAL
        ├── CODEX-BD  refuse to boot without an explicit JWT secret (kill hardcoded fallback)       ← CRITICAL
        ├── CODEX-BE  backup HTTP hardening (pre-auth body cap + header-first auth + TLS parity)     ← CRITICAL
        ├── CODEX-BF  server-authoritative write ACL (replace client-steerable view ACL)             ← HIGH
        ├── CODEX-BG  auth + connection hardening (login rate-limit/lockout, conn/message caps)       ← HIGH
        └── CODEX-BH  audit hash-chain HMAC keyed digest (tamper-evidence vs DB-write attacker)       ← HIGH (CFR21)

Tier 2 — Drivers (unblock the Phase-4 driver investment + the pre-1.0 hardware-soak gate)
        ├── CODEX-BJ  Subscription health and individual tag quality — submitted
        ├── CODEX-BI  Five-driver project routing and shared backoff — submitted
        ├── CODEX-BK  Rockwell rust-ethernet-ip 0.7 → 1.2 upgrade + typed writes (DINT/INT/SINT/LINT/REAL/LREAL) — submitted
        ├── CODEX-BL  MQTT broker recovery and cache quality — in progress, deterministic retry test pending
        ├── CODEX-BM  ADS notification fan-out (MPMC channel steals ~50% of concurrent-sub samples)      ← CRITICAL
        ├── CODEX-BN  ADS write range-checking (silent integer truncation on write)                     ← HIGH
        ├── CODEX-BO  Modbus hostname/DNS + per-request timeout + bounds-checked decode — submitted
        ├── CODEX-BP  OPC UA security, subscription cleanup and addressing — submitted
        └── CODEX-BQ  Sparkplug B conformance (signed-int decode, DEATH stale-marking, command writes)  ← MEDIUM

Tier 3 — Gateway data integrity & robustness
        ├── CODEX-BR  atomic artifact writes (Windows replacement and cleanup verified locally)
        ├── CODEX-BS  memory-tag namespace + honest write results (unknown-driver writes phantom-succeed)
        ├── CODEX-BT  reconnect write-queue safety (stale operator setpoints replayed to PLC on reconnect — SCADA safety)
        ├── CODEX-BU  gateway lifecycle hardening (fatal accept, dropped RPC replies, no keepalive, download leak)
        └── CODEX-BV  config-driven data paths (historian/alarm sqlite hardcoded into cwd)

Tier 4 — Scalability (before the performance-baseline milestone)
        ├── CODEX-BW  tag-engine scaling (single global lock, immortal slots, task-per-(conn×tag))
        └── CODEX-BX  gateway service-context refactor (process-global singletons, 900-line dispatch, unordered audit spawn)

Tier 5 — Frontend
        ├── CODEX-BY  runtime error boundaries (one throwing widget blanks the whole HMI)               ← HIGH
        ├── CODEX-BZ  gateway client robustness (zombie sockets, silent write drops, dangling requests)  ← HIGH
        ├── CODEX-CA  alarm subscription lifecycle (no alarm.unsubscribe; re-subscribe churn)            ← HIGH
        ├── CODEX-CB  runtime subscription + render architecture (whole-tree re-render per tag update)   ← HIGH (refactor)
        ├── CODEX-CC  designer editing integrity (script-source cross-contamination + uneditable JSON props)  ← HIGH
        └── CODEX-CD  component theming + accessibility (default pack ignores theme vars; generic aria-labels)

Tier 6 — SCADA feature parity (integrator blockers vs Ignition / FactoryTalk)
        ├── CODEX-CE  alarm deadband/hysteresis + on/off delay (analog-alarm chattering)
        ├── CODEX-CF  alarm ack state-machine fix (ack leaves a normalized alarm stuck Active)
        ├── CODEX-CG  historian SQL downsampling (full Medium load pending)
        └── CODEX-CH  audit query SQL pushdown (full-table load + Rust-side filter, indexes unused)

Tier 7 — Docs / ops / CI (honesty + operability)
        ├── CODEX-CI  docs-vs-code reconciliation (docs claim PyO3 + system.alarm/db/http + sandbox + UDTs the code lacks)
        ├── CODEX-CJ  gateway observability (/health + /metrics + optional structured logging)
        ├── CODEX-CK  CI hardening (single-platform, no --all-features, no cargo-deny, no release workflow)
        └── CODEX-CL  scripting system.* library gap (implement-or-defer the documented RPC surface + triggers; pairs with CI)
```

Cross-task coordination flagged in the briefs: **BW + BX** both edit `crates/gateway/src/server.rs`; **BZ + CA** both extend the `crates/protocol` + `packages/protocol-ts` pair (non-overlapping additions, same-commit sync); **BC + BE** both touch the backup restore path (BC owns manifest identifier validation, BE owns transport/resource hardening); **BH** reuses **BD**'s secret-provisioning shape; **CI + CL** are paired (CL decides implement-vs-defer per item, CI keeps the docs honest to that decision). Incidental finding for a future cleanup: `Cargo.toml` declares `pyo3 = "0.22"` as a workspace dep that no crate consumes (scripting is a subprocess, not PyO3).

Feature-parity sweep tasks are **independent** of each other (except for AN→AP audit coverage and AO→AT CSS-variable sharing noted in the briefs); they can run in any order Codex prefers. Priority order in the table reflects business value, not dependency order.

CI hygiene tasks AU + AV merged at `4e9bc9b`. Each unblocked the job's setup gate but exposed a downstream failure (AW = gateway WS test timeout; AX = component-library module resolution). Neither downstream failure is an AU/AV regression — both were masked by the earlier setup-step breakage. AW + AX are the actual "CI fully green" gate.

**🎉 Phase 4 v1.0 feature ladder complete.** AE (audit log), AF (backup/restore), AI (historian import closeout) all merged. Driver slice was AG (toolchain) → AD (ADS validation) → AH (ADS native notifications). Component slice closed at AC (25 components). Remaining v1.0 closeout includes the component SDK (EF), driver SDK, capacity program (DT), pre-1.0 hardware-validation 24h soak gate, plus the v1.1 polish list flagged across AE/AF/AI verdicts (SessionExpired hook, wiki/protocol/* pages, SQL-side audit-log filter pushdown, alarm-journal merge dedupe, designer session disconnect on replace).

**Quality sweep (review pass 2 — Rust 1.95 + edition 2024 idioms vs tokio/axum/ripgrep).** CODEX-AG was the mechanical edition migration; this is the deferred idiom modernization, sliced four ways. CODEX-AJ (Tier 1, runtime-health gaps) leads; AK/AL/AM open after AJ merges to avoid blurring correctness fixes with surface cleanup.

## Phase 5 — Manufacturing platform foundation and first modules

**Gate:** CN is a v1.0 cross-platform contract task. CM is documentation-only.
CO..CY do not begin until the relevant v1.0 hardening, plugin SDK, performance,
and hardware-validation gates are complete. `open` means the brief exists; it
does not pull post-1.0 implementation into the current release.

| Id | Title | Owner | Status | Last update | File |
|---|---|---|---|---|---|
| CODEX-EE | Add named project database access for Python scripts | codex | in-progress | 2026-12-27 codex [GPT-6] | [`CODEX-EE-named-database-scripting.md`](tasks/CODEX-EE-named-database-scripting.md) |
| CODEX-DV | Package optional shared-UI desktop designer with responsiveness proof | codex | open | 2026-12-26 codex [GPT-6] | [`CODEX-DV-desktop-host-performance.md`](tasks/CODEX-DV-desktop-host-performance.md) |
| CODEX-CM | Evidence-based manufacturing platform roadmap and task program | codex | submitted | 2026-09-29 codex [GPT-6] | [`CODEX-CM-manufacturing-platform-plan.md`](tasks/CODEX-CM-manufacturing-platform-plan.md) |
| CODEX-CN | Linux Designer v1 parity and three-platform release proof | codex | open | 2026-12-26 codex [GPT-6] | [`CODEX-CN-linux-designer-v1-parity.md`](tasks/CODEX-CN-linux-designer-v1-parity.md) |
| CODEX-CO | Module SDK and module-owned storage contract | codex | open | 2026-09-01 codex [gpt-5] | [`CODEX-CO-module-sdk-storage-contract.md`](tasks/CODEX-CO-module-sdk-storage-contract.md) |
| CODEX-CP | Versioned project templates and deterministic scenario engine | codex | open | 2026-09-01 codex [gpt-5] | [`CODEX-CP-project-templates-scenario-engine.md`](tasks/CODEX-CP-project-templates-scenario-engine.md) |
| CODEX-CQ | Optional equipment model and manufacturing fact/projection layer | codex | open | 2026-09-01 codex [gpt-5] | [`CODEX-CQ-equipment-manufacturing-facts.md`](tasks/CODEX-CQ-equipment-manufacturing-facts.md) |
| CODEX-CR | Server-authoritative machine command gateway and action ACLs | codex | in-progress | 2026-12-28 codex [GPT-6] | [`CODEX-CR-command-gateway-action-acl.md`](tasks/CODEX-CR-command-gateway-action-acl.md) |
| CODEX-CS | Manufacturing component pack and interactive line layout | codex | open | 2026-09-01 codex [gpt-5] | [`CODEX-CS-manufacturing-components-line-layout.md`](tasks/CODEX-CS-manufacturing-components-line-layout.md) |
| CODEX-CT | Production monitoring, targets, machine state, and timeline module | codex | open | 2026-09-01 codex [gpt-5] | [`CODEX-CT-production-state-timeline.md`](tasks/CODEX-CT-production-state-timeline.md) |
| CODEX-CU | Alarm maturity and equipment-aware fault analytics | codex | open | 2026-09-01 codex [gpt-5] | [`CODEX-CU-alarm-fault-analytics.md`](tasks/CODEX-CU-alarm-fault-analytics.md) |
| CODEX-CV | Reproducible report definitions, rendering, and export framework | codex | open | 2026-09-01 codex [gpt-5] | [`CODEX-CV-reporting-framework.md`](tasks/CODEX-CV-reporting-framework.md) |
| CODEX-CW | Versioned downtime policy, corrections, and recalculation module | codex | open | 2026-09-01 codex [gpt-5] | [`CODEX-CW-downtime-policy-recalculation.md`](tasks/CODEX-CW-downtime-policy-recalculation.md) |
| CODEX-CX | Quality-aware hierarchical OEE module | codex | open | 2026-09-01 codex [gpt-5] | [`CODEX-CX-oee-module.md`](tasks/CODEX-CX-oee-module.md) |
| CODEX-CY | Default-bundled fictional manufacturing demo and product-ready release gate | codex | open | 2026-09-01 codex [gpt-5] | [`CODEX-CY-manufacturing-demo-integration.md`](tasks/CODEX-CY-manufacturing-demo-integration.md) |
| CODEX-CZ | Demo marketing capture pipeline and public content kit | codex | in-progress | 2026-12-20 codex [GPT-6] | [`CODEX-CZ-demo-marketing-content-kit.md`](tasks/CODEX-CZ-demo-marketing-content-kit.md) |
| CODEX-DA | Generic Rockwell demo PLC profile, controller package, and hardware proof | codex | in-progress | 2026-12-21 codex [GPT-6] | [`CODEX-DA-rockwell-demo-plc-profile.md`](tasks/CODEX-DA-rockwell-demo-plc-profile.md) |
| CODEX-DB | Omarchy Linux first public demo deployment and video proof | codex | open | 2026-09-01 codex [gpt-5] | [`CODEX-DB-omarchy-first-demo-video.md`](tasks/CODEX-DB-omarchy-first-demo-video.md) |
| CODEX-DE | Website demo hub and shipped-product visual story | codex | in-progress | 2026-12-20 codex [GPT-6] | [`CODEX-DE-website-demo-hub-visual-story.md`](tasks/CODEX-DE-website-demo-hub-visual-story.md) |
| CODEX-DF | Website discoverability, social previews, and launch metadata | codex | open | 2026-09-01 codex [gpt-5] | [`CODEX-DF-website-discovery-social-metadata.md`](tasks/CODEX-DF-website-discovery-social-metadata.md) |

### Machine HMI work

[Automated Cell 1](../../examples/projects/automated-cell-1/README.md) is a standalone offline example.
EL can be tried independently. EM–ET track reusable platform work under the existing
Phase 5 gates. CY retains bundled release acceptance and CZ/DE retain the wider capture and website work.

| Id | Title | Owner | Status | Last update | File |
|---|---|---|---|---|---|
| CODEX-EL | Automated Cell 1 offline operator demo | codex | submitted | 2026-12-20 codex [GPT-6] | [`CODEX-EL-automated-cell-1.md`](tasks/CODEX-EL-automated-cell-1.md) |
| CODEX-EM | P0 Operator commands and permissive feedback | codex | in-progress | 2026-12-28 codex [GPT-6] | [`CODEX-EM-machine-actions.md`](tasks/CODEX-EM-machine-actions.md) |
| CODEX-EN | P0 Persistent machine layout and navigation | codex | in-progress | 2026-12-20 codex [GPT-6] | [`CODEX-EN-machine-layout.md`](tasks/CODEX-EN-machine-layout.md) |
| CODEX-EO | P1 Industrial widget pack | codex | in-progress | 2026-12-20 codex [GPT-6] | [`CODEX-EO-industrial-widgets.md`](tasks/CODEX-EO-industrial-widgets.md) |
| CODEX-EP | P1 Equipment templates and machine profiles | codex | in-progress | 2026-12-28 codex [GPT-6] | [`CODEX-EP-machine-profiles.md`](tasks/CODEX-EP-machine-profiles.md) |
| CODEX-EQ | P1 Designer machine wizard and disconnected preview | codex | in-progress | 2026-12-26 codex [GPT-6] | [`CODEX-EQ-machine-wizard.md`](tasks/CODEX-EQ-machine-wizard.md) |
| CODEX-ER | P2 Inspection records and production reports | codex | in-progress | 2026-12-20 codex [GPT-6] | [`CODEX-ER-inspection-records.md`](tasks/CODEX-ER-inspection-records.md) |
| CODEX-ES | P2 Industrial imaging and identification | codex | in-progress | 2026-12-20 codex [GPT-6] | [`CODEX-ES-device-viewer.md`](tasks/CODEX-ES-device-viewer.md) |
| CODEX-ET | P2 Maintenance and I/O diagnostics | codex | in-progress | 2026-12-20 codex [GPT-6] | [`CODEX-ET-maintenance-diagnostics.md`](tasks/CODEX-ET-maintenance-diagnostics.md) |

### Graphics catalog and project branding

Use the [graphics catalog](../graphics-catalog.md) and [palette guide](../theme-editor.md) for component selection and application branding. CD tracks broader theme and accessibility work.

| Id | Title | Owner | Status | Last update | File |
|---|---|---|---|---|---|
| CODEX-EU | Graphics catalog and component contribution guide | codex | submitted | 2026-12-20 codex [GPT-6] | [`CODEX-EU-graphics-catalog.md`](tasks/CODEX-EU-graphics-catalog.md) |
| CODEX-EV | Project palettes and machine branding | codex | submitted | 2026-12-20 codex [GPT-6] | [`CODEX-EV-project-palettes.md`](tasks/CODEX-EV-project-palettes.md) |
| CODEX-EW | Optional Logix project inventory for agent mapping | codex | in-progress | 2026-12-20 codex [GPT-6] | [`CODEX-EW-logix-inventory.md`](tasks/CODEX-EW-logix-inventory.md) |
| CODEX-EX | Native Siemens S7 after the five v1 driver targets | codex | open | 2026-12-20 codex [GPT-6] | [`CODEX-EX-siemens-s7.md`](tasks/CODEX-EX-siemens-s7.md) |
| CODEX-EY | Portable local gateway and simulated first run | codex | in-progress | 2026-12-28 codex [GPT-6] | [`CODEX-EY-portable-first-run.md`](tasks/CODEX-EY-portable-first-run.md) |
| CODEX-EZ | Read-only live values in the authoring canvas | codex | in-progress | 2026-12-28 codex [GPT-6] | [`CODEX-EZ-live-authoring-preview.md`](tasks/CODEX-EZ-live-authoring-preview.md) |

### Phase 5 dependency graph

```text
v1.0 hardening + plugin SDK + performance + hardware gate
  ├── CN  three-platform CLI and browser proof (v1.0)
  └── CO  module/storage contract
        ├── CP  project templates + deterministic scenarios
        ├── CQ  equipment + semantic facts/projections
        │     ├── CR  machine command gateway (also depends on BF/audit)
        │     ├── CS  manufacturing component pack + line layout
        │     └── CT  production + state timeline
        │           ├── CU  alarm/fault analytics
        │           ├── CV  reporting framework
        │           └── CW  downtime policy/recalculation
        │                 └── CX  OEE
        └─────────────────────────────── CY demo integration (incremental)
                                          ├── CZ marketing capture/content kit
                                          ├── DA Rockwell demo PLC profile + hardware proof
                                          └── CN + CZ + DA -> DB Omarchy first-video proof

DC website positioning/claim reconciliation (may proceed before the demo ships)
  └── CY + CZ + CN -> DE website demo hub/visual story
                        └── CZ -> DF discovery/social/launch metadata
                              (DB required only for published-video metadata)

DG ownership/provenance + licensing policy gate
  └── DJ remove unused EPL-derived Sparkplug schema
        └── DH atomic AGPL core/MPL protocol transition
              └── DI repository docs + website communication
              (DH + DI publish in one coordinated transition window)
```

Recipes/maintenance remain planned candidates after CR/CO. Part/process data,
SPC, energy, equipment health, traceability, Andon, and MES remain
exploratory/deferred and intentionally have no executable board task yet.

## Phase 3 — Core SCADA features

**🎉 Phase 3 code-complete.** All seven tasks merged (O, Q, S, R, P, T, U) plus the V closeout follow-up. The demo HMI now has the full SCADA stack: alarms + history + auth + alarm UI + trends + scripting + Monaco script editor with live error surfacing. Awaiting **manual-smoke validation** of the full 19-step checklist in [`apps/designer/README.md`](../../apps/designer/README.md) (covers Phase 2 and Phase 3 together) before tagging `v0.3.0`.

*(no open Phase 3 tasks)*

## Phase 2 — Designer MVP

**🎉 Phase 2 code-complete.** All Required-slice tasks (I/J/K/L/M + the CODEX-N follow-up) merged. Awaiting **manual-smoke validation** of the 10-step checklist in [`apps/designer/README.md`](../../apps/designer/README.md) before tagging `v0.2.0`. The Stretch slice (visual canvas, drag/drop, snap-to-grid, undo/redo, theme editor UI, four more components) is deferred to Phase 4 per the de-risked plan.

*(no open Phase 2 tasks)*

## Phase 1 — Vertical slice (PLC tag in browser, simulator-backed)

**🎉 Phase 1 complete.** Released as [`v0.1.0`](https://github.com/sergiogallegos/OpenWebHMI/releases/tag/v0.1.0). Exit criterion met: a PLC tag from the Rockwell driver, sourced from `examples/sim-rockwell`, updates live in the browser through the gateway, with quality propagation on simulator restart. Hardware validation remains gated to pre-1.0 (per `docs/roadmap.md`).

*(no open Phase 1 tasks)*

## Done

| Id | Title | Owner | Merge commit | Phase |
|---|---|---|---|---|
| CODEX-A | `packages/protocol-ts` — TS protocol types | codex | `75ccb9c` | 0 |
| CODEX-B | `crates/gateway` — WS gateway binary with sim provider | codex | `75ccb9c` | 0 |
| CODEX-C | `apps/runtime-web` — React+Vite client | codex | `75ccb9c` | 0 |
| CODEX-D | `.github/workflows/ci.yml` — Phase 0 CI | codex | `75ccb9c` | 0 |
| CODEX-E | `crates/driver-api` — Driver trait + types + supervisor | codex | `e19a3c2` | 1 |
| CODEX-G | `examples/sim-rockwell` — EtherNet/IP simulator harness | codex | `e19a3c2` | 1 |
| CODEX-F | `crates/driver-rockwell` — wrap `rust-ethernet-ip` 0.7.x | codex | `bc2d568` | 1 |
| CODEX-H | Phase 1 wire-up — gateway loads driver-rockwell, runtime-web shows PLC tag | codex | `ca481d4` | 1 |
| CODEX-I | `crates/project-store` — gateway-side project storage with versioning | codex | `24c1ac7` | 2 |
| CODEX-J | View schema + protocol additions for view-tree authoring | codex | `24c1ac7` | 2 |
| CODEX-K | `packages/component-library` — 6 essential components | codex | `24c1ac7` | 2 |
| CODEX-L | `apps/runtime-web` — load views from gateway, render via component library | codex | `921e3d9` | 2 |
| CODEX-N | `tag.write` end-to-end — protocol message + gateway routing to driver | codex | `f40b780` | 2 |
| CODEX-M | `apps/designer` — Tauri shell, project explorer, form-based view editor | codex | `bc5bd38` | 2 |
| CODEX-O | `crates/historian` — tag time-series storage + read API | codex | `9db711e` | 3 |
| CODEX-S | `crates/auth` — local users + roles + JWT sessions + per-view ACLs | codex | `7eff30a` | 3 |
| CODEX-Q | `crates/alarm-engine` — definitions + state machine + journal | codex | `ff56780` | 3 |
| CODEX-R | `AlarmTable` component + designer alarm config | codex | `29be0e9` | 3 |
| CODEX-P | `Trend` component — multi-pen historical + live chart | codex | `151afdb` | 3 |
| CODEX-T | `crates/scripting` — CPython 3.11+ host + worker subprocesses + system.* RPC | codex | `f8b74a9` | 3 |
| CODEX-V | Route `system.tag.write` through per-driver write queue | codex | `9db307e` | 3 |
| CODEX-U | Designer script editor — Monaco + Python syntax + system.* stubs | codex | `cfa1cc0` | 3 |
| CODEX-X | `crates/driver-modbus` — Modbus TCP + RTU client driver | codex | `16f11bb` | 4 |
| CODEX-W | `crates/driver-opcua` — OPC UA client driver | codex | `6a8c2e2` | 4 |
| CODEX-Y | `crates/driver-mqtt` — MQTT (generic + Sparkplug B) driver | codex | `6a8c2e2` | 4 |
| CODEX-AA | Close v1 scope gaps in `driver-mqtt` (TLS + WS + json_path + binary BE) | codex | `560227e` | 4 |
| CODEX-AB | Component library batch 2 — 8 new components (Gauge, ProgressBar, Slider, Dropdown, ToggleSwitch, Button, MultiState, AlarmBanner) | codex | `3e88046` | 4 |
| CODEX-AC | Component library batch 3 — 9 new components (Tabs, Modal, DataGrid, BarChart, PieChart, Card, Spinner, Divider, Stepper); v1 25-component target met | codex | `6bff505` | 4 |
| CODEX-Z | `crates/driver-ads` — Beckhoff TwinCAT (ADS) client driver; implementation-merged but not production-validated (see CODEX-AD) | codex | `f34ebd6` | 4 |
| CODEX-AG | Workspace toolchain modernization — pin Rust 1.95.0 + edition 2024 | codex | `9a96871` | 4 |
| CODEX-AD | ADS validation hardening — TwinCAT-router FFI backend + hardware-validated against CX-23F092 | codex | `54ec808` | 4 |
| CODEX-AH | Native ADS device notifications via TcAdsDll FFI — closes AD's polling regression | codex | `2be075e` | 4 |
| CODEX-AE | `crates/audit-log` — SQLite security event journal + query/subscribe wire protocol + gateway hooks | codex | `83aac91` | 4 |
| CODEX-AF | `crates/backup` — project export/import + gateway HTTP side-channel; historian/alarm import deferred to CODEX-AI | codex | `83aac91` | 4 |
| CODEX-AI | Historian + alarm-journal import path in `crates/backup` — closes AF's v1.0 gap | codex | `79e0ec4` | 4 |
| CODEX-AJ | Async hygiene — blocking SQLite spawn_blocking, coordinated shutdown, scripting fan-in | codex | `8022426` | 4 |
| CODEX-AK | Tokio handle ergonomics — AbortHandle map sweep, cancel-safety docs, per-connection drain | codex | `3bde658` | 4 |
| CODEX-AL | API polish — TagPath + DriverId newtypes, #[non_exhaustive] sweep, ScriptHost cheap-clone | codex | `79ee864` | 4 |
| CODEX-AU | ci: install Tauri Linux build deps so the Rust job's clippy step succeeds | codex | `4e9bc9b` | 4 |
| CODEX-AV | ci: resolve pnpm version conflict (workflow vs package.json packageManager) | codex | `4e9bc9b` | 4 |
| CODEX-AQ | Historian capacity + retention callout — docs, plus optional retention-policy MVP | codex | `411f449` | 4 |
| CODEX-AR | Raspberry Pi deployment guide — hardware spec, build, systemd, known limits | codex | `411f449` | 4 |
| CODEX-AY | ci: install Tauri Linux build deps in the Node job too (pnpm build step runs tauri build) | codex | `7505a62` | 4 |
| CODEX-AW | tests: stabilize gateway WS script-event integration test (websocket_gateway_forwards_script_events_by_project timeout) | codex | `cc2e1f7` | 4 |
| CODEX-AX | packages: fix component-library typecheck — cannot resolve @openwebhmi/protocol | codex | `47da4ea` | 4 |
| CODEX-AS | Widget export/import between projects — single-widget JSON round-trip | codex | `a225aa7` | 4 |
| CODEX-AO | Designer Theme Editor UI — pulled deferred v0.2 Stretch item forward | codex | `428a9cf` | 4 |
| CODEX-AT | Material Design widget pack — demo subset proving theme-pack architecture | codex | `428a9cf` | 4 |
| CODEX-AN | audit-log CFR21 Part 11 framing + tamper-evident hash chain | codex | `66d9e76` | 4 |
| CODEX-AM | Stdlib + deps modernization — thiserror = "2", single format-capture, missing-docs lint consistency | codex | `823d7a1` | 4 |
| CODEX-AZ | ci: AppImage bundling fails with 'failed to run linuxdeploy' (apps/designer tauri build) | codex | `bd3d006` | 4 |
| CODEX-BA | website refresh — surface AN/AO/AS/AT/AQ/AR features on openwebhmi.com landing + docs + download pages | codex | `a7ba50a` | 4 |
| CODEX-DC | Website positioning and shipped-versus-planned claim reconciliation; interactive browser smoke deferred | codex | `53843e5` | 4 |
| CODEX-DG | AGPL/MPL transition specification, ownership audit, CLA, and policy gates; attorney review gates DH | codex | `53843e5` | 4 |
| CODEX-DJ | Remove unused EPL-derived Sparkplug schema and reconcile provenance docs | codex | `53843e5` | 4 |
| CODEX-DH | Launch AGPL product core, MPL protocol exceptions, source surfaces, notices, and CI enforcement | codex | `549829e` | 4 |
| CODEX-DI | Publish coordinated AGPL/MPL repository and website communication; visual smoke deferred | codex | `549829e` | 4 |

## Conventions

- **Status values:** `open`, `in-progress`, `submitted`, `under-review`, `merged`, `rejected`.
- **`merged` rows** move to the `## Done` section with their merge commit reference.
- **Owner ≠ author of brief.** Owner is who is currently *doing* the work. Briefs are always authored by claude.
- **One row per task file.** If a task spawns subtasks, give them their own ids.
