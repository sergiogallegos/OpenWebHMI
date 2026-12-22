# OpenWebHMI Vision

**Describe your machine. Generate your HMI. Own your project.**

OpenWebHMI is a requirements-driven, agent-native HMI/SCADA platform. Our mission is to shorten the path from an operator’s needs to a tested industrial application that the engineering team owns. The starting point is a [project brief](docs/requirements.md) with equipment, signals, permissions and acceptance checks.

Engineers should be able to give those requirements to their preferred coding agent, generate a reviewable project from reusable templates, simulate it locally and refine the source. A lightweight Designer supports preview, inspection and manual changes. The engineer retains control over deployment. No agent or hosted AI service is required to run the system.

The experimental station generator and offline demos support parts of this workflow today. Shared editing and deployment review remain v1 goals.

OpenWebHMI is an open-source, web-first SCADA/HMI platform for small and mid-size industrial systems — a credible alternative to Inductive Automation Ignition and Rockwell FactoryTalk Optix that a plant could actually run. The product core is AGPL-3.0-only, the Rust and TypeScript wire-protocol packages are MPL-2.0, and the system is gateway-centric and self-hosted. Three languages total (Rust gateway, TypeScript runtime/designer, Python scripting), five v1 drivers (Rockwell EtherNet/IP, OPC UA, Modbus TCP/RTU, MQTT incl. Sparkplug B, Beckhoff ADS).

This document defines what OpenWebHMI **is**, what it explicitly **is not**, and what we **will not merge**. The bullet lists are load-bearing — they describe the project's identity, not a snapshot of current code. Changes here are project-direction decisions, not implementation choices.

For implementation rules, see `AGENTS.md`. For the agent collaboration model, see `CLAUDE.md` and `docs/agents/README.md`.

## v1.0 commitments — implementation and validation required

- **Single gateway** per deployment. No clustering, no federation.
- **Target: ≤ 50,000 live tags** under one gateway on the defined Medium workload. This is not a measured current capability.
- **Target: ≤ 50 concurrent runtime clients** per gateway, with bounded active subscriptions and update delivery.
- **Five drivers**: Rockwell EtherNet/IP (CompactLogix, ControlLogix), OPC UA (vendor-neutral), Modbus TCP/RTU (serial + TCP), MQTT (generic + Sparkplug B), Beckhoff TwinCAT (ADS).
- **Web-only runtime** (browser). Tauri desktop runtime is post-1.0.
- **Linux + macOS + Windows** for the gateway; browser-based HMI runtime and designer on all three platforms.
- **Open, agent-ready authoring for v1.** Engineers, external editors and terminal agents author the same versioned text project. Offline schemas/CLI validation, visual preview and conflict-aware draft synchronization are required. Standalone local application repositories support optional Git/GitHub team review without forking the platform; clean-checkout and two-developer proof remain required. Publishing is an explicit authorized action; editing source or merging Git changes never implicitly deploys or writes to PLCs. See the [agent authoring plan](docs/planning/agent-authoring.md); these capabilities remain implementation work.
- **Web-first designer for v1.** The existing Tauri shell is optional. Desktop packaging and future platform-native clients must consume the same versioned gateway/project contracts; they must not become prerequisites for browser authoring. Measure Tauri host performance on macOS, Windows and Linux before deciding whether an optional OS-native UI is justified.
- **Project engineering and deployment.** Git-ready text source supports manual and optional terminal-agent editing of the same project. Optional CPython application scripts provide bounded jobs and basic PDF/CSV exports; managed environments, target-aware publishing and offline project packages are planned v1 gates. Database connectors and ML remain deferred. See the [project engineering plan](docs/planning/project-engineering.md).
- **Pre-1.0 hardware-validation gate**: 24-hour continuous run of `driver-rockwell` against real CompactLogix/ControlLogix hardware before the 1.0 tag.

The [engine and capacity plan](docs/planning/engine-and-capacity.md) defines separate Edge, Standard and Medium workloads, 30-day selected process-history retention, hardware/resource budgets and release evidence. A live-tag limit is not a historian write-rate guarantee. The 50K target replaces the earlier 10K ceiling; greater loads need a separate scope decision.

## What OpenWebHMI is not (and won't try to be in v1.0)

- A **hard-real-time** control platform. Use a PLC.
- A **safety-rated** (IEC 61508 / SIL-rated) system.
- A **replacement for vendor PLC engineering tooling** (Studio 5000, TwinCAT, TIA Portal). OpenWebHMI consumes PLCs; it doesn't program them.
- An **MES platform**. Recipes, OEE, batch (ISA-88), and traceability are explicit post-v1 (year-2+) scope and out of scope for the v1.0 headline.
- A system above the defined **50K-tag / 50-client Medium workload**, or a multi-gateway system. The envelope is set above.
- A **cloud SaaS in v1.0**. OpenWebHMI remains self-hosted by design. Optional central services for multiple sites, self-hosted or managed in the cloud, are an accepted post-1.0 direction; implementation and scheduling remain deferred.

## Post-1.0 direction — independent edge gateways and optional central services

Each site retains an independently operating gateway. Optional central services
can receive selected data from multiple sites for remote dashboards, history,
analytics, reporting and business logic across locations. Cloud availability must
not become a prerequisite for local startup, authentication, HMI operation or
operational logic; PLCs retain machine control. Connectivity and data export are
explicitly enabled by the operator, with no default phone-home behavior.

The [roadmap](docs/roadmap.md#edge--cloud-direction--accepted-2026-10-24)
records preparation boundaries and the staged implementation gates. This direction
does not add federation, cloud services or redundancy to v1.0.

## What we won't merge

These are *contracts*, not preferences. A PR that lands code violating one of them is a regression even if the test suite is green.

### License & dependency hygiene

- **Permissive inbound dependency gate.** Product code being AGPL does not authorize adding arbitrary copyleft dependencies. Transitively-pulled crates and npm packages remain limited to MIT, Apache-2.0, BSD, ISC, or specifically reviewed compatible terms. GPL/AGPL/SSPL dependencies do not land.
- **No commercial vendor SDKs requiring NDAs, license keys, or per-seat fees.** v1 driver protocols are reached via open implementations: `rust-ethernet-ip` for CIP/EtherNet/IP, `async-opcua` for OPC UA, `tokio-modbus` for Modbus, `rumqttc` + `prost` for MQTT/Sparkplug B, `ads` for Beckhoff ADS. New drivers follow the same rule.
- **Workspace-pinned versions stay pinned.** The current `=`-pinned set (`tokio-modbus`, `async-opcua`, `rumqttc`, `rumqttd`, `prost`, `jsonpath-rust`, `ads`) is load-bearing for driver-side compatibility. Unpinning requires a task brief, not a drive-by.
- **`Cargo.lock` diff is bounded.** Bumping one crate should touch that crate + its proc-macro counterpart + direct transitives. A wider lockfile diff is a red flag and needs investigation before commit. `cargo update` (no arguments) never lands.

### Privacy & operator trust

- **No telemetry by default.** No phone-home, no opt-out crash reporting, no usage analytics shipped with the gateway. If an operator wants to send diagnostics upstream, that's a deliberate config they enable per deployment.
- **No third-party calls during startup or normal operation.** The gateway runs in air-gapped plants. Anything that fails when there's no internet is a bug.
- **No bundled accounts or default credentials.** Auth is local-first, configured by the operator.

### Correctness & honesty

- **No stub implementations of protocols.** A driver that imports a protocol crate as a marker and exchanges JSON-line frames with a fake "simulator" is rejected even if the tests pass. The driver must speak the real wire protocol against the real (or upstream-vendored) library. See the CODEX-Z v1 rejection rationale.
- **No tests that pass without the fix.** Regression tests must demonstrably catch the bug they're guarding against — run the test against the pre-fix code at least once.
- **No `--release`-only correctness.** Code that relies on `debug_assertions` being off, or behaves differently between debug and release, is a bug. The development matrix is always debug builds.
- **No flaky tests.** No `sleep()`, `setTimeout()`, or wall-clock waits. Use deterministic synchronization (channels, oneshots, `tokio::time::pause()` + `advance()`).
- **No hardcoded ports.** Bind `127.0.0.1:0` and read the assigned port back from the listener.
- **No "I tested it" without running it.** Verification claims in commit messages, PR descriptions, and `## Codex log` entries describe what *actually* ran in the submitter's environment. If something was deferred (hardware, manual smoke), say so by name.

### Architectural invariants

- **Engine as a reusable library for internal modularity.** The gateway and an independent example host consume the same embeddable Rust engine through public APIs. No required web server, GUI, process globals or Python interpreter in the minimal engine. This is committed extraction work, not a claim that the current crates already meet it. The independent host proves replaceable composition; a third-party product SDK is not a v1 goal. AGPL-compliant reuse by other projects remains permitted.
- **Small deployments remain small.** Optional driver/service features and a measured Edge profile preserve low-resource headless use. Fifty thousand tags are not promised on Edge hardware.
- **Thirty-day selected process history** is the Medium target at its specified recording rate. Alarm/audit retention is separate; loss, overload and disk exhaustion must be explicit.

- **Dependency-light reusable core.** Pure domain types and rules should depend only on Rust `std`/`core`; asynchronous services may use narrowly enabled Tokio features. Serialization, databases, network transports, platform UI, and protocol implementations belong at adapter boundaries. This is a migration target, not a claim about the current dependency graph. Retain maintained security and protocol libraries rather than replacing them to meet a dependency count.

- **Three languages total** — Rust, TypeScript, Python. Adding a fourth requires the kind of justification that goes in `docs/stack-rationale.md`, not a PR comment.
- **Drivers are in-process, owned by the gateway** in v1. Out-of-process drivers are post-1.0.
- **SQLite remains default v1 persistence** for project store, historian, auth, audit log and alarm journal. Extract a historian adapter interface now; additional backends remain deferred unless measured Medium-profile failures trigger an explicit design decision before release.
- **Axum/Hyper is the planned HTTP/WebSocket transport adapter**, outside the engine. Preserve existing message contracts while replacing custom HTTP parsing.
- **JSON over WebSocket** is the wire protocol. No Protobuf, no gRPC, no REST-first redesign in v1.
- **One gateway per deployment.** Multi-gateway federation is post-v1.
- **No breaking driver or protocol changes without an in-PR migration path.** The protocol is `packages/protocol-ts`; drivers implement `driver-api`. Both have versioning discipline.

### Scope discipline

- **No MES (recipes, OEE, batch, traceability) in v1.0 code.** Planning notes are allowed in `docs/roadmap.md` Phase 5+; implementation is not.
- **No mobile-native runtime in v1.0.** Web-only.
- **No clustering / redundancy / hot-standby in v1.0.**
- **No designer features that change the runtime contract without a paired runtime change in the same PR.** Designer and runtime ship together.

## What earns a "yes, ship it"

The mirror of the above:

- New driver: real protocol against the real crate, simulator harness for CI, wiki entry that's honest about what's been proven (and what hasn't), designer manual-smoke step added.
- New component: bound to a real data path (read + write where applicable; see the `tagPath` write-back pattern in `packages/component-library`), gallery entry, vitest coverage, designer manual-smoke step.
- New gateway capability: behaviour test in the closest existing test file, wiki entry if a vendor/library quirk surfaced, docs update in the same PR if user-visible.
- Performance work: starts from a baseline number, lands with an after number from the same harness.

When in doubt, the bias is: ship a smaller thing that's honest about its scope, not a bigger thing with deferred verification.
