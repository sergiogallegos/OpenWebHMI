---
id: CODEX-EB
title: Implement bounded Python jobs and PDF CSV report artifacts
owner: codex
phase: 4
status: in-progress
created: 2026-09-29
last-update: 2026-12-27 codex [GPT-6]
---

# CODEX-EB — Implement bounded Python jobs and PDF CSV report artifacts

## Brief

### Goal

Provide optional project application scripts and explicitly invoked report jobs usable from the runtime, Designer and terminal tools.

### Context and dependencies

CL existing API/trigger ownership; BF/BT authorization; DX script metadata; DY test commands; DR revisions; coordinate EC environments before release.

Authoritative contract: [project engineering plan](../../planning/project-engineering.md).
Read root/scoped AGENTS.md and VISION.md before implementation. This task must not
represent planning targets as implemented or validated capability.

### Files to create or modify

crates/scripting and gateway job adapters; paired crates/protocol and packages/protocol-ts; apps/designer, apps/runtime-web; existing scripting/UI tests and documentation.

### Required behavior

- Define versioned script entry-point/input/output/capability metadata and structured diagnostics/API stubs; retain existing Python source compatibility or migrate explicitly.
- Separate short event handlers from longer jobs with bounded queues, explicit overload behavior, concurrency, timeouts, cancellation, shutdown and per-OS resource-limit reporting. Never call subprocess isolation a sandbox.
- Add authenticated UI job invocation, status/progress/result/error events and explicit CLI/Designer tests using mock tags and temporary data. Tag writes use the gateway write sink, never direct TagStore publication.
- Authorize each command with the script grant plus authenticated caller grant for UI jobs; scheduled work uses an explicit service identity. Authorize result access/cancel separately and reject spoofed identity.
- Produce basic CSV and PDF from deterministic sample data; select the PDF dependency through the license gate. Store bounded artifacts with authenticated downloads, expiry/cleanup and no arbitrary host-path exposure.
- Keep pure UI bindings/navigation independent of Python. Opening/validation/passive preview never executes scripts. Coordinate supported trigger/API tables with CL/CI; do not silently implement deferred database/HTTP/view hooks.

### Acceptance and validation

- [x] Unauthorized and spoofed job/command/result access fails; UI invocation does not elevate privileges.
- [ ] Queue saturation, timeout, cancellation, worker crash, reconnect and shutdown are deterministic tests; report generation cannot starve event handlers.
- [ ] CLI and Designer run the same explicit script fixture, surface file-level errors and expose logs without requiring an agent or network.
- [ ] CSV contents and PDF content/layout are checked; paired runtime/Designer download smoke and unsupported OS enforcement limitations are recorded.
- [ ] Regression tests fail on pre-fix code; required Rust/TS suites and license checks pass.

Use existing test files, deterministic synchronization and ephemeral ports. Behavior
regressions must fail against the pre-fix code. Run checks appropriate to the change
and required workspace validation; record unperformed manual, OS and hardware checks.

### Out of scope

No ML platform, general messaging bus, native Python UI, arbitrary database access, provider SDK or remote OS provisioning.

### Risks and boundaries

Coordinate shared contract changes with the listed owners before implementation.
Preserve existing formats and wire behavior or provide a paired migration. Never
claim a preview, sandbox, offline package or rollback guarantee without its evidence.

## Codex log

### 2026-12-26 20:33  codex [GPT-6]

Implemented one [read-only report](../../python-reports.md) per managed Linux release. Manual requests require a current user and listed role. The optional interval trigger uses a named service. A separate single-use worker reads declared snapshots and generates CSV and PDF with the standard library. The CLI and both browser clients support start, refresh, cancellation, diagnostics and authenticated downloads.

Three consecutive Linux Chromium trials against disposable gateways and Modbus simulators produced identical downloads across CLI, Runtime and browser Designer. Confirmed Viewer denial, private manual results, 1234 L/min and 74040 L/h. Checked offline PDF text with pdftotext. Tests cover spoofed fields, queue capacity, paused-time scheduling and expiry, cancellation, timeout, worker exit, shutdown and reconnect without replay. The separate pump gateway publication and rollback check passed after extracting CLI authentication.

Workspace build, formatting, Clippy, docs, 249 Rust tests (one hardware test ignored), frontend typecheck, 227 frontend source tests, frontend builds, strict script typechecking, Pyright and eight environment tests passed. License self-test passed on a clean source snapshot after classifying the existing product overview PDF. Local ignored station-diff images still trigger the working-tree asset check.

General application jobs, live progress events beyond refreshed status, concurrent handler load testing and additional platforms remain open. No native Designer shell, manual browser smoke or physical controller test ran. The Linux process limits do not provide a sandbox.

### 2026-12-26 21:26  codex [GPT-6]

Implemented [scheduled application jobs](../../python-jobs.md) for managed Linux releases. A dedicated worker waits a full interval between invocations. Each job declares a service identity, tag read grants and timeout. The gateway denies job tag writes. Live cancellation requires the project owner and matching active revision and generation. Legacy timer registrations remain inactive.

Three consecutive runs passed all 13 environment tests with simulated Modbus, Chromium and SQLite. Observed 74,040 L/h in two stored readings, denied undeclared reads and tag writes, rejection of unknown paths and missing entry points on live publication, rejection of stale cancellation and repeated timeout recovery. A cancellation failure exposed an EOF race during termination and passed after fixing acknowledgement delivery. The offline mock CLI returned 7,530 L/h. The scheduled scenario also passed on a gateway built without default features.

Workspace build, Clippy, Rust tests (254 passed, one hardware test ignored), docs, formatting, frontend typechecking, source tests (227) and builds passed. The scripting suite without default features passed 11 tests. Pyright and clean source license checks passed. Designer job metadata was tested with a mock editor. Browser integration covered existing reports and database grants. Manual job display, native shell, Windows, hardware and concurrent load remain unverified.

Authenticated UI invocation for application jobs, durable run history, per-OS CPU and memory limits and live progress remain open.

### 2026-12-26 21:36  codex [GPT-6]

Implemented [on-demand application jobs](../../python-on-demand.md) with a dedicated read-only entry point, authenticated roles, revision checks, a separate bounded queue, private progress snapshots, log, text result and cancellation. Added offline mock execution, matching protocol types, CLI and a shared Jobs dialog in Runtime and Designer. A service's scheduled worker and database grants remain inaccessible through this interface.

Three consecutive Linux runs passed all 14 Python environment tests. CLI and Chromium clients calculated 74,040 L/h from simulated Modbus. Verified Viewer denial, private operator results, revision mismatch and a job held at 42% that blocked rollback until CLI cancellation. The gateway built without default features also passed the CLI scenario. The offline example returned 750 L/h from 12.5 L/min. New manifest and Rust command tests failed before implementation. The workspace passed build, Clippy, formatting, docs, 255 Rust tests (one hardware test ignored), frontend typechecking, 227 frontend tests, builds, strict CLI and fixture typechecking, scripting Pyright and license validation on a clean source snapshot.

The UI refreshes on request. Automatic progress events, durable history, concurrent handler load tests, native shell, Windows and physical hardware remain unverified or open. Browser cancellation was not separately exercised. The trust and OS restrictions in the guide apply.

### 2026-12-26 21:48  codex [GPT-6]

Added [private on-demand job history](../../python-on-demand.md#search-private-job-history) across Linux restarts and managed release changes. The gateway records acceptance and terminal results in a private SQLite journal. Each search returns up to 50 matches from 500 retained project runs, subject to current role and owner checks. Both browser clients poll once per second while a visible job is pending. The CLI returns snapshots. Scheduled workers and report files keep separate lifecycles.

Three consecutive runs passed all 14 environment tests with simulated Modbus and Chromium. Verified automatic completion, history searches, owner isolation, cancellation across rollback and restart recovery of completed, cancelled and interrupted jobs without replay. The first browser trial exposed a delayed close event that cleared a reopened panel. The protocol regression and cross-project journal test failed before their fixes. The 501-run retention check passed.

Workspace build, Clippy, formatting, docs, Rust tests (256 passed, one Cell 1 test ignored), frontend typechecking, 227 source tests, builds, strict CLI and browser fixture typechecking and the clean source license self-test passed. Without default features the gateway check and five report service tests passed. No power-loss, Windows, native shell or physical hardware test ran. Automatic monitoring uses authenticated requests. Pushed events, concurrent handler load qualification and durable scheduled job records remain open.

### 2026-12-26 21:58  codex [GPT-6]

Implemented [named application jobs](../../python-on-demand.md#configure-a-job-catalog) for pinned and live Linux projects. Each of up to eight definitions has its own role grants, inputs, timeout and queue. The gateway restricts history to the job and owner. Existing runs migrate to `default`. Back up stopped project journals before upgrading because older gateways refuse the new format.

The catalog validator and protocol request tests failed before implementation. Three consecutive runs passed all 16 environment tests using Chromium and simulated Modbus. Covered named-only startup, legacy history migration, CLI and browser selection, role denial, independent progress while another worker was blocked, cross-job cancellation denial and history after restart.

Workspace build, Clippy, formatting, docs, Rust tests (256 passed, one Cell 1 test ignored), frontend typechecking, 227 source tests, builds, strict fixture and CLI typechecking, scripting Pyright and the clean source license self-test passed. The gateway check and five report tests passed without default features with local sockets permitted. No Windows, native shell, physical hardware or eight-job load test ran. Concurrent handler load qualification and durable scheduled job history remain open.

### 2026-12-26 22:25  codex [GPT-6]

Added [typed inputs](../../python-on-demand.md#declare-typed-job-parameters) to on-demand jobs. The release verifier checks definitions for up to 12 required fields. The gateway checks values before accepting a run. Parameterized workers receive a third dictionary argument. Two-argument jobs remain supported. Both browser clients generate controls from the authorized catalog. Run records omit input dictionaries, though scripts can echo values into retained results and logs.

The manifest and protocol tests rejected the new fields before implementation. All 17 Linux environment tests passed three consecutive times with simulated Modbus and Chromium. Verified batch volume calculations offline, through the live CLI and in both browser clients, rejection of malformed inputs before queueing and continued operation of existing jobs. The guide's example returned 31.25 L. The gateway test covered Unicode length and queued cancellation cleanup.

Workspace Rust build, Clippy, formatting, docs, 257 Rust tests (one additional Cell 1 test ignored), frontend typechecking, 227 source tests, builds, strict CLI and browser fixture typechecking, scripting Pyright and the clean source license self-test passed. Without default features the gateway check and six report service tests passed. No Windows, native shell, hardware or concurrent handler load qualification ran. Scheduled jobs and report downloads retain their existing interfaces.

### 2026-12-26 22:33  codex [GPT-6]

Added the [Linux mixed-load capacity test](../../python-capacity.md) for eight application workers, 32 waiting runs, a report worker and one Modbus handler. The handler delivered 30 fresh callbacks per loaded window. All six standalone trials passed at a 50 ms poll interval. Maximum observed callback gaps were 50.66 ms with 24 logical CPUs and 52.51 ms with two. The calculation processes used nearly both CPUs in the constrained trials. Combined gateway and Python RSS was 181–183 MiB.

Verified full-queue rejection, cancellation of queued and running jobs, recovery after deliberate worker exit, per-run input integrity, report completion and shutdown with an active calculation. The first attempt blocked on undrained gateway stdout. The fixture now consumes logs through shutdown. A separate negative control failed as intended when a queued job returned the wrong slot. No production scheduler or logging behavior changed.

Three consecutive Linux runs passed all 18 environment tests with simulated Modbus, SQLite and Chromium. Six gateway report tests, strict script typechecking, Python compilation, agent validation and the clean source license self-test passed. These short trials demonstrate handler progress within the tested profile. Sustained multi-driver traffic, scheduled worker contention, slow log collectors, Windows and physical hardware remain unqualified.

### 2026-12-26 22:48  codex [GPT-6]

Added [calculation limits](../../python-capacity.md#configure-calculation-limits) for managed Linux projects. On-demand jobs and manual or scheduled reports share a fair worker pool per active release. Only each definition's oldest request competes for a slot. Waiting remains cancellable and excluded from the execution deadline. The verifier bounds queue depth and per-worker CPU and address space. Authorized administrators see occupied slots, pending work, rejection counts and limits in the CLI and both browser clients. Tag handlers and scheduled application workers remain separate.

The new invalid-policy test failed before validation was implemented. Verified process limits through offline Python calls and a live worker, pinned configuration, single-slot contention, queued cancellation, overload, rollback, default nine-worker operation, administrator visibility and turn taking after timeout. Three additional disposable trials restricted the fixture to two logical CPUs with one calculation slot, seven other application jobs and one report waiting. Combined gateway and worker RSS was 64.6–64.7 MiB and the calculation used 0.99–1.00 CPU cores during 30 callbacks per trial. These short probes were separate from the published capacity profile.

Three consecutive Linux runs passed all 20 environment tests with simulated Modbus, Chromium and SQLite. Workspace build, Clippy, formatting, docs, Rust tests (258 passed, one Cell 1 hardware test ignored), frontend typechecks, 227 source tests, builds, scripting Pyright, strict CLI and browser fixture checks, Python compilation and clean source license validation passed. The gateway check and seven report tests passed without default features. No Windows, physical device, native shell or sustained production workload validation ran. Scheduled application budgets and durable scheduling remain open.

### 2026-12-26 23:03  codex [GPT-6]

Implemented [durable scheduling](../../python-jobs.md#choose-a-recovery-policy) in pinned and live Linux projects. The private SQLite journal keeps deadlines, attempt numbers and the latest 500 terminal outcomes across all enabled schedules plus active attempts. Recovery marks unfinished attempts interrupted without replay. Retries and a single catch-up run require explicit configuration. Scheduled workers now share calculation permits and have CPU timers and virtual address space limits. The project owner can inspect the journal locally. Designer displays the configured recovery policy.

The new registration test failed before the validator accepted retry and missed-period fields. Three consecutive runs passed all 22 environment tests with Linux, simulated Modbus, SQLite and Chromium. Verified a failed first attempt, retry, worker limits, a blocked manual request, interruption and restart, cancellation and timeout records. A separate pinned simulation ran the documented trigger with a shortened interval. A disposable CPU-bound fixture terminated via SIGPROF. Fixed-time SQLite tests covered both recovery policies, retry exhaustion and cancellation, project identity, locking and retention.

Workspace build, Clippy, formatting, docs, Rust tests (261 passed and one Cell 1 hardware test ignored), frontend typechecking, 227 source tests, builds, scripting Pyright, strict script typechecking, Python compilation and the clean source license self-test passed. Without default features the gateway check and three journal tests passed. History is local to the store owner. No Windows, physical device, native shell, power-cut or sustained mixed-load validation ran. External effects can outlive a failed invocation. Use retries only for idempotent scripts.

### 2026-12-27 21:50  codex [GPT-6]

Windows denied directory opens in job history, schedule history and the optional project database. These stores now lock a dedicated `.lock` file on Windows. Unix retains the directory lock shared with offline maintenance. Enabled the existing history and scheduler tests on Windows. A new single-slot test stops a worker with a running job after cancelling a queued job. Reopening the journal preserves the cancellation and reports the unfinished job as interrupted.

Reproduced the lock failures before the fix. Three consecutive Windows runs passed all 45 gateway and scripting unit and host tests with `project-db`, Rust 1.100.0 and explicit CPython 3.12.10. The recovery test uses a pending calculation and temporary SQLite storage. Managed environment preparation, live publication and worker budgets remain Linux-only. No Linux rerun, browser, hardware or full workspace validation in this pass.

### 2026-12-27 21:58  codex [GPT-6]

The report formatter test initially failed on Windows because importing the formatter also imported the Linux resource module. Worker execution still requires that module. Three runs of seven Windows Python checks passed, including CSV quoting, PDF object offsets, title and all 24 rows with escaped text. These are direct formatter assertions. Managed report execution, visual inspection and browser downloads were not exercised on Windows.

## Claude review

## Verdict
