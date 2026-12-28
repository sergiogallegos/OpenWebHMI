# OpenWebHMI — Feature Matrix

> Side-by-side feature catalog of **Inductive Automation Ignition** (primary reference) and **FactoryTalk Optix** (secondary reference) against the OpenWebHMI plan.
>
> **Status legend** for OpenWebHMI:
> - 🟢 **v1** — committed for 1.0 release (Phases 0–4, see [`roadmap.md`](roadmap.md))
> - 🟡 **post-1.0** — planned but after 1.0 (Phase 5+)
> - 🔵 **maybe** — community-driven; if someone wants it, we'd accept a PR
> - ⚪ **not planned** — explicitly out of scope; safety, regulatory, or strategic reasons
>
> "Ignition" / "Optix" columns: ✅ = ships in product, ➕ = ships in extension/module, ❌ = not available, ❔ = uncertain.
>
> The [engine and capacity plan](planning/engine-and-capacity.md) adds a reusable engine, source-based engineering with browser verification, and unproven 50K-tag/30-day-history workload targets. Green v1 marks a commitment, not implemented or certified capability.
>
> This matrix is the **scope contract** for 1.0. If a feature is marked v1 here and slips, it's a roadmap conversation, not a quiet drop.

---

## Current evidence and limits

The [shared-server pilot](roadmap.md#shared-server-pilot) remains open. Windows development builds support offline CLI rehearsal. Two Designer sessions exercised screen draft recovery. Two Runtime operators competed for a simulated setpoint while a Viewer observed the result. Physical equipment validation remains open.

| Capability | Current limit | Planned acceptance |
|---|---|---|
| Shared tag feeds | Atomic handoff and recovery from queue pressure restore current state. Intermediate values can be skipped. [One and ten readers](gateway-drivers.md#verify-shared-modbus-reads) shared a simulated Modbus scan. | [Optional expiry](gateway-drivers.md#monitor-signal-freshness) detects silent periodic inputs. DT still needs mixed-load measurements. |
| Operator commands | [Named actions](machine-commands.md) arbitrate per equipment. Boolean requests and confirmed numeric setpoints use single-use grants. Runtime checks retained outcomes by ID after transport loss and displays feedback independently. | In-flight gateway restart and hardware validation remain open. The [Modbus simulator](gateway-drivers.md#raw-writes-across-reconnects) verified that offline raw writes stay discarded after reconnect. |
| Agent change impact | Offline diagnostics do not yet establish all affected resources. | FA adds revision-specific reverse references with explicit unresolved results. |

## 1. Connectivity (drivers)

| Feature | Ignition | Optix | OpenWebHMI |
|---|:-:|:-:|---|
| Rockwell EtherNet/IP (CompactLogix, ControlLogix) | ✅ | ✅ | 🟢 v1 (Phase 1, via `rust-ethernet-ip`) |
| Rockwell Micro800 / Micrologix | ✅ | ❔ | 🟡 post-1.0 (depends on `rust-ethernet-ip` support) |
| Siemens S7 (S7-300/400/1200/1500) | ✅ | ✅ | 🟡 post-1.0 (S7 native; v1 covers Siemens via OPC UA) |
| Modbus TCP | ✅ | ✅ | 🟢 v1 (Phase 4, in development — `crates/driver-modbus`) |
| Modbus RTU (serial) | ✅ | ✅ | 🟢 v1 (Phase 4, in development — same crate, RTU transport) |
| OPC UA client | ✅ | ✅ | 🟢 v1 (Phase 4, simulator-validated — `crates/driver-opcua`) |
| OPC UA server (expose gateway tags) | ✅ | ✅ | 🟡 post-1.0 |
| OPC DA client (legacy) | ➕ | ❌ | ⚪ not planned |
| Omron FINS / EtherNet/IP | ➕ | ❔ | 🔵 maybe |
| BACnet/IP | ➕ | ❔ | 🔵 maybe (HVAC adjacency) |
| MQTT (generic) | ➕ | ✅ | 🟢 v1 (Phase 4, simulator-validated — `crates/driver-mqtt`, generic mode) |
| MQTT Sparkplug B | ➕ (Cirrus Link) | ✅ | 🟢 v1 (Phase 4, simulator-validated — same crate, Sparkplug B mode) |
| DNP3 (utility / SCADA) | ➕ | ❌ | ⚪ not planned |
| ASCII / custom serial | ➕ | ✅ | 🔵 maybe |
| Beckhoff TwinCAT (ADS) | ➕ | ❔ | 🟢 v1 (Phase 4, hardware-validated via TwinCAT-router backend; reconnect/native-notification polish pending) |
| GE / Emerson DeltaV | ➕ | ❔ | 🔵 maybe |
| Built-in driver SDK for community drivers | ✅ (Module SDK) | ✅ | 🟢 v1 (Phase 4) |

## 2. Tags

| Feature | Ignition | Optix | OpenWebHMI |
|---|:-:|:-:|---|
| Tag providers (multiple, scoped) | ✅ | ❔ | 🟢 v1 |
| OPC tag (driven by driver) | ✅ | ✅ | 🟢 v1 |
| Memory tag (gateway-owned, settable) | ✅ | ✅ | 🟢 v1 |
| Expression tag (derived) | ✅ | ✅ | 🟢 v1 (Phase 3) |
| Reference tag (alias) | ✅ | ❔ | 🟢 v1 |
| Query tag (DB-backed) | ✅ | ❔ | 🟡 post-1.0 |
| User-Defined Types (UDTs / Object Types) | ✅ | ✅ (Information Model) | 🟢 v1 |
| Tag history (per-tag logging config) | ✅ | ✅ | 🟢 v1 (Phase 3) |
| Tag-level alarms (built into the tag) | ✅ | ✅ | 🟢 v1 (Phase 3) |
| Tag scaling / engineering units | ✅ | ✅ | 🟢 v1 |
| Tag deadband (report-by-exception threshold) | ✅ | ✅ | 🟢 v1 |
| Quality propagation (Good/Bad/Uncertain/Stale) | ✅ | ✅ | 🟢 v1 target. Runtime, alarms, scripts and history carry quality. Identical replies renew freshness even if PLC logic has stopped. |
| Tag tree / browse | ✅ | ✅ | 🟢 v1 |
| Bulk tag editor | ✅ | ✅ | 🟢 v1 target through source editing and validation |
| Tag import/export (CSV/JSON) | ✅ | ✅ | 🟢 v1 (Phase 2) |
| Tag groups (poll rate scheduling) | ✅ | ✅ | 🟢 v1 |

## 3. HMI / visualization

| Feature | Ignition | Optix | OpenWebHMI |
|---|:-:|:-:|---|
| Web runtime (browser, no install) | ✅ Perspective | ✅ WebPresentation | 🟢 v1 |
| Desktop runtime (native window) | ✅ Vision (Java) | ✅ | 🟡 post-1.0 (Tauri-based, reuses web runtime) |
| Mobile-responsive layouts | ✅ | ✅ | 🟡 post-1.0 |
| Native mobile apps (iOS/Android) | ✅ Perspective app | ❔ | 🔵 maybe (PWA likely sufficient) |
| Drag/drop visual designer | ✅ | ✅ | 🔵 deferred |
| Component property panel | ✅ | ✅ | 🟢 v1 |
| Tag-to-prop binding picker | ✅ | ✅ | 🟢 v1 |
| Expression bindings | ✅ | ✅ | 🟢 v1 (Phase 3) |
| Themes (project-level) | ✅ | ✅ | 🟢 v1 (Phase 2) |
| Styles / style classes | ✅ | ✅ | 🟢 v1 (Phase 2) |
| Templates / reusable view fragments | ✅ Templates / Embedded views | ✅ Widgets | 🟢 v1 (Phase 2) |
| Component library (built-in) | ✅ (large) | ✅ (large) | 🟢 v1 complete — 25 components shipped |
| Custom component plugins | ✅ Module SDK | ✅ | 🟢 v1 (Phase 4 SDK) |
| Embedded views / containers | ✅ | ✅ | 🟢 v1 |
| Multi-monitor / multi-window | ✅ Vision | ✅ | 🟡 post-1.0 |
| Localization (multi-language) | ✅ | ✅ | 🟡 post-1.0 |
| Right-to-left support | ✅ | ❔ | 🟡 post-1.0 |
| Animations / transitions | ✅ | ✅ | 🟢 v1 (basic) |
| SVG / vector graphics | ✅ | ✅ | 🟢 v1 |
| Custom CSS injection | ✅ | ❔ | 🟢 v1 |

## 4. Alarms

| Feature | Ignition | Optix | OpenWebHMI |
|---|:-:|:-:|---|
| Tag-level alarm definitions | ✅ | ✅ | 🟢 v1 (Phase 3) |
| State machine (active / acked / cleared) | ✅ | ✅ | 🟢 v1 target. A normalized latch clears on acknowledgment even if updates stop. Invalid feedback holds the alarm until a good reading. |
| Priority / severity | ✅ | ✅ | 🟢 v1 |
| Alarm journal (history) | ✅ | ✅ | 🟢 v1 |
| AlarmTable / live alarm view | ✅ | ✅ | 🟢 v1 |
| Acknowledgement with note | ✅ | ✅ | 🟢 v1 target. [Durable occurrence IDs](architecture.md#alarm-journal-migration-and-recovery) separate recurring trips. Windows simulator checks covered restart and competing operators. |
| Alarm shelving | ✅ | ✅ | 🟡 post-1.0 |
| Pipeline notifications (email) | ✅ | ✅ | 🟡 post-1.0 |
| Pipeline notifications (SMS, voice) | ✅ (Voice module) | ❔ | 🔵 maybe |
| On-call schedules / escalation | ✅ | ❔ | 🟡 post-1.0 |
| Alarm rosters | ✅ | ❔ | 🟡 post-1.0 |
| Alarm associated data | ✅ | ✅ | 🟢 v1 |

## 5. History / trending

| Feature | Ignition | Optix | OpenWebHMI |
|---|:-:|:-:|---|
| Tag historian (configurable per-tag) | ✅ | ✅ | 🟢 v1 (Phase 3, SQLite) |
| Multiple history providers / splitter | ✅ | ❔ | 🟡 post-1.0 |
| Live + historical trend chart | ✅ Easy Chart | ✅ | 🟢 v1 |
| Multi-pen trends | ✅ | ✅ | 🟢 v1 |
| Trend zoom / pan / cursor | ✅ | ✅ | 🟢 v1 |
| Aggregations (avg, min, max, etc.) | ✅ | ✅ | 🟢 v1 |
| Continuous downsampling tables | ✅ | ❔ | 🟡 post-1.0 |
| Pluggable backend (Timescale, Influx) | ➕ | ❔ | 🟡 post-1.0 |
| History export (CSV, Parquet) | ✅ | ❔ | 🟡 post-1.0 |

## 6. Scripting

| Feature | Ignition | Optix | OpenWebHMI |
|---|:-:|:-:|---|
| Embedded scripting language | ✅ Jython 2.7.4 | ✅ C#/.NET NetLogic | 🟢 v1 — **CPython 3.11+** worker subprocesses |
| Gateway-scope scripts | ✅ | ✅ | 🟢 v1 |
| Client / view-scope scripts | ✅ | ✅ | 🟡 post-1.0 Python view hooks; v1 bindings/actions and gateway jobs |
| Tag-change event handlers | ✅ | ✅ | 🟢 v1 |
| Timer-based scripts | ✅ | ✅ | 🟢 v1 target (CL), currently inactive |
| Alarm-event scripts | ✅ | ✅ | 🟢 v1 target (CL), currently inactive |
| Component-event scripts (button click etc.) | ✅ | ✅ | 🟢 v1 target for explicit authorized jobs (EB). Direct click triggers inactive. |
| Project-shared library / functions | ✅ | ✅ | 🟢 v1 |
| `system.*` standard library | ✅ extensive | ✅ extensive | 🟢 v1 target — supported tag/alarm/util surface (CL); DB/HTTP deferred |
| Script editor with syntax + autocomplete | ✅ | ✅ | Existing Monaco support. Prioritize typed examples for external editors. |
| Script debugger | ✅ | ✅ | 🟡 post-1.0 |
| Scripts in worker subprocesses (crash-isolated) | ❌ in-process Jython | ❔ | 🟢 v1 — **explicit design choice** |
| Script package manager | ❌ | ❔ | 🟢 v1 target — explicit managed environment preparation (EC), implementation pending |

## 7. Database / data

| Feature | Ignition | Optix | OpenWebHMI |
|---|:-:|:-:|---|
| Connection pool to external DB (Postgres, MySQL, MSSQL) | ✅ | ✅ | 🟡 post-1.0 |
| Named queries (parameterized SQL bindings) | ✅ | ❔ | 🟡 post-1.0 |
| Transaction groups (DB ↔ tag bidirectional sync) | ✅ | ❔ | 🔵 maybe |
| `system.db.query` from scripts | ✅ | ✅ | 🟡 post-1.0 — named project-owned local DB (EE); no unrestricted internal gateway DB |

## 8. Security

| Feature | Ignition | Optix | OpenWebHMI |
|---|:-:|:-:|---|
| Username / password (built-in users) | ✅ | ✅ | 🟢 v1 (Phase 3, bcrypt + JWT) |
| Roles / role-based ACLs | ✅ | ✅ | 🟢 v1 |
| Per-view ACLs | ✅ | ✅ | 🟢 v1 |
| Per-tag ACLs (write authorization) | ✅ | ✅ | 🟡 post-1.0 |
| Active Directory / LDAP | ✅ | ✅ | 🟡 post-1.0 |
| OIDC / SSO | ✅ | ❔ | 🟡 post-1.0 |
| SAML | ✅ | ❔ | 🔵 maybe |
| 2FA / MFA | ✅ | ❔ | 🟡 post-1.0 |
| TLS for all wire traffic | ✅ | ✅ | 🟢 v1 (rustls) |
| Audit log (who did what, when) | ✅ | ✅ | 🟢 v1 (Phase 4) |
| Audit log export | ✅ | ❔ | 🟡 post-1.0 |
| Per-project user isolation | ✅ | ❔ | 🟡 post-1.0 |

The [open authoring plan](planning/agent-authoring.md) adds v1 commitments for
portable text projects, offline CLI/schema validation and conflict-aware external
agent editing. These are planned capabilities, not shipped support.

## 9. Engineering workflow

[Editor and CLI walkthrough](engineering.md) · [Current Python API](../crates/scripting/README.md) · [Release priorities](roadmap.md#engineering-priorities)

| Feature | Ignition | Optix | OpenWebHMI |
|---|:-:|:-:|---|
| Cross-platform (Win + Mac + Linux) | ✅ Win/Mac/Linux | Win + Linux runtime, Win-only Studio | 🟢 v1 — Linux + macOS + Windows; release validation tracked in the hardening board |
| Visual canvas | ✅ | ✅ | 🔵 deferred |
| Project resources tree | ✅ | ✅ | 🟢 v1 |
| Tag browser (live PLC browse) | ✅ | ✅ | 🟢 v1 (Phase 1) |
| Built-in script editor | ✅ | ✅ | Existing editor maintained. Expansion deferred. |
| External agent-assisted HMI/SCADA authoring | ❔ | ❔ | 🟢 v1 planned — layouts, bindings, controls, alarms, trends and scripts through shared catalogs, validation and rendered preview; [acceptance scenario](planning/agent-authoring.md#pump-screen-acceptance-scenario). Optional MCP adapter deferred. |
| Multi-developer concurrent editing | ✅ (locking) | ❔ | 🟢 v1 conflict detection for visual/external edits; live collaborative co-editing post-1.0 |
| Undo/redo | ✅ | ✅ | 🔵 graphical editing enhancements deferred |
| Project diff / version control friendly | partial | partial | 🟢 v1 planned — portable text source, stable IDs and deterministic formatting; clean-checkout proof pending |
| Team project repositories / external Git workflow | ❔ | ❔ | 🟢 v1 planned — local application repos, optional GitHub branches/review, offline validation and two-developer conflict fixture; [team contract](planning/project-engineering.md#team-repositories-and-agent-friendly-collaboration) |
| Built-in git integration | ❌ | ❔ | 🔵 maybe — external Git tooling supports the planned team workflow without a built-in client |
| Live preview (test in designer) | ✅ | ✅ | 🟢 v1 (Phase 2) |
| Hot reload to running clients | ✅ | ✅ | 🟢 v1 on explicit published revision; source edits refresh draft preview only |
| Property bindings UI | ✅ | ✅ | 🟢 v1 |

## 10. Gateway / runtime

| Feature | Ignition | Optix | OpenWebHMI |
|---|:-:|:-:|---|
| Runs on Win / Mac / Linux | ✅ | ✅ | 🟢 v1 |
| Runs in Docker | ✅ | ✅ | 🟢 v1 |
| Single-binary deployment | ❌ (JVM bundle) | ❌ | 🟢 v1 — single Rust binary + SQLite |
| Backup / restore | ✅ Gateway Backup | ✅ | 🟢 v1 target. Project archive round trip tested. Clean-host restoration of identity, journal and history remains open. |
| Project export / import | ✅ | ✅ | 🟢 v1 (`.owhmi` archive) |
| Multiple isolated projects | ✅ | ❔ | 🟡 post-1.0 |
| Redundant / failover gateway | ✅ Standard+ | ✅ | 🟡 post-1.0 |
| Gateway network (gateway-to-gateway) | ✅ | ❔ | 🟡 post-1.0 |
| Modules / extension hot-load | ✅ Module SDK | ✅ | 🟡 post-1.0 (v1 ships compiled-in plugins) |
| Resource quotas (per-project CPU/mem) | ❔ | ❔ | 🟡 post-1.0 |

## 11. Reporting

| Feature | Ignition | Optix | OpenWebHMI |
|---|:-:|:-:|---|
| Visual report designer | ✅ Reporting module | ✅ | 🟡 post-1.0 |
| Scheduled report generation | ✅ | ✅ | 🟡 post-1.0 |
| Report distribution (email, file, printer) | ✅ | ✅ | 🟡 post-1.0 |
| Scripted report (Python → PDF/CSV) | ✅ | ❔ | 🟢 v1 (Phase 4, basic) |
| Tag-history-based reports | ✅ | ✅ | 🟡 post-1.0 |

## 12. MES / Industry 4.0

Post-1.0 manufacturing direction is governed by
[`planning/manufacturing-platform.md`](planning/manufacturing-platform.md).
The statuses below do not add anything to the v1.0 scope contract. `post-1.0`
means planned only where the linked plan gives it a prerequisite-backed horizon;
`maybe` remains exploratory or community-led.

| Feature | Ignition | Optix | OpenWebHMI |
|---|:-:|:-:|---|
| Equipment hierarchy | ➕ Sepasoft | ✅ (Information Model) | 🟡 post-1.0 foundation (optional project artifact) |
| Production monitoring / machine state | ➕ Sepasoft | ❔ | 🟡 post-1.0 manufacturing module |
| Downtime / loss classification | ➕ Sepasoft | ❔ | 🟡 post-1.0 after production facts and policies |
| Fault analytics (Pareto, duration, MTBF/MTTR) | ➕ Sepasoft | ❔ | 🟡 post-1.0; extends alarm/fact infrastructure |
| Recipe management | ➕ Sepasoft | ✅ | 🟡 post-1.0 after command and module-storage contracts |
| OEE calculation | ➕ Sepasoft | ❔ | 🟡 post-1.0 after production, downtime, targets, boundaries, and quality |
| Part/process data | ➕ Sepasoft | ❔ | 🔵 exploratory after manufacturing fact storage |
| Track and Trace | ➕ Sepasoft | ❔ | 🔵 deferred until part identity and operation events exist |
| SPC (Statistical Process Control) | ➕ Sepasoft | ❔ | 🔵 exploratory; requires validated statistical definitions |
| Batch execution (ISA-88) | ➕ Sepasoft | ❔ | 🟡 post-1.0 |
| Maintenance / PM | ➕ Sepasoft | ❔ | 🔵 planned candidate after module storage |
| Predictive maintenance hooks | ❔ | ❔ | 🔵 exploratory; transparent statistics before ML |
| Energy monitoring | ❔ | ❔ | 🔵 exploratory optional module |
| Andon / team calls | ➕ Sepasoft | ❔ | 🔵 deferred until equipment/workflow identity is stable |
| Sequential Function Charts (SFC) | ✅ | ❔ | 🔵 maybe |

## 13. Specialized / niche

| Feature | Ignition | Optix | OpenWebHMI |
|---|:-:|:-:|---|
| WebDev (custom HTTP endpoints / REST API) | ✅ WebDev module | ❔ | 🟡 post-1.0 |
| Voice notification module | ✅ | ❔ | 🔵 maybe |
| GIS / map integration | ❌ | ❔ | 🔵 maybe |
| Cloud-managed gateway service | ✅ Cloud Edition | ❔ | 🔵 maybe (Year 2+) |
| Edge gateway / lightweight runtime | ✅ Edge | ✅ | 🟡 post-1.0 |
| Safety-rated functions (SIL) | ❌ | ❌ | ⚪ not planned |
| Hard real-time control | ❌ | ❌ | ⚪ not planned (we are supervisory) |

## 14. Licensing / openness

| Feature | Ignition | Optix | OpenWebHMI |
|---|:-:|:-:|---|
| Open source | ❌ (closed source, free unlimited dev) | ❌ (closed source, free dev) | 🟢 v1 — **AGPL core / MPL protocols** |
| Source-available components | partial | partial | 🟢 v1 — entire stack |
| Free runtime license | ❌ (per-server license) | ➕ tiered | 🟢 v1 — runtime is free |
| Community-publishable plugins | ✅ Exchange | ✅ | 🟢 v1 (Phase 4 SDK) |

---

## 15. Where we are deliberately *different*

We are not trying to be a 1:1 Ignition clone. Some explicit divergences:

| Area | Ignition / Optix | OpenWebHMI choice | Why |
|---|---|---|---|
| Scripting language | Jython 2.7 (Ignition) / C# (Optix) | **CPython 3.11+** | Modern Python, real ecosystem (numpy, pandas), no language EOL exposure. |
| Script isolation | In-process | **Worker subprocesses** | Survives script crashes; sidesteps GIL contention. |
| Project file format | Proprietary blob | **Versioned JSON, TOML, Python and assets** | Diff-friendly; works with any VCS. |
| Engineering | Java desktop app | Source and CLI with browser preview | Desktop packaging deferred. |
| Runtime install | JVM bundle / .NET | **Single Rust binary + SQLite** | Zero-dependency deploy. |
| Module distribution | Custom format | **crates.io / npm / PyPI** | No custom registry to maintain. |
| Pricing | Per-server license | **Free, open source; AGPL core / MPL protocols** | No activation or per-server fee; commercial use remains permitted under the applicable licenses. |

---

## 16. How this matrix evolves

When a feature row's status changes (🟡 → 🟢, 🔵 → 🟡, etc.), update this file in the same PR that ships the change, and add a one-line entry to `wiki/log.md`. New feature rows are added when planning a new phase or accepting a community proposal — never silently.

Engineering workflow details and implementation owners are tracked in the
[project engineering plan](planning/project-engineering.md). Python jobs, environment
preparation and target-aware deployment are commitments pending EB/EC/ED validation;
ML and automatic remote machine provisioning are not v1 capabilities.
