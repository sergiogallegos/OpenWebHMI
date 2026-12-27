# OpenWebHMI capability review and approved priorities

27 December 2026 · Windows · Evidence from the development checkout based on `e4a64b0` with local authoring and recovery work. The maintainer approved three new briefs (FB, FC, FD), extensions to CR and FA, and the priorities and deferrals below. The [task board](../docs/agents/board.md) tracks current delivery.

## Recommendation

Start with one shared-server pilot. Use a loopback controller simulator, two Runtime operators and a read-only observer. Record one trace across a lost connection, a trip, two competing requests and a gateway restart. The two-Designer recovery test gives us a useful fixture. It does not prove operator behavior.

The initial audit counted 51 open and 31 in-progress briefs, including superseded BB. The following table records the approved work in dependency order.

| Order | Decision | Why it matters | Acceptance test |
|---|---|---|---|
| 1 | **CODEX-FB · P0 · Live tag synchronization** (G02–03) | In `crates/gateway/src/server.rs`, the tag subscribe branch reads the snapshot before the forwarder subscribes. `TagStore::subscribe` only sees future updates. The last change could be missed. The lag and full-queue paths also need a recovery signal. | Force exactly one update during handoff and then silence. Both clients must converge. Overflow one reader, mark its data stale and resnapshot it. Keep another reader current. Compare actual device reads at 1 and 10 clients under DT. |
| 2 | **CODEX-FC · P0 · Signal age and quality** (T02, A01, H01, U07) | `TagStore::publish` timestamps receipt. A connected socket alone cannot prove a live source. On driver loss, `publish_bad_for_tags` can send a diagnostic string and `evaluate_snapshot` treats an unevaluable condition as false. This risks a false clear. | Freeze a known periodic source with its socket open. Distinguish valid zero, unchanged healthy value, stale and disconnected. Preserve source time where available. Confirm the display, active alarm, script and history agree, including recovery. Define freshness for change-only sources using device health or explicit refresh. |
| 3 | **CODEX-FD · P0 · Durable alarm occurrences** (A02–03) after CF | `AlarmEngineHandle::ack` addresses a definition and emits a synthetic transition. CF covers state-machine correctness and explicitly excludes wire changes. A unique occurrence must survive restart and reach both clients. | Trip, clear, trip again, then acknowledge the first event from two sessions. One effective transition with actor, time and note. The new event stays independent and both clients agree after restart. Pair protocol and client changes. |
| 4 | **Extend CR · P0 · Competing commands and lost replies** (C01–04, S04) with EM/BT | Single-use offers and dispatch deadlines already exist. What happens across two authorized sockets targeting one asset needs an explicit policy. Screen draft reconciliation cannot establish the outcome of a machine command. | Race two requests under an explicit authority policy. Drop one connection after dispatch. Show the uncertain outcome until reconciled by ID and actual feedback. Prove zero automatic replay, a traceable decision for both users and rejection of a stale revision. Test typed speed entry separately under CR. Keep PLC interlocks and sequencing in the controller. |
| 5 | **Extend FA · P1 · Agent change impact** (N05, T01, E02) with DY | FA already proposes bounded diagnostics. A reverse index adds value before the agent edits a tag. This can run in parallel with 1–4. | Seed a tag in views, bindings, alarms, history, commands, scripts and reports. Ask which resources use it. Return stable IDs and source locations against one revision. Flag dynamic references as unresolved. Prove no script runs, network calls, writes or activation in offline mode. |

These findings come from code inspection and the listed tests. The remaining failure scenarios still need dedicated reproductions. A proposed risk is not a recorded plant incident.

## Reuse existing work

- **First machine installation.** Keep clean Windows install, kiosk and service restart with EY/BV. Extend the clean-host rehearsal under ED/BE to cover identity, certificate references, journal, history and recovery time. The project archive alone is insufficient.
- **Typed setpoints.** CR already requires value and range validation. Add units, scaling, confirmation and requested/accepted/observed values to its test. Named-command mode currently blocks ordinary tag writes. Add numeric actions only through an approved policy.
- **Agent authoring.** Keep traceability with DY, portable source with DX, edit conflicts with DZ and deployment approval with DR/ED. A draft-only service identity deserves a role matrix alongside human accounts.
- **Reusable templates.** Prove one VFD twice under EP. Use the cooling loop for quality and trend gaps, the existing PackML or inspection cell for machine behavior and the clean-host kit for infrastructure. Avoid four independent template frameworks.
- **History and scale.** Keep recording durability with DS, bounded queries with CG and mixed-load evidence with DT. Start the proposed nine-station test at 2,000 synthetic tags, 1,800 scheduled samples/s before filtering (200 × 4 + 800 × 1 + 1,000 ÷ 5), and 1/5/20 clients. Report historian admission separately. These numbers describe a workload. No throughput or capacity claim follows.
- **Defer.** Full ES/EN localization is currently post-v1. Prioritize touch, units and accessible status under CD. Revisit translation earlier only with a named deployment requirement. Canvas expansion is deferred. VISION excludes recipes, MES and clustering from v1. AP was rejected. Do not reopen it or start distributed HA, ERP, OEE, genealogy, compliance certification or an extension marketplace from this comparison.

## Support summary and release gates

| Profile | Evidence suitable for a public statement | Still required |
|---|---|---|
| Machine | Windows development builds support offline CLI rehearsal. A loopback EtherNet/IP simulator accepted a named Boolean request. A temporary gateway supported a project backup round trip. | Clean offline restart and full restore, reliable quality and alarm occurrence handling, actual touch target, and outstanding hardware endurance. |
| Plant | Two Windows Chrome Designer sessions reviewed and staged screen text and recovered from interruption. | The three-client operator pilot, revocation, simultaneous command handling, resynchronization, backlog recovery and measured service budgets. |
| Distributed | No v1 HA or federation claim. | A separate scope decision, ownership and failover tests before offering it. |
| Vertical applications | Station and PackML examples have limited evidence in project reports. | A selected end-to-end workflow with identity, incomplete records and recovery. No MES claim. |

### Evidence boundaries and documentation differences

- The website (`apps/website/src/pages/index.astro`) calls 30 days a target. `docs/historian.md` describes limits. The running-project path already calls `spawn_history_recorder`, so “no ingestion” would also be inaccurate. A per-tag recorder and a proven retention policy are separate claims.
- `docs/feature-matrix.md` describes commitments. For example, its Sparkplug entry does not close BQ. The Windows evidence for this review covers a Rockwell simulator. Existing board reports separately record physical EtherNet/IP, read-only OPC UA and Modbus TCP trials, MQTT loopback and ADS TwinCAT simulation. They do not qualify every driver operation or endurance target. See `docs/agents/board.md` and the linked bench reports.
- Browser demos and generated simulation packages are distinct from the authenticated gateway. Screen revision staging covers titles and static labels on existing script-free projects. Broad commands, active machine replacement and full-system restore require separate proof.
- This review uses the supplied comparison as a requirements list. It does not independently verify vendor claims, licenses or current product versions.

## Evidence key

Use this table with the requirement rows. Each row identifies the strongest relevant subset inspected. **Partial** means there is evidence for a subset only. **Code** identifies an implementation inspected without a dedicated run. **Unknown** means the requested outcome lacks sufficient evidence. **Planned** refers to an existing brief. No row is marked fully verified on the basis of a narrower test.

| Key | Target and result |
|---|---|
| I | Source inspection only for the stated path. No end-to-end acceptance claim. |
| D | Existing project documentation, planning or bench record. No rerun of that historical demonstration. |
| R | Windows, debug default features. Four auth, ten gateway integration and nine project protocol tests passed three times with `OWHMI_TEST_CLI` set and ignored cases included. Temporary storage and loopback only. |
| C | Windows CLI tests including offline generation, migration, review, packages, interrupted stage and read-only reconciliation passed. |
| T | Windows rustls WSS client against a local TLS test peer with per-process test trust. Accepted matching chain and IP. Rejected unknown issuer and wrong IP. No deployed site or machine trust changes. |
| B | Windows Chrome 159, two real Designer sessions against a disposable local gateway. Three consecutive passes on the rebuilt bundle. Tested invalidated sessions by signing-key rotation. Idle expiry tested separately using paused Tokio time. |
| W | Workspace TypeScript typechecks and tests passed, including 68 Designer, 69 Runtime and 97 component tests. Four builds passed. These are not physical panel tests. |
| L | Windows `sim-tests` opt-in. `phase1_e2e::machine_command_reaches_loopback_rockwell_simulator` passed. One request-bit path, no physical PLC or machine cycle. |

The initial Python forwarding test reached the Windows Store alias. Using `OPENWEBHMI_PYTHON` with the installed Python 3.12 resolved it. Standalone auth compilation lacked NASM in this shell. Combined auth/gateway tests built successfully. No full Rust workspace, external gateway, customer equipment, measured plant workload or Linux/macOS rerun. The supplied audit provided the 64 requirement IDs. Existing issue references use the local task board. No external tracker was queried.

## Requirement crosswalk

M = machine, P = plant, D = distributed, X = vertical application. Rust paths below start at `crates/<crate>/src/`, app paths at `apps/` and component paths at `packages/`. Brief references omit the CODEX prefix. Priority indicates the intended order for remaining work.

| ID | Profile | Status | Source or brief | Evidence | Scope and missing proof | Priority and action |
|---|---|---|---|---|---|---|
| G01 | M | Partial | gateway/main.rs • spawn_history_recorder, spawn_alarm_runtime | R | Gateway owns acquisition when a project runs. Prove offline boot, kiosk and service restart. | P1 EY/BV/CK |
| G02 | P | Partial | gateway/project.rs • spawn_project, tag-engine/lib.rs • TagStore | R | Driver groups feed shared slots. Measure actual device requests at 1 and 10 clients with a stalled reader. | P0 DT/BG |
| G03 | P | Partial | gateway/server.rs • spawn_forwarder, tag-engine/lib.rs • subscribe | R | Snapshot precedes future-only subscription. Close the handoff gap and recover lagged clients. | P0 FB |
| G04 | P | Partial | designer/src/App.tsx • recovery, runtime-web/src/App.tsx | B | Two Designer edit buffers isolated. Prove independent Runtime filters and navigation against the same alarms. Localization is later. | P1 DT/CD |
| G05 | P | Partial | gateway/reports.rs • CalculationPool, server/limits.rs | R | Limits exist. Measure query interference, slow-client latency and memory with scans running. | P1 DT/CJ |
| G06 | P | Partial | gateway/server.rs • AuthContext, subscriptions | R | Project and session context exist. Verify area isolation, station identity and revocation on active sockets. | P1 BG/BF |
| T01 | M | Code | project-store/types.rs • TagConfig | I | Path, driver, address and history are present. Need immutable identity across rename, engineering units, access and ranges. | P1 extend DX |
| T02 | M | Code | gateway/project.rs • run_subscription_until_disconnect, tag-engine/lib.rs • publish | I | Server timestamp and quality exist. Detect frozen inputs and preserve source timestamps across consumers. | P0 FC |
| T03 | M | Code | project-store/types.rs • TagConfig, gateway/project.rs • spawn_project | I | Device mappings exist. Check memory persistence and expression cycle and quality semantics separately. | P2 BS |
| T04 | M | Partial | docs/machine-profiles.md, docs/agents/tasks • EP | D | Machine profiles exist. Demonstrate two drive instances with inherited changes and protected overrides. | P1 EP/CP |
| T05 | M | Partial | gateway/project.rs • spawn_project, docs/gateway-drivers.md | L/D | Five driver families. See evidence by operation below. Do not generalize one simulator result. | P1 BI–BP/CI |
| T06 | P | Partial | driver-ads/symbols.rs, docs/gateway-drivers.md | D | Qualify structure and array handling, namespace stability, ADS symbol reloads, word order and MQTT freshness per driver. | P1 BK–BQ |
| T07 | P | Partial | docs/logix-inventory.md • inventory | D | Synthetic Logix comparison available. Repeat a real offline import and check index, type and identity drift. | P1 EW |
| U01 | M | Out of scope | VISION.md • Browser verification | D | Retain existing forms. Canvas expansion and desktop IDE parity are deferred. | Hold DV |
| U02 | M | Partial | component-library/src/components • NumericInput, MachineCommand, Trend | W | Widgets and component tests exist. Exercise every binding under good, bad, stale and absent data in Runtime. | P1 CD/EO |
| U03 | M | Code | component-library/src/components • MachineLayout, Modal | I | Navigation pieces exist. Exercise two parameterized motor details and verify feedback and action target after back navigation. | P1 EN/EP |
| U04 | M | Partial | component-library/src/components/NumericInput.tsx, docs/feature-matrix.md §3 | W | Control tests exist. Test a real touch panel and decimal handling. Full translation is currently post-v1. | P1 CD, later ES/EN |
| U05 | P | Partial | runtime-web/src/App.tsx, auth/roles.rs • Role | R/W | View permissions and browser display exist. Verify monitor-only enforcement and unclipped confirmations across targets. | P1 BF/EZ/CN |
| U06 | M | Partial | docs/graphics-catalog.md, docs/machine-profiles.md | D | Packs and profiles exist. Prove a versioned faceplate upgrade across two projects and rollback. | P1 EP/EF |
| U07 | M | Partial | docs/machine-commands.md • SignalChip, docs/station-production.md | L/D | Permissive and feedback signals exist. Capture first-out cause with age and recovery text. | P1 EM/ET |
| C01 | M | Partial | gateway/server/commands.rs • Connection::execute | L | Opt-in Boolean request, role, revision, permissive and audit. Extend mode, quality and equipment policy checks. | P0 CR/EM |
| C02 | M | Partial | docs/machine-commands.md • Scope, NumericInput.tsx | W/D | Normal inputs exist. Named mode blocks raw writes and has no numeric action. Prove bounds, units, requested, accepted and actual values. | P1 extend CR |
| C03 | P | Unknown | gateway/server/commands.rs • Offer, Connection::execute | I | Single-use offers are scoped to a socket. No proof of cross-session equipment arbitration. | P0 CR |
| C04 | M | Partial | runtime-web/src/gatewayClient.ts • clearCommands, docs/machine-commands.md | L/I | No automatic named request replay. Retain an uncertain result across reconnect and resolve it by ID. Test raw queues separately. | P0 CR, BT |
| C05 | M | Out of scope | VISION.md • No MES, CODEX-AP | D | Recipes require a scope decision after v1. Preserve interrupted-application acceptance for later. | Hold AP rejected |
| A01 | M | Partial | alarm-engine/types.rs • AlarmCondition, engine.rs • evaluate_snapshot | R/I | Discrete and threshold types exist. Verify quality alarms, deadband and delays without false clears. | P0 CE, FC |
| A02 | M | Code | alarm-engine/engine.rs • AlarmEngineHandle::ack, journal.rs | I | Acks identify an alarm definition. Prove durable occurrence identity through clear, recurrence and restart. | P0 FD |
| A03 | P | Partial | protocol/lib.rs • AlarmAck, alarm-engine/engine.rs • ack | R/I | Actor and note exist. Race two users, require one effective transition and both clients converging. | P0 FD |
| A04 | P | Planned | docs/agents/tasks • CU | D | Shelving and flood analytics mapped. Add restart expiry and out-of-service reason checks when scheduled. | P2 CU |
| A05 | P | Unknown | docs/feature-matrix.md • Alarms | D | No end-to-end escalation evidence reviewed. Defer until an on-call workflow is specified. | Hold |
| H01 | M | Code | gateway/main.rs • spawn_history_recorder, historian/recorder.rs • HistoryTagConfig | I | Rate and deadband are wired. Verify pulse loss, timestamp semantics, maximum interval and selected sample counts. | P1 DS |
| H02 | M | Code | component-library/src/components/Trend.tsx • Trend | I | Multi-pen and historical reads exist. Show gaps, inspect raw export and verify quality through zoom. | P1 EO/CG |
| H03 | P | Code | historian/store.rs • HistorianStore, aggregations.rs | I | Storage and aggregation exist. Measure peak preservation and query bounds while ingesting. | P1 CG/DS |
| H04 | P | Planned | docs/agents/tasks • DS, historian/recorder.rs | D | Show durable outage recovery, deduplication, pressure and explicit losses before claiming retention. | P1 DS/DT |
| H05 | P | Partial | gateway/reports.rs • Reports, scheduled.rs • transition | D | PDF/CSV and scheduled work exist. Exercise shift boundaries, daylight-saving time and delivery retries. | P2 EB/CV |
| S01 | M | Partial | auth/roles.rs • Role, auth/sessions.rs • verify_with_lifetime | R/B | Local identity and expiry demonstrated. Immediate revocation across all resources, station roles and service accounts remain open. | P1 BG/BF |
| S02 | P | Unknown | gateway/server.rs • AuthContext | I | Local login does not establish central identity or outage policy. Confirm customer directory need. | Hold |
| S03 | M | Partial | cli/gateway.rs • handshake, gateway/server.rs • TLS | T | Test trust accepted and wrong identity or CA rejected. Verify site rotation, recovery, redaction and trust inventory. | P1 BG/BE/ED |
| S04 | M | Partial | gateway/server/commands.rs • execute, project-store/store/revisions.rs | L/R | Command and revision trails exist. Reconstruct changes across restart with station and approval IDs. | P1 BH/CH/DR |
| S05 | D | Out of scope | docs/audit-log-cfr21-mapping.md | D | No sector compliance claim. Scope with a site and validation owner first. | Hold |
| E01 | M | Partial | cli/main.rs • commands, cli/workspace.rs | C | Deterministic offline workflows and migration tests pass. Extend to arbitrary deployed projects. | P1 DX/DY |
| E02 | M | Partial | cli/machine/requirements.rs • review, docs/requirements.md | C | Offline mapping checks and evidence exist. Exercise forced quality through the deployed renderer. | P1 DY/EQ |
| E03 | P | Partial | project-store/store/revisions.rs • RevisionState, docs/application-deployment.md | R | Screen staging, activation and rollback pass. Exercise command dialogs during a deployment and complete project replacement. | P1 DR/ED |
| E04 | P | Partial | cli/screens.rs • reconcile, designer/src/modules/RevisionPanel.tsx | B/C/R | Concurrent title and static text review works. Extend to equipment changes and environment-specific promotion. | P1 DZ/ED |
| E05 | P | Partial | gateway/scheduled.rs • transition, reports.rs • CalculationPool | R/D | Script events and bounded jobs exist. Check least-privilege identities and cancellation under sustained acquisition. | P1 EB/EC/CL |
| E06 | M | Partial | cli/target.rs, docs/offline-packages.md | C | Offline package rehearsal passes. Prove clean-host service provisioning, upgrade, notices and rollback. | P1 EY/CK/CN |
| E07 | M | Partial | backup/lib.rs • BackupOptions, import_project_for | R | Project round trip passed. Demonstrate identity, journal, trust and history recovery on a clean host with separate secrets. | P1 extend EY/ED/BE |
| E08 | P | Planned | docs/agents/tasks • CJ, FA | D | Require a bounded, redacted bundle that explains a slow scan and disk pressure at a named revision. | P1 CJ/FA |
| I01 | P | Partial | protocol/lib.rs • ClientMessage, docs/python-databases.md | D/R | WS messages and optional database paths exist. Demonstrate resumable external subscription and local operation during DB outage. | P2 EE/CL |
| I02 | P | Partial | driver-mqtt, driver-opcua, docs/gateway-drivers.md | D | Keep client and subscriber roles explicit. Prove publication separately. OPC UA server is post-v1. | P2 BQ/BP |
| I03 | D | Out of scope | docs/planning/project-engineering.md | D | One target first. Fleet-wide deployment needs a separate ownership model. | Hold |
| D01 | D | Out of scope | VISION.md • Single gateway | D | No v1 standby or clustering. | Hold |
| D02 | D | Out of scope | VISION.md • Single gateway | D | Local restore testing remains important. Replicated failover targets require a later scope decision. | Hold |
| D03 | D | Out of scope | VISION.md • Single gateway | D | No v1 federation. Prove disconnected operation locally under G01. | Hold |
| X01 | X | Out of scope | VISION.md • MES, docs/station-production.md | D | Station records are distinct from mixed-shift OEE. Keep later planning. | Hold CT/CW/CX |
| X02 | X | Out of scope | docs/station-production.md, VISION.md | D | Station records do not establish lot genealogy or rework continuity. | Hold ER/ES |
| X03 | X | Unknown | docs/station-production.md • inspection | D | Inspection results exist. Sampling plans, product-revision holds and SPC need a customer workflow. | Hold ER |
| X04 | X | Out of scope | VISION.md • MES | D | Require external business ownership and idempotent reconciliation before adding dispatch. | Hold |
| X05 | X | Partial | examples/projects/packml-ads/README.md | D | There is a discrete-cell example. Keep batch and utility solutions separate until selected. | P2 EP/ET |
| N01 | M | Partial | cli/main.rs • commands, cli/screens.rs • compare | C/B | Discoverable commands and typed screen boundaries exist. Verify full faceplate round trip and field preservation. | P1 DX/DY/DZ |
| N02 | M | Partial | cli/machine/requirements.rs • compile, review | C | Requirement evidence and deterministic generation tested. Extend to named trend, unit and scenario provenance. | P1 DY |
| N03 | P | Partial | cli/screens.rs • submit, gateway/server.rs • ProjectRevision | R | Operator denied, author stages and admin publishes. Define draft-only agent credentials and audit links to approvals. | P1 DR/ED |
| N04 | P | Planned | docs/agents/tasks • CO, EF | D | Versioned offline extensions need permission boundaries, dependency review and rollback. | P2 CO/EF |
| N05 | P | Planned | docs/agents/tasks • FA, docs/logix-inventory.md | D | FA covers diagnostics. Add offline reverse references and impact checks with explicit incomplete results. | P1 FA |
