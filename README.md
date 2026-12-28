<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="brand/openwebhmi-mark-white.svg">
    <img src="brand/openwebhmi-mark-blue.svg" alt="OpenWebHMI" width="96" />
  </picture>
</p>

<h1 align="center">OpenWebHMI</h1>

<p align="center">
  <strong>Describe your machine. Generate your HMI. Own your project.</strong><br />
  An open-source, agent-first HMI/SCADA platform for industrial systems.<br />
  Five v1 drivers: <strong>Rockwell EtherNet/IP</strong>, <strong>OPC UA</strong>, <strong>Modbus TCP/RTU</strong>, <strong>MQTT</strong> (incl. Sparkplug B), and <strong>Beckhoff TwinCAT (ADS)</strong>. AGPL core, MPL protocol packages.
</p>

<p align="center">
  <a href="./LICENSE-POLICY.md"><img alt="License: AGPL-3.0-only core and MPL-2.0 protocols" src="https://img.shields.io/badge/License-AGPL--3.0%20core%20%7C%20MPL--2.0%20protocols-blue.svg"></a>
  <a href="./docs/roadmap.md"><img alt="Status: pre-alpha" src="https://img.shields.io/badge/Status-pre--alpha-red.svg"></a>
</p>

---

## Start with the operator’s requirements

[Generate and test a pumping station](docs/pump-station.md) from editable JSON on Linux. The offline workflow captures browser evidence, produces a Python daily report and rehearses revision rollback without a controller.

Describe the equipment, signals, operating limits and what a successful test looks like. Use a coding agent or edit a structured brief by hand. [Follow the editor and CLI walkthrough](docs/engineering.md) to generate, test and maintain a candidate. You own the files and choose when to deploy.

1. **Run a working example.** [Copy a starter prompt](https://openwebhmi.com/#agent-prompts) for Cell 1 (EtherNet/IP), North Loop (OPC UA), PackML Carton Cell (TwinCAT ADS) or Orbit 03 (CODESYS and OPC UA). All four previews run offline without a PLC.
2. **Adapt it to your application.** [Copy the requirements template](docs/requirements.md), choose a [Light theme](https://openwebhmi.com/#palettes) and adapt the source in your editor or with the matching prompt.
3. **Generate and review.** Try the [experimental station generator](docs/agent-projects.md), inspect the simulation in Designer and check the results against your brief. Follow the kit’s deployment guide only after engineering review.

> Use the Sky theme in my inspection project. Show shift yield next to the last 35 inspections. Preserve tag IDs and permissions. Run locally with simulated parts and show me a screenshot and test results. Leave the PLC offline.

## What this is

OpenWebHMI is an **open-source alternative to Inductive Automation Ignition** (with Rockwell FactoryTalk Optix as a secondary reference). Self-hosted, with a browser runtime and source-based engineering tools. Built for plant-floor SCADA and HMI on **small and mid-size industrial systems**.

A single **Rust gateway** owns the project, the tags, the drivers, the historian, the alarm engine, the scripting host, and authentication. Browser clients connect for operation and inspection. Plant-floor connectivity ships **five v1 drivers** spanning the dominant protocol families: Rockwell EtherNet/IP (CompactLogix, ControlLogix) via the [`rust-ethernet-ip`](https://github.com/sergiogallegos/rust-ethernet-ip) crate, OPC UA for vendor-neutral integration (Siemens, Schneider, Yokogawa, and many others expose OPC UA endpoints natively), Modbus TCP/RTU for serial and TCP devices, MQTT with Sparkplug B for IIoT broker patterns, and **Beckhoff TwinCAT via ADS** for symbol-based PLC, NC, and I/O access.

### v1.0 target scope

The [authoring plan](docs/planning/agent-authoring.md) targets a shared, versioned project for coding agents and manual editing. The [current Designer](docs/graphics-catalog.md) supports preview and form-based edits. For existing script-free projects, [review and stage screen text](docs/screen-revisions.md) with the CLI and resolve simultaneous edits in Designer. An administrator controls publication. Full project round trips and deployment remain in development. No AI provider is required.

The [capability review](output/OpenWebHMI_Capability_Review.md) maps 64 requirements to project evidence. The [engineering board](docs/agents/board.md) tracks live tag synchronization, quality and alarm recovery.

- **Single gateway** per deployment (no clustering / federation).
- **Target: ≤ 50,000 live tags** under one gateway on the defined Medium workload; capacity is not yet validated.
- **Target: ≤ 50 concurrent runtime clients** per gateway with bounded subscriptions.
- **30 days of selected process history**, with separate low-resource Edge and Medium workload targets; see the [engine and capacity plan](docs/planning/engine-and-capacity.md).
- **Reusable Rust engine:** planned public library consumed by the gateway and independent applications; extraction remains in development.
- **Five drivers shipped**: Rockwell EtherNet/IP, OPC UA, Modbus TCP/RTU, MQTT (incl. Sparkplug B), Beckhoff TwinCAT (ADS).
  See [gateway routing and simulator coverage](docs/gateway-drivers.md). Hardware commissioning starts with Rockwell, followed by OPC UA.
- **13 project palettes** include [Process](docs/process-display.md) for neutral displays with labeled alarms.
- **Web-only runtime** (browser); Tauri desktop runtime is post-1.0.
- **Linux + macOS + Windows** for the gateway, CLI and browser tools. Raspberry Pi 4 / 5 edge deployment is documented in [`docs/deployment/raspberry-pi.md`](docs/deployment/raspberry-pi.md).

These bounds are *the* design constraint. If anything in this repo implies bigger numbers, it's wrong and should be fixed. Larger deployments are a year-2+ conversation, not a v1.0 promise.

> **Status: pre-alpha.** The architecture, roadmap, and feature scope are committed. Code is being written. Don't deploy this anywhere that matters yet.

## Try offline HMI generation

Start with the [structured requirements example](examples/authoring/assembly.requirements.json). Run the following from the repository root with Rust installed. Use a fresh destination for each build.

```sh
cargo build --locked -p openwebhmi-cli
target/debug/owhmi project plan --requirements examples/authoring/assembly.requirements.json
target/debug/owhmi project init target/my-cell --requirements examples/authoring/assembly.requirements.json
target/debug/owhmi project validate target/my-cell
target/debug/owhmi project preview target/my-cell > target/my-cell.preview.json
```

The plan lists seven pages, eight simulated device signals, seven unmapped devices and two pending operator checks. It never contacts a PLC. See the [requirements workflow](docs/requirements.md#generate-from-a-structured-brief) for the contract and a prompt to adapt the example.

The [experimental agent guide](docs/agent-projects.md) includes a copyable prompt and a two-station project. Generate the files with the Rust CLI and open the snapshot in Designer under **Preview project**. The seven-page sample includes Auto and Manual controls, expandable simulation faceplates, production yield, alarm history, I/O feedback and maintenance counts. This prototype supports local simulation only. [Edit an existing machine and review the changes](docs/agent-edits.md) without overwriting the original. [Transfer a package and rehearse offline rollback](docs/offline-packages.md).

## Graphics and project branding

Use the [OpenWebHMI Design System v1.0](docs/design/README.md) for Compact station screens. The [agent brief](docs/design/AGENTS.md) and [worked example](docs/design/station-example.md) cover bindings, command behavior and acceptance checks. Run `python scripts/check_station_design.py` to check the shared measurements and colors.

Open **Graphics catalog** in Designer to search components by operator goal. Use **New machine** to preview project palettes and add an approved logo. See the [agent workflow and contribution guide](docs/graphics-catalog.md) and [project palettes](docs/theme-editor.md).

## Try the demos

For a local Windows x64 evaluation, see [portable startup](docs/deployment/portable-windows.md).
For optional gateway health checks, Prometheus metrics and JSON logging, see [gateway observability](docs/architecture.md#gateway-observability).
For authenticated diagnostic reports, offline tag impact and a reproducible stale binding, see [maintenance with the CLI](docs/diagnostic-replay.md).
For a custom TSX component shared by Designer and Runtime, try the [PressureBadge example and package](docs/component-authoring.md).
The [build instructions](docs/planning/first-run-and-drivers.md#build-the-windows-evaluation-kit)
produce an authenticated gateway, a live simulation monitor and the separate browser-only
Automated Cell 1 demo. Clean-machine qualification is pending.

All four browser simulations run without a PLC or account. Each ZIP includes an offline `index.html` and a separate gateway setup in `DEPLOY.md`.

| Automated Cell 1 · Machine HMI | North Loop · Process SCADA |
| --- | --- |
| [![Automated Cell 1 inspection overview](apps/website/public/screenshots/automated-cell-1-overview.png)](https://openwebhmi.com/play/) | [![North Loop chilled water and rack cooling circuits](apps/website/public/screenshots/cooling-plant-overview.png)](https://openwebhmi.com/cooling/) |
| Inspect a part, switch to Manual and recover from a simulated outfeed jam. | Select a temperature on the schematic, simulate high supply and compare the five-minute trend with Events. |
| [Run Cell 1](https://openwebhmi.com/play/) · [Download ZIP](https://openwebhmi.com/OpenWebHMI-demo.zip) · [Station guide](examples/projects/cell1-station/DEPLOY.md) · [Feedback](https://github.com/sergiogallegos/OpenWebHMI/issues/new?template=cell-feedback.yml) | [Run North Loop](https://openwebhmi.com/cooling/) · [Download ZIP](https://openwebhmi.com/downloads/cooling-plant.zip) · [OPC UA guide](examples/projects/cooling-plant/README.md) · [Feedback](https://github.com/sergiogallegos/OpenWebHMI/issues/new?template=cell-feedback.yml) |

### PackML Carton Cell · Packaging HMI

[![PackML packaging overview with a carton moving through five stations](apps/website/public/screenshots/packml-overview.png)](https://openwebhmi.com/packml/)

Follow a carton from blank feed through seal inspection to discharge. Compare a good carton with a missing seal in the browser, then follow the read-only ADS setup for a local TwinCAT simulation. The kit adapts [Sergio Gallegos’s Carton Cell](https://github.com/sergiogallegos/demo-twincat).

[Run PackML](https://openwebhmi.com/packml/) · [Download ZIP](https://openwebhmi.com/downloads/packml-ads.zip) · [ADS setup and tests](examples/projects/packml-ads/README.md) · [See the sequence](apps/website/public/screenshots/packml-sequence.png)

### Orbit 03 · Virtual CNC mill

[![Orbit 03 toolpath and virtual axes](apps/website/public/screenshots/cnc-orbit.png)](https://openwebhmi.com/cnc/)

Inspect the cut at N30, jog three virtual axes or enter a move on the MDI keypad. The [CODESYS setup guide](examples/projects/cnc-opcua/README.md) includes a project builder and a separate OPC UA loopback test. A [local Control Win test](apps/website/public/screenshots/cnc-codesys.png) verified seven read-only signals through the gateway. The cycle runs without servos.

[Run Orbit](https://openwebhmi.com/cnc/) · [Download ZIP](https://openwebhmi.com/downloads/cnc-opcua.zip)

### Gateway projects

| Project | Protocol and controller project | Local check |
| --- | --- | --- |
| [Cell 1 · Station 01](examples/projects/cell1-station/README.md) | EtherNet/IP · `Cell1_Station.ACD` | Read 67 signals at assembly step 04, open Production and export saved parts. |
| [North Loop cooling plant](examples/projects/cooling-plant/README.md) | OPC UA · `NorthLoop.ACD` | Monitor 13 read-only signals as the simulator raises and clears a high supply temperature alarm. |
| [PackML Carton Cell](examples/projects/packml-ads/README.md) | TwinCAT ADS · `CartonCell.sln` | Compare PackML state and production counts with the local PLC simulation. |
| [Orbit 03](examples/projects/cnc-opcua/README.md) | OPC UA · CODESYS Structured Text | Check seven signals and confirm stale values disappear on source loss. |
| [Original Cell 1 bench](examples/projects/cell1/README.md) | EtherNet/IP · `Cell1.ACD` | Check the separate 59-signal snapshot in `rockwell/`. |
| [Cell 1 OPC UA](examples/projects/cell1-opcua/README.md) | OPC UA · `Cell1_OPCUA.ACD` | Check the 53-signal mapping offline in `opcua/`. |

Both Station 01 and North Loop ran on an isolated CompactLogix 5069-L330ERM/A v37.11 with simulated equipment. Station 01 verified command feedback and part recording. North Loop verified encrypted read-only measurements and alarm recovery.

The two CompactLogix kits include L5X source for the controller projects. Keep each project with its matching signal map. Use a private copy of the matching ACD on an approved isolated bench only. A download replaces the running controller project.

### Try Automated Cell 1

After installing workspace dependencies, run `pnpm --dir apps/runtime-web demo:cell` for the [offline machine HMI](examples/projects/automated-cell-1/README.md). Stop → Manual → Single cycle advances one part. The local source demo adds a Configuration tab for [Rockwell profile setup and monitoring](docs/rockwell-cell.md).

[Machine profiles and Rockwell walkthrough](docs/machine-profiles.md) ·
[Product brochure (PDF)](apps/website/public/OpenWebHMI-brochure.pdf) ·
[Agent adaptation guide](examples/projects/automated-cell-1/AGENTS.md)

The [demo ZIP](https://openwebhmi.com/OpenWebHMI-demo.zip) pairs the offline inspection example with a separate [Cell 1 assembly bench kit](examples/projects/cell1/README.md). Use the [one-prompt setup](examples/projects/cell1/AGENTS.md) to start on loopback. The isolated 5069-L330ERM/A demo passed 59 signals, six commands and three cable recoveries using rust-ethernet-ip 1.2.1. The separate [OPC UA kit](examples/projects/cell1-opcua/README.md) passed 53 read-only signals and automatic recovery from two simulated faults on the same PLC over a signed, encrypted connection. All 53 signals recovered after three cable pulls. Loss detection took 24–30 seconds. The PLC clock was corrected and checked against laptop UTC. The 24-hour hardware gate remains open.

For agent-driven PLC mapping, start with the [Rockwell agent runbook](docs/rockwell-cell.md) and [18-tag interface contract](examples/projects/automated-cell-1/rockwell-tags.csv). [Compare saved Logix tags offline](docs/logix-inventory.md) with an optional local MCP server or the synthetic inventory.

## Why another one

Industrial automation has been locked behind closed source and per-server licenses for decades. Tools like Ignition and Optix are excellent — and tens of thousands of dollars per gateway. There is no equivalent open-source platform with comparable reach: most open-source HMIs are either toy-scale, abandoned, or single-language stacks that don't address the SCADA + HMI surface.

OpenWebHMI's goal is a credible open-source platform a small or mid-size plant could actually run. AI-assisted development makes the timeline plausible in a way it wasn't five years ago.

## Stack

- **Gateway**: Rust + Tokio (single binary, embedded SQLite)
- **Drivers**: Rust, in-process plugin model. Five v1 drivers: Rockwell EtherNet/IP (via `rust-ethernet-ip`), OPC UA (via `async-opcua`), Modbus TCP/RTU (via `tokio-modbus`), MQTT incl. Sparkplug B (via `rumqttc` + `prost`), and Beckhoff TwinCAT ADS (via `ads`).
- **Engineering** — versioned project files and the Rust CLI, with React and TypeScript for browser preview, inspection and existing form edits
- **Open authoring target**: shared text projects for visual editing, terminal tools and external agents, with offline validation and explicit publishing. [Plan and implementation tasks](docs/planning/agent-authoring.md). The [offline prototype](docs/agent-projects.md) covers generated simulation projects.
- **HMI runtime**: React + TypeScript in the browser
- **[Python extensions](crates/scripting/README.md)** — optional CPython 3.11+ workers for tag-change handlers. Managed environments and general report jobs are planned.
- **Wire protocol**: JSON over WebSocket (single duplex stream per client)
- **Persistence**: SQLite for v1 (project store, historian, auth); pluggable backends post-1.0

Three languages total — Rust, TypeScript, Python. Deliberately *not* five.

### Stack at a glance vs the incumbents

| Layer | Ignition | FactoryTalk Optix | **OpenWebHMI** |
|---|---|---|---|
| Agent-assisted engineering | [Ignition 2027 Catalyst](https://docs.inductiveautomation.com/docs/2027/ignition-modules/catalyst) integrates models and agent tools | [FactoryTalk Conductor](https://www.rockwellautomation.com/en-se/company/news/press-releases/Rockwell-Automation-Introduces-FactoryTalk-Conductor-an-AI-Native-Orchestration-Platform-for-Industrial-Automation.html) integration announced | **Bring your agent and requirements.** Generate and edit an offline station project, inspect tag proposals and review deployment separately. |
| Core / runtime | Java 17 / JVM | C++/Qt native platform + C#/.NET NetLogic[^optix-stack] | **Rust** |
| Designer | Java/Swing | C++/Qt + web technology; C#/.NET authoring[^optix-stack] | **Code editor and CLI with browser inspection** |
| Web HMI | Perspective — React/TypeScript over Java | Web Presentation Engine — HTML5/browser | **React + TypeScript** |
| Scripting | Jython 2.7.4 — Python 2.7 language level | C#/.NET NetLogic | **CPython 3.11+** in worker subprocesses |
| Open source? | Proprietary | Proprietary | **AGPL core / MPL protocols** |

OpenWebHMI has no per-server license fee. Your coding agent, engineering tools and PLC runtime may have separate costs.

[^optix-stack]: Optix is closed source. C++/Qt is supported by [Rockwell's native-runtime documentation](https://www.rockwellautomation.com/en-se/docs/factorytalk-optix/1-4-4/contents-ditamap/creating-projects/object-and-variable-reference/ftoptix-nativeui/datatypes/textrendertypeenum.html) and [current ASEM/Rockwell engineering roles](https://rockwellautomation.wd1.myworkdayjobs.com/en-US/External_Rockwell_Automation/job/Software-Engineer--C----Qt-_R26-1796); [C#/.NET NetLogic](https://www.rockwellautomation.com/en-us/docs/factorytalk-optix/1-5-7/contents-ditamap/extending-projects/netlogic.html) is publicly documented. The exact designer/runtime implementation boundary is not public.

OpenWebHMI assigns one clear responsibility to each language: Rust owns the always-on gateway and protocol boundary, TypeScript owns shared browser inspection and runtime rendering, and CPython workers run optional project scripts. The AGPL product core and MPL protocol packages keep the system auditable, self-hostable, air-gap friendly, and extensible without a proprietary module or per-server licensing gate. This is not an argument that Java or C# are incapable; it is a deliberate alignment between each subsystem and the ecosystem best suited to it. Full reasoning: [`docs/stack-rationale.md`](docs/stack-rationale.md).

## Quick reference

| Document | What it covers |
|---|---|
| [`docs/architecture.md`](docs/architecture.md) | System topology, every component, data flows, failure modes, security boundaries |
| [`docs/roadmap.md`](docs/roadmap.md) | Phase 0 → 1.0 plan with concrete exit criteria per phase |
| [`docs/feature-matrix.md`](docs/feature-matrix.md) | Side-by-side feature catalog vs Ignition and Optix; v1 / post-1.0 / not-planned markers |
| [`docs/planning/manufacturing-platform.md`](docs/planning/manufacturing-platform.md) | Authoritative post-1.0 manufacturing capability, architecture, dependency, and sequencing plan |
| [`docs/planning/manufacturing-demo.md`](docs/planning/manufacturing-demo.md) | Built-in starter/template and deterministic manufacturing demo plan |
| [`docs/stack-rationale.md`](docs/stack-rationale.md) | Why **Rust + Python + TypeScript** vs Ignition's Java/Jython or Optix's C++/Qt/C# stack — and why the Python side unlocks AI/ML and predictive maintenance natively |
| [`docs/scale-estimates.md`](docs/scale-estimates.md) | Expected LOC per component for v1.0 (target floor: **2M+**), with the actual count tracked over time |
| [`docs/contributing.md`](docs/contributing.md) | How to add drivers, components, scripts; PR workflow; local dev setup |
| [`AGENTS.md`](AGENTS.md) | Codebase-wide code, test, and dependency rules for any agent (Codex, Claude Code) — auto-loaded |
| [`VISION.md`](VISION.md) | What OpenWebHMI is, non-goals, and what we won't merge |
| [`wiki/AGENTS.md`](wiki/AGENTS.md) | Engineering-wiki governance — layered docs, source authority, page format |
| [`docs/agents/`](docs/agents/) | Cross-LLM collaboration protocol — Claude designs/reviews, Codex develops/debugs, all hand-offs durable in markdown |
| [`wiki/`](wiki/) | Synthesized engineering knowledge — vendor quirks, validation results, decision rationale |
| [`apps/website/`](apps/website/) | Public marketing + docs site (Astro). Hosted at [`openwebhmi.com`](https://openwebhmi.com) (DNS via Cloudflare) |

## Roadmap headline

- **Phase 0** — Foundations: gateway boots, simulated tags flow to a browser. *(~1 month)*
- **Phase 1** — Vertical slice: Rockwell driver wired end-to-end and validated against an EtherNet/IP simulator. See the [subsequent hardware demo results](examples/projects/cell1/README.md#physical-bench-results). *(~2 months)*
- **Phase 2** — Shared components, browser preview and the existing form editor.
- **Phase 3** — Core SCADA: alarms, historian + trends, auth + roles, Python scripting. *(~3 months)*
- **Phase 4** — 1.0: four new drivers (OPC UA, Modbus TCP/RTU, MQTT/Sparkplug B, Beckhoff ADS) alongside Rockwell, plugin SDK, 25 components, real-hardware validation gate, public release. *(~3 months)*
- **Phase 5+** — modular manufacturing foundation and optional modules, redundancy, responsive runtime, and more drivers. Manufacturing sequencing is detailed in [`docs/planning/manufacturing-platform.md`](docs/planning/manufacturing-platform.md).

See [current engineering priorities](docs/roadmap.md#engineering-priorities) for release gates and deferred IDE work.

## Targeted parity (highlights)

What OpenWebHMI 1.0 aims to ship that Ignition users would recognize:

- Tag providers, OPC tags, memory tags, expression tags, UDTs
- Source-based engineering with CLI validation, browser inspection and reviewable revisions
- Web HMI runtime with live tag binding, project themes, navigation. See [`docs/theme-editor.md`](docs/theme-editor.md).
- Raspberry Pi 4 / 5 gateway deployment guide with systemd unit and cross-compile notes. See [`docs/deployment/raspberry-pi.md`](docs/deployment/raspberry-pi.md).
- Single-widget export/import for moving configured components between projects. See [`docs/widget-export-import.md`](docs/widget-export-import.md).
- Opt-in Material Design demo widget pack. See [`docs/widget-packs.md`](docs/widget-packs.md).
- Alarm engine with state machine, journal, ack workflow
- Tag historian with trend rendering, aggregations, and a 281 TB SQLite file-format ceiling. See [`docs/historian.md`](docs/historian.md).
- CPython tag handlers, typed API guidance, reproducible environments and bounded reporting jobs
- Role-based auth, per-view ACLs, TLS
- Project export / import as a portable archive
- Plugin SDK for community drivers and components

What we explicitly *don't* try to be:

- A hard-real-time control platform.
- A safety-rated (IEC 61508 / SIL) system.
- A replacement for vendor-specific PLC engineering tooling.
- An MES platform — recipes, OEE, batch, and traceability are post-1.0 (year-2+) and explicitly out of scope for the headline. Planning notes only in [`docs/roadmap.md`](docs/roadmap.md) Phase 5+.
- Loads above the defined 50K-tag / 50-client Medium workload or multi-gateway deployments in v1.

## Building

> **Pre-Phase-0:** the Cargo workspace is currently empty (`members = []` in `Cargo.toml`), so `cargo build --workspace` and `cargo test --workspace` exit with "virtual workspace has no members" — that's expected. The full setup below becomes runnable once the first Phase 0 crate lands. `cargo metadata` and `pnpm install` work today.

```bash
git clone https://github.com/sergiogallegos/OpenWebHMI.git
cd OpenWebHMI
pnpm install
cargo build --workspace   # runnable from Phase 0 onwards
```

See [`docs/contributing.md`](docs/contributing.md) for the full local-dev runbook.

## Contributing

Contributions are welcome and expected — the project is structured around community-built drivers, components, and script libraries. Read [`docs/contributing.md`](docs/contributing.md) before opening a PR. For non-trivial changes, file an issue first so the design conversation happens before the code.

## Maintainers

Sergio Gallegos — repo owner — [sergiogallegos.net](https://sergiogallegos.net)

## License

The product core is [`AGPL-3.0-only`](LICENSE); `crates/protocol` and
`packages/protocol-ts` are [`MPL-2.0`](LICENSES/MPL-2.0.txt). Documentation and
marks have separate terms. See [`LICENSE-POLICY.md`](LICENSE-POLICY.md) and the
[`MIT → AGPL/MPL transition notice`](docs/license-transition.md).

Commercial use is permitted under the applicable licenses. No alternative
commercial license, activation server, module fee, or per-server fee is offered.
Revisions through `a8cbdbc` retain their prior MIT grant.
