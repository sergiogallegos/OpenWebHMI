# OpenWebHMI — Architecture

> This is a v1 design. See the [current workflow](engineering.md), [engineering priorities](roadmap.md#engineering-priorities) and [earlier architecture review](planning/2026-09-architecture-review.md) for implementation boundaries.

## Engineering path

```text
Requirements + versioned files ← engineer in an editor or external agent
             ↓
Rust CLI → schemas, validation, candidate diff and simulation inputs
             ↓
Browser preview → rendered evidence and revision review
             ↓ explicit authorization for the target
Gateway → active revision, health, audit and rollback
```

The target architecture gives the CLI and browser the same project contracts. A browser or model must never be required to generate or validate source in CI. Browser rendering remains part of visual acceptance. Full-project activation and rollback are planned. Today the offline station package, connected form editor and limited screen revisions have [different effects](engineering.md#release-and-maintain-a-revision).

### Implemented machine example

The [machine profile generator](machine-profiles.md) runs before Designer login. Designer and runtime share the component library’s ViewRenderer and the example’s deterministic reducer. A profile generates schema-v1 views and project TOML locally. Gateway startup remains an explicit step. The Rockwell example exposes only monitoring controls. Named writes use the separate [command gateway](machine-commands.md).

## 1. Mission

Open-source, web-first **SCADA / HMI** platform for small and mid-size industrial systems, of comparable capability to Inductive Automation **Ignition**, with **FactoryTalk Optix** as a secondary reference. Engineers work from source with the CLI and browser preview. The gateway hosts the running project and connects to equipment through five v1 drivers including Rockwell EtherNet/IP, OPC UA, Modbus TCP/RTU, MQTT (incl. Sparkplug B), and Beckhoff TwinCAT (ADS). Designed so the community can extend drivers, components, and scripting libraries without forking.

**Primary v1 target:** parity with a meaningful subset of Ignition Edge / Standard, bounded by the v1.0 scope envelope below.

**MES** capabilities — recipes, OEE, batch (ISA-88), traceability — are *not* part of v1.0. They are tracked in [`docs/roadmap.md`](roadmap.md) Phase 5+ as year-2+ work and are not a 1.0 promise. We do not say "SCADA/HMI/MES" until at least one MES module ships.

### v1.0 scope envelope

| Bound | v1.0 target |
|---|---|
| Topology | **Single gateway per deployment** (no clustering, federation, or gateway network) |
| Live tag count | **Target: ≤ 50,000** active tags under the defined Medium workload; not yet certified |
| Concurrent runtime clients | **≤ 50** browser sessions per gateway |
| Drivers shipped | Rockwell EtherNet/IP, OPC UA, Modbus TCP/RTU, MQTT (incl. Sparkplug B), Beckhoff TwinCAT (ADS); others post-1.0 |
| Runtime surfaces | Web (browser) only; Tauri desktop runtime is post-1.0 |
| Engineering | Text source, Rust CLI and browser inspection on Linux, macOS and Windows |
| Gateway platforms | Linux, macOS, Windows; ARM Linux / Raspberry Pi deployment is documented in [`docs/deployment/raspberry-pi.md`](deployment/raspberry-pi.md) |
| Authentication | Local users/roles plus server-authoritative tag/action ACL target (BF); per-view ACLs alone are insufficient; SSO/AD/LDAP post-1.0 |

These are acceptance targets, not measured implementation capabilities. The [engine and capacity plan](planning/engine-and-capacity.md) specifies change rates, history admission, 30-day retention, client subscriptions and Edge/Standard/Medium hardware budgets. No current 50K performance or low-memory claim is made.

## 2. High-level topology

OpenWebHMI follows the **Ignition gateway-centric** model:

- A single **Gateway** (Rust binary) is the deployment unit. It owns the project, the tags, the drivers, the historian, the alarm engine, the scripting host, and authentication.
- Engineers edit local files directly or with agents. Browser clients preview offline snapshots and can connect to a gateway for authorized inspection or existing form edits.
- Many **HMI Runtime** clients (browser) connect to the same gateway to render projects with live tag data.
- **Local mode** = one gateway + one client co-located on a single machine. Same code path as multi-client; just one process per role.

**Future edge + cloud direction:** independent gateways may later connect to
optional central services for authorized dashboards, selected history, analytics,
reporting and business logic across sites. Local operation remains independent of
internet availability; PLCs retain machine control. Central services may be
self-hosted or managed. Durable forwarding, gateway identity, customer/site
isolation and fleet management require separate post-1.0 implementation; neither
browser access nor the MQTT driver alone supplies these capabilities. See the
[accepted direction and staged gates](roadmap.md#edge--cloud-direction--accepted-2026-10-24).

```
       ┌──────────────────────┐
       │ Designer (Browser)   │── WebSocket ──┐
       │ React UI             │               │
       └──────────────────────┘               │
                                              ▼
       ┌──────────────────────┐         ┌─────────────────────────────────┐
       │ HMI Runtime          │── WS ──▶│         Gateway (Rust)          │
       │ (Browser, React)     │         │                                 │
       └──────────────────────┘         │  ┌───────────────────────────┐  │
                                        │  │ Tag Engine (in-memory)    │  │
       ┌──────────────────────┐         │  │ Pub/Sub                   │  │
       │ HMI Runtime …        │── WS ──▶│  ├───────────────────────────┤  │
       └──────────────────────┘         │  │ Driver Runtime            │  │
                                        │  │ (in-process plugins)      │  │
                                        │  ├───────────────────────────┤  │
                                        │  │ Alarm Engine              │  │
                                        │  ├───────────────────────────┤  │
                                        │  │ Historian (SQLite v1)     │  │
                                        │  ├───────────────────────────┤  │
                                        │  │ Scripting Host            │  │
                                        │  │ (CPython subprocesses,    │  │
                                        │  │  worker subprocesses)     │  │
                                        │  ├───────────────────────────┤  │
                                        │  │ Project Store             │  │
                                        │  ├───────────────────────────┤  │
                                        │  │ Auth / Sessions           │  │
                                        │  └───────────────────────────┘  │
                                        │           │            │        │
                                        │           ▼            ▼        │
                                        │   ┌──────────────┐  ┌────────┐  │
                                        │   │  Drivers     │  │ SQLite │  │
                                        │   │  rockwell,   │  │ files  │  │
                                        │   │  opc-ua, …   │  │        │  │
                                        │   └──────┬───────┘  └────────┘  │
                                        └──────────┼──────────────────────┘
                                                   ▼
                                              ┌─────────┐
                                              │  PLCs   │
                                              └─────────┘
```

## 3. Technology stack

| Layer | Tech | Rationale |
|---|---|---|
| Gateway runtime | **Rust** + Tokio | Native process with measured latency/resource targets; no Rust GC. Linkage and native dependencies vary by platform. |
| Drivers | **Rust** (in-process plugins) | Tightest possible coupling to tag engine; reuse vendor crates (`rust-ethernet-ip`, `tokio-modbus`, etc.). |
| Scripting | **CPython 3.11+** worker subprocesses over JSON-RPC | Familiar to plant engineers (Ignition uses Jython); subprocess isolation sidesteps GIL contention and survives script crashes. |
| Wire protocol | **JSON over WebSocket** (v1) | Single duplex stream per client; debuggable; trivial TS interop. MessagePack/CBOR is a future optimization. |
| Engineering tools | Rust CLI and React + TS inspection UI | Shared project services expose schemas and structured results. Browser preview shares the runtime renderer. |
| HMI runtime | **React + TS** in a browser | Single rendering surface for v1; web-only is dramatically simpler than Vision-style desktop client. |
| Component library | **React** components, schema-driven | Same components used by designer (with adornments) and runtime (live). |
| Persistence | **SQLite** for project store, historian, auth | Zero-ops, embedded, single-file backups. Pluggable backend (Postgres + Timescale) deferred to v2. |
| Plugin distribution | crates.io (drivers), npm (components), Python packages (script libs) | Standard ecosystems; no custom registry. |

**Languages explicitly excluded for v1:** Go, C#, C++. Adding them increases contributor friction without unlocking capability that Rust + TS + Python don't already cover. Revisit only if a specific module hits a hard limit in Rust.

## 4. Components

### 4.1 Gateway (`crates/gateway`)

The gateway binary is the planned composition host for a reusable Rust engine. Current crates still require the extraction and instance-owned lifecycle work described below. Target boot sequence:

1. Load `gateway.toml` config (bind address, TLS cert paths, project store path, log level).
2. Open SQLite handles for project store, historian, auth.
3. Initialize tag engine.
4. Discover and load drivers per project config.
5. Load enabled projects; instantiate views, alarms, scripts.
6. Bind WebSocket + HTTP listeners.
7. Begin serving clients.

**Crash boundary.** A panic in the gateway tears down the process. Project store and historian use SQLite write-ahead logging so an in-flight write isn't silently corrupted. **Containment is asymmetric**: script failures are reliably isolated because scripts run in worker subprocesses (see §4.7); driver failures are only partially isolated, because drivers run in-process. Rust driver-task panics under `panic = "unwind"` are supervised and restarted (see §4.4), but native faults, FFI crashes, undefined behavior in `unsafe` code, `panic = "abort"` builds, and resource exhaustion can still terminate the gateway. Whole-process crash recovery is therefore an OS-level concern (systemd, Docker `restart: always`, Kubernetes liveness probe), not an in-process guarantee.

**Process model.** Single OS process. Tokio multi-thread runtime. Drivers run on the same runtime. Scripts run in **separate worker subprocesses** managed by the scripting host.

#### Gateway database locations

Use an absolute `--data-dir` per installation for authentication, audit, alarm and historian SQLite files. An explicit file path overrides the directory for that database. The default follows the service account's local application data directory. See [platform defaults and upgrade checks](deployment/gateway-data.md) before switching an existing service.

#### Connection lifecycle

The WebSocket and backup HTTP listeners retry transient accept errors after
100 ms. An unsupported accept operation ends the listener. WebSocket shutdown
can interrupt the retry delay. The existing handshake deadline covers TLS,
upgrade and sign-in when authentication is enabled.

The gateway sends a WebSocket control ping every 20 seconds. Any incoming
frame, including a pong, refreshes the 60-second idle deadline. Sending tag
updates to a silent peer does not extend it. Clients using low-level WebSocket
libraries must service control frames even when no tags change. Keepalive
traffic never renews the signed session. On idle expiry the gateway attempts
to close the socket and releases subscription tasks, even if a send stalls.

Each socket has a bounded 256-message outbound queue. Replies and errors
wait for capacity. Tag subscriptions can skip intermediate samples and
refresh from the latest snapshot when space becomes available. Project saves
reserve space before entering storage so the receipt precedes the change
broadcast. A raw write needs space for a possible asynchronous failure. If
that slot is unavailable the gateway rejects the write with `tag.write.busy`
before dispatch. A disconnect can still interrupt delivery. Check current
state before retrying a write or save.

Backup downloads use single-use, peer-bound tokens with a five-minute
lifetime. A new export removes expired archives from the in-memory registry.
Without another export or download, an expired archive can remain allocated
until process exit. Expiry is also checked on download.

### 4.2 Tag Engine (`crates/tag-engine`)

The single source of truth for live tag values inside the gateway.

- **Tag identity:** `{provider}/{path/with/slashes}`. Providers: `rockwell-1`, `opc-1`, `memory`, `system`, etc.
- `TagStore::publish` stamps each snapshot with gateway receipt time in Unix milliseconds. The wire carries a Boolean, signed 64-bit integer, 64-bit float or string and one of `Good`, `Bad`, `Uncertain` or `Stale`.
- The project groups tags by driver. `TagStore::subscribe_with_snapshot` captures the latest value and a receiver for future publications under the same lock. A path with no cached value waits for its first publication. Existing future-only subscriptions remain available.
- Each WebSocket tag forwarder recovers from broadcast lag or a full outbound queue by reserving capacity, then capturing the current value and a new receiver. Other readers can continue. Intermediate samples can be skipped. Use the appropriate journal for historical events. See the [shared scan fixture](gateway-drivers.md#verify-shared-modbus-reads).
- Runtime marks cached readings bad on disconnect. Each subscribed write target needs a fresh good reading before Runtime writes to it. Connected write-only targets remain independent. This is a client guard. The gateway still enforces authorization. A refreshed snapshot reflects the gateway cache and can predate the connection. The wire carries no subscription generation, so rapid resubscription on the same socket relies on ordered delivery.
- **[Signal freshness](gateway-drivers.md#monitor-signal-freshness)** — optional per-driver expiry uses elapsed gateway time since the last good sample. `ts` records gateway publication in Unix milliseconds. Optional `driver_ts_ms` records the observation in the same units. OPC UA notifications prefer source time, then server time, then local observation. Quality changes retain the observation time. WebSocket messages omit driver timestamps outside the JavaScript safe integer range.
- **Sources of values:**
  - **Driver tags** — backed by a driver instance, polled or subscribed via the driver's protocol.
  - **Memory tags** — gateway-owned, settable from scripts or operator inputs.
  - **Expression tags** — derived (`a + b`, `now()`, etc.); recomputed when inputs change.
  - **Reference tags** — alias to another tag.

The tag engine is **not** the historian. History is written by a separate component subscribing to the engine.

### 4.3 Protocol (`crates/protocol` + `packages/protocol-ts`)

Wire schema shared between gateway and TS clients. Today the Rust and TypeScript types are hand-maintained. Generated types or shared conformance fixtures are follow-up work; no generator currently enforces parity.

Message kinds (illustrative, finalized in Phase 0):

```
client → gateway:
  auth.login           { username, password }
  project.subscribe    { projectId }
  view.open            { viewId }
  tag.subscribe        { paths: [...] }
  tag.unsubscribe      { paths: [...] }
  tag.write            { path, value }
  alarm.ack            { alarm_id, occurrence_id, note? }
  script.invoke        { scriptId, args }

gateway → client:
  auth.result          { session_token, user_id, roles, error }
  project.changed      { projectId, version }
  view.definition      { viewId, tree }
  tag.update           { path, value, quality, ts, driver_ts_ms? }
  alarm.event          { alarm_id, occurrence_id, state, value, quality, activated_at_ms, cleared_at_ms?, acknowledged_at_ms?, transitioned_at_ms, ... }
  script.result        { invocationId, result }
  error                { code, message }
```

Messages use the shared JSON protocol with a `kind` discriminator. Individual operations define their own correlation fields.

#### Read-only preview sessions

The gateway recognizes the exact WebSocket path `/preview`. It ignores query
tokens and requires a separate `auth.login` against an authenticated gateway.
Success returns a user ID and roles with a null `session_token`. The verified
identity and expiry stay on that socket. The browser rejects a reusable token
from an older gateway. Keep reverse proxies configured to preserve the path.

The gateway allows login, logout, ping and authorized tag subscription changes.
It rejects every other operation before dispatch with `auth.forbidden`,
including writes, commands, scripts, project changes and alarm acknowledgments.
Each socket can hold at most 64 distinct subscriptions or the configured
per-connection limit if lower. Unknown paths create no tag slots. A reader
with tag access can inspect already published paths independently of any
draft. The [browser](agent-projects.md#inspect-live-bindings) selects visible
paths and handles freshness. Opening a draft never grants access to the gateway.

### 4.4 Driver model (`crates/driver-api` + `crates/driver-*`)

See [gateway driver selection and subscription health](gateway-drivers.md) for routing, retry behavior and simulator coverage.

Drivers are **in-process Rust crates** implementing a stable trait:

```rust
#[async_trait]
pub trait Driver: Send + Sync {
    fn metadata(&self) -> DriverMetadata;
    async fn connect(&mut self, config: serde_json::Value) -> Result<()>;
    async fn disconnect(&mut self) -> Result<()>;

    async fn browse(&self, path: Option<&str>) -> Result<Vec<TagNode>>;

    async fn read(&self, address: &TagAddress) -> Result<TagValue>;
    async fn write(&self, address: &TagAddress, value: TagValue) -> Result<()>;

    /// Optional: drivers that support native subscription override this.
    async fn subscribe(&mut self, addresses: Vec<TagAddress>)
        -> Result<BoxStream<'static, TagUpdate>>;
}
```

**First driver: `driver-rockwell`** wraps the `rust-ethernet-ip` crate (v1.2.1 on crates.io). It exposes the crate's `EipClient`, `RoutePath`, `PlcValue`, and `*_tag_group` subscription API behind the `Driver` trait. Upgrades are a version bump in `Cargo.toml`; integration nuances and known limitations live in `wiki/drivers/rust-ethernet-ip-integration.md`.

**Driver containment (and what containment cannot give us).** Drivers run as in-process trusted code — they are not sandboxed (they need raw socket access). The supervisor catches **Rust panics in driver tasks** under the default `panic = "unwind"` runtime: each driver instance runs inside a `tokio::spawn` task with `catch_unwind`-style supervision; on panic the driver is marked `Faulted`, all its tags transition to `Bad(driver_faulted)`, and the supervisor attempts restart with exponential backoff.

The supervisor **does not** protect against:
- Native crashes — `SIGSEGV`, `SIGBUS`, `SIGABRT` from FFI dependencies or C extensions.
- Builds compiled with `panic = "abort"` (`unwind` is required for in-process recovery).
- Undefined behavior in `unsafe` blocks (memory corruption can survive past the unwind point).
- Stack overflow.
- Resource exhaustion (file descriptor leaks, unbounded memory growth).

Any of those will terminate the gateway process. **In-process restart-on-Rust-panic is a best-effort mitigation, not a containment guarantee.** Production deployments must rely on an OS-level supervisor (systemd, Docker `restart: always`, Kubernetes liveness probe) for whole-process crash recovery. *Community drivers must be vetted for memory safety, FFI hygiene, and resource discipline before being recommended in the registry.*

**v1 drivers (Phase 4):** Rockwell EtherNet/IP, OPC UA, Modbus TCP/RTU, MQTT (incl. Sparkplug B), Beckhoff TwinCAT (ADS). **Future drivers (post-1.0):** Siemens S7, BACnet, additional EtherNet/IP-speaking vendors (Omron, Schneider, Bosch).

### 4.5 Alarm Engine (`crates/alarm-engine`)

- Alarm definitions are tag-bound: `tag`, `condition` (high, low, deviation, equality, digital, etc.), `priority`, `messages`, `setpoint(s)`.
- An alarm requiring acknowledgment stays `Active` after a good normal reading. Acknowledgment then clears it immediately and records the operator and note on `Active → Cleared`. A condition still present or of uncertain validity moves to `Acked` until a good normal reading clears it. Both paths preserve the activation time.
- Evaluates good, compatible inputs. Invalid input holds the alarm state. Active alarms publish quality changes with the last usable value and original transition time, without adding a journal transition.
- Each path serializes samples and acknowledgments on blocking workers. SQLite commits the occurrence snapshot and any transition in one transaction before the engine publishes the change. If the journal fails, the worker retains the sample in memory and retries after one second even when the source sends no further updates. The original observation time is preserved. Stopping the engine ends retries. A failed acknowledgment returns `alarm.journal` and requires a new operator request.
- Each trip has a UUID. A good normal reading records `cleared_at_ms` independently of `acknowledged_at_ms`. A latch awaiting acknowledgment is still `active` with a recorded clear time. A later trip gets a separate row. The older row retains the sample that established its return to normal. Its acknowledgment cannot change the newer occurrence.
- `alarm.subscribe` replays outstanding occurrences in the selected gateway project and priority range before forwarding live events. The engine takes the snapshot and opens the receiver under one lock. On subscriber lag, `alarm.resync_required` prompts Runtime to reconnect and rebuild its cache. The table's All filter can retain completed rows during a session.
- `alarm.ack` requires a signed-in user with WriteTags and the exact alarm and occurrence IDs. `alarm.stale` covers mismatched, unknown, completed and previously acknowledged requests. Legacy frames without an occurrence ID still decode. The gateway rejects definition-only requests with `alarm.occurrence_required`. New Runtime clients display older events read-only. Upgrade the gateway and Runtime together.

#### Alarm journal migration and recovery

Back up the journal before upgrading. Opening or replacing a legacy SQLite journal adds nullable occurrence IDs and project scope to the transition history. Historical rows keep their original data and have no inferred live state. The first observed trip after migration starts a new occurrence. Existing SQL readers should name their columns.

The `alarm_occurrences` table stores the project, exact serialized alarm definition and latest committed event. The engine restores outstanding rows for an identical definition in that project. A previously good live value starts stale until a new sample confirms it. A previously normalized row retains its historical value and quality. Definition changes leave the previous records in history. Value changes within the same state and quality update the live cache without rewriting SQLite on every scan.

A replacement restore loads outstanding state on engine startup. Restart the gateway after replacing its journal. Merging imports history only and keeps local active occurrences authoritative. Journal backups include the full database. Shelving and acknowledgment routing remain deferred.

#### Remaining alarm features

- v1 omits high/low hysteresis; a value oscillating around a threshold can flap until optional clear thresholds are added.
- Notifications (email, webhook, SMS, MQTT publish) deferred to Phase 3+.

### 4.6 Historian (`crates/historian`)

- Subscribes to a configurable subset of tags ("logged" tags).
- Writes ordered batches to SQLite with key `(tag_id, ts_ms, sequence)`, optional driver timestamp, value and quality. [Optional gateway limits](historian.md#retention) apply to process history independently of alarm and audit retention.
- Read API: `read_history(tag, start, end, aggregation, max_points)` — aggregations: `raw, avg, min, max, sum, count, first, last`.
- Capacity planning is documented in [`historian.md`](historian.md). SQLite's file-format ceiling is 281 TB, but operational sizing should use the bytes/sample table, backup interval, and explicit retention policy.
- Downsampling: query-time only in v1. Continuous downsampling tables in v2.
- v2 backend: pluggable (Timescale, Influx, DuckDB).

### 4.7 Scripting Host (`crates/scripting`)

- Runs **CPython 3.11+** in a pool of managed **worker subprocesses**; the gateway does not embed the interpreter.
- Why subprocesses, not in-process: GIL contention would bottleneck many concurrent scripts; a script that segfaults a C extension would otherwise crash the gateway. Subprocess restart is cheap and keeps the gateway alive.
- IPC: stdin/stdout JSON-RPC between gateway and worker.
- Supported triggers include `on_tag_change` and [managed Linux application jobs](python-jobs.md) with `scheduled_job`. CL owns legacy timer and alarm completion. EB owns explicit UI-invoked jobs. View-open/close Python hooks remain deferred. Unsupported triggers must be reported explicitly.
- [Current Python API](../crates/scripting/README.md) supports tag reads and writes, logging, gateway time and tag-change callbacks. CL owns trigger and API coverage. Optional [SQLite connections](python-databases.md) serve granted scripts on Linux. External database and HTTP adapters remain deferred.
- Script source lives in the project. [On-demand jobs](python-on-demand.md) require a current authenticated account with a declared role. The gateway filters the catalog by role and maintains a queue per job ID. It validates the revision and [typed job parameters](python-on-demand.md#declare-typed-job-parameters) before queueing and restricts results, cancellation and [retained history](python-on-demand.md#search-private-job-history) to the caller. The private SQLite journal records acceptance and terminal states outside release snapshots. Interrupted jobs fail on recovery without replay. Scheduled jobs use a separate service identity.
- A [shared calculation pool](python-capacity.md#configure-calculation-limits) admits due scheduled invocations and the head of each on-demand job and report queue in permit request order. Linux enforces per-process CPU and address space budgets. Authorized administrators can inspect aggregate capacity.
- Scheduled jobs run serially per worker with deadlines and owner cancellation in live mode. A [private SQLite journal](python-jobs.md#inspect-schedule-history) stores deadlines, attempts and outcomes. Linux applies address-space limits and a fresh CPU timer per invocation. Subprocesses are not a security sandbox. EB owns jobs/report artifacts; EC owns optional reproducible environments. See the [project engineering plan](planning/project-engineering.md).

### 4.8 Project Store (`crates/project-store`)

- A **project** is the unit of authoring and deployment.
- Contents: views (HMI screen tree), tag definitions, alarm configs, driver configs, scripts, themes, assets (images, fonts).
- Current source format: `project.toml`, JSON artifacts, Python source and assets under `<project-store-root>/<project-id>/`. The target is a portable, versioned authoring directory; see the [agent authoring contract](planning/agent-authoring.md). Git is optional.
- Indexed by SQLite for fast metadata lookup.
- Current saves increment metadata versions and broadcast changes. Direct external file edits do not enter that save/event path.
- Target: validated source changes update a draft and Designer preview; runtime changes only on explicit atomic publication. File reconciliation, conflict handling and safe publication remain pending (DX/DY/DZ/DR).
- Export/import: `.owhmi` archive (zipped project directory) for moving between gateways.

[Screen revisions](screen-revisions.md) describe the opt-in SQLite overlay for published titles and static label text, including its backup and legacy editing limits.

#### Single-file saves

The project store creates an exclusive temporary file beside the destination, writes and syncs its contents, then renames it directly over the destination. On filesystems with atomic replacement, a reader opening an existing artifact sees the previous file or the complete replacement. A failed replacement leaves the previous file in place. The writer tries to remove only its own temporary file. After an interruption, loading a project ignores leftover staging files.

On Unix the store also attempts to sync the containing directory. Some filesystems reject this operation, and Rust's standard library has no portable Windows directory flush. A successful save therefore cannot guarantee that a rename survives sudden power loss on every platform. SQLite version updates and change notifications follow replacement. An interruption between those steps can leave metadata behind the file. Each file commits independently.

### 4.9 Auth (`crates/auth`)

- Local accounts use bcrypt passwords and JWT sessions. The built-in roles are `Administrator`, `Designer`, `Operator`, `Viewer` and [`DraftAuthor`](screen-revisions.md#give-an-agent-draft-access). Assign DraftAuthor alone for CLI screen review and staging on the configured project.
- Per-project role bindings and per-view ACLs.
- Gateway accepts `Authorization`-equivalent WebSocket query tokens (`?token=<jwt>`) after `auth.login`; every non-login, non-ping message is checked server-side.
- First run creates `admin` and logs a generated password once with `ROTATE THIS IMMEDIATELY`; `--admin-password` is for scripted bootstrap.
- Gateway startup requires a JWT signing secret from `--jwt-secret` or `OPENWEBHMI_JWT_SECRET`. Local development can opt into an ephemeral secret with `--dev-insecure`. To rotate a configured secret, set a new value and restart the gateway. Existing sessions must sign in again.
- All gateway modes require a separate persistent `OPENWEBHMI_AUDIT_HMAC_KEY` or `--audit-hmac-key`. See [audit history and one-way migration](deployment/gateway-data.md#audit-key-and-session-secret) before upgrading. Retain this key even when rotating the JWT secret.
- By default, five password failures within 60 seconds start a 60-second lockout for the source IP and username pair. The gateway records the start of the lockout in the audit log and clears prior failures on successful verification. Configure the threshold with `--login-max-attempts` and both durations with `--login-lockout-secs`. The gateway uses the TCP peer address and stores this state in memory.
- The WebSocket listener defaults to 50 concurrent connections (`--max-connections`), including handshakes. It accepts incoming messages and frames of up to 4 MiB (`--max-message-bytes`) and up to 2,048 active subscriptions of all kinds per connection (`--max-subscriptions-per-connection`). With authentication enabled, a client has 30 seconds to complete TLS, the WebSocket upgrade, and sign-in (`--handshake-timeout-secs`). A valid session token in the upgrade request counts as sign-in.
- For authenticated sockets the gateway uses the remaining signed token lifetime, including during idle periods. At expiry it stops accepting new requests, attempts an `auth.required` notification and closes with policy code 1008. A disconnect cannot undo a request already dispatched. Reauthenticate and check current state before acting again.
- Changing roles or resetting a password through the gateway increments the account's stored session revision. Deleting the account removes its identity. These changes end that account's open sessions with the same sign-in prompt. WebSocket reconnects and authenticated HTTP requests check the account ID, roles and revision. Restoring a role does not revive an older token. Live notifications apply to updates through the same gateway. External SQL edits or changes from another process do not signal open sockets. Existing databases and tokens start at revision zero on upgrade. Rotate the signing secret when restoring an older account database to prevent reuse of tokens from that snapshot.
- TLS-only on production deployments (TLS terminated by gateway via `rustls`). `--tls-cert` and `--tls-key` must be supplied together; keep private key files readable only by the gateway process. `scripts/dev-self-signed-cert.sh` exists for local smoke tests only.
- The backup endpoint shares the WebSocket TLS configuration. Restore checks the Administrator bearer token from the request headers before reading the archive. `--backup-max-bytes` limits the compressed restore request and defaults to 256 MiB.
- v2+: OIDC / SSO, AD/LDAP, audit log export.

### 4.10 Browser engineering tools (`apps/designer`)

Designer remains the browser client for snapshot preview, catalog inspection and existing form-based configuration. Its gateway operations use the shared WebSocket protocol and the authenticated role. A connected save can affect the gateway.

Prioritize three review paths alongside the CLI.

- **Simulation** renders the candidate with synthetic inputs using the runtime component library. Passive preview must never execute scripts or issue device commands.
- **Inspection** shows the binding, value, units, quality, source and freshness. EZ requires a distinct gateway-enforced read-only session with explicit loss of data.
- **Review** associates the rendered result with the source revision. DZ preserves conflicting edits. DR and ED validate authorization, target and revision before publication or rollback.

These are targets. Preserve form and script compatibility while deferring new graphical editing tools, a standalone IDE and desktop packaging.

#### 4.10.1 View schema v1

Views are stored as a tree, not a flat component list. A `Container` component owns child components and defines their relative layout. Component ids are unique within a view; the same id may appear in different views.

```json
{
  "id": "home",
  "title": "Home",
  "schema_version": 1,
  "root": {
    "id": "root",
    "kind": "Container",
    "props": {},
    "bindings": [],
    "children": []
  }
}
```

Each component has `id`, `kind`, loose JSON `props`, ordered `bindings`, and `children`. `props` remains untyped at the storage/protocol layer; the component library and designer validate it against each component's `propsSchema`. Bindings are ordered, and if multiple bindings target the same prop, the last binding wins. Binding sources are `tag`, `constant`, and a Phase 3 placeholder `expression`.

### 4.11 HMI Runtime (`apps/runtime-web`)

A React SPA loaded from the gateway HTTP endpoint. On boot:
1. Auth (login form or session cookie).
2. Fetch current project metadata (active version).
3. Open WebSocket; subscribe to current view.
4. Render component tree; subscribe to bound tags.
5. As user navigates, mount/unmount views → subscribe/unsubscribe tags.

Standard tag controls use `tag.write` by default. The gateway requires the session to have write permission and an open view that admits its roles and explicitly exposes the configured tag through a write control. Closing the view removes that grant. Project artifact changes invalidate the cached policy before the next write. A requested write and the observed PLC state are separate.

The opt-in [machine command profile](machine-commands.md) replaces WebSocket
tag writes with audited, single-use named actions. A driver acknowledgement
and the independently observed machine state have separate meanings.

### 4.12 Component Library (`packages/component-library`)

- Standard React components: `Label, Button, ValueDisplay, Indicator, Gauge, Trend, AlarmTable, NumericInput, Image, Container, ToggleSwitch`, etc.
- Each component declares: `propsSchema` (JSON schema, drives the property panel), `defaultProps`, `render` (runtime), `designerRender` (with adornments), `bindableProps` (which props accept tag bindings).
- Plugin packages publish additional components; designer discovers them via package manifest.

## 5. Data flow

### 5.1 Live tag read (PLC → screen)

```
PLC ─ EtherNet/IP ─▶ driver-rockwell ─▶ TagStore.publish(path, value, quality)
                                          │
                                          ├─▶ Historian (logs if tag is logged)
                                          ├─▶ AlarmEngine (evaluates conditions)
                                          ├─▶ Scripting (fires on_tag_change handlers)
                                          └─▶ WS subscribers (HMI clients) ─▶ React render
```

### 5.2 Operator write (screen → PLC)

The diagram shows the raw write path. With machine commands enabled, the gateway blocks raw tag writes. A named action uses a single-use offer scoped to a socket, authorization checks, an audit record and a driver connection with a deadline. Driver acceptance alone cannot establish the physical outcome. Each offer captures a generation for each eligible equipment prefix. Claiming a dispatch invalidates competing offers for that equipment. Authorized stations follow retained decisions with `command.watch` and resolve a specific ID with `command.lookup`. Both paths are read-only. Actual state comes from a separate tag subscription. See [machine commands](machine-commands.md).

Each live subscription owns a [bounded raw write queue](gateway-drivers.md#raw-writes-across-reconnects). Disconnect discards pending entries. The gateway reports a failed audit result for a discarded write and reports uncertainty if dispatch started before the driver reply was lost. Controller interlocks and sequencing stay in the PLC.

The gateway routes [Python writes](gateway-drivers.md#python-write-targets) to an explicit `mem/` path or a known driver. Bare names and unregistered drivers raise a worker error and leave the tag store untouched. Only driver completion can establish a successful driver audit result.

```
Click ─▶ tag.write WS message ─▶ Gateway authorizes (role + ACL)
                                  │
                                  ▼
                              Gateway routes to driver
                                  │
                                  ▼
                          driver-rockwell writes via EtherNet/IP
                                  │
                                  ▼
                          PLC echoes / next poll → §5.1 propagates new value
```

### 5.3 Project change (accepted target; implementation pending)

```
Designer / terminal editor / agent
             │
             ▼
versioned source → validate + reconcile against base revision
                              │
                    accepted draft → Designer preview
                              │
                    explicit authorized publish
                              │
                    immutable published revision → runtime
```

Current save/change events do not provide this draft boundary. DR owns publication;
DX/DY/DZ own portable source, CLI and external-edit synchronization. See the
[authoring contract](planning/agent-authoring.md) for local/remote flows and conflicts.

## 6. Failure modes & resilience

| Failure | Behavior |
|---|---|
| Driver disconnect | Tags become `bad` and retain the previous observation when available. A diagnostic before the first sample cannot activate or clear an alarm. |
| PLC slow / busy | Timeout behavior varies by driver. An open connection alone cannot establish signal freshness. |
| Driver Rust panic (`panic = "unwind"`) | Supervisor catches, marks driver `Faulted`, restarts with backoff. Gateway stays up. |
| Driver native fault (segfault, FFI abort, `unsafe` UB, `panic = "abort"` build) | Gateway process terminates. Recovery is the OS-level supervisor's job (systemd, Docker, k8s). On restart, clients reconnect and resubscribe. |
| Script error | Caught by worker; written to script log; tag value unaffected. Worker process restarts on segfault. |
| Gateway crash | Runtime reconnects and resubscribes. Windows simulation verified separate alarm trips across restart with competing operators. Committed command decisions survive reopening the audit store within retention. A missing decision leaves the outcome unknown. Runtime never automatically resends a named action. A multi-session crash during dispatch remains untested. |
| Client disconnect | The gateway releases the session's subscriptions. Project driver polling runs independently of the browser count. |
| Project save failure | [Single-file saves](#single-file-saves) preserve the prior artifact if replacement fails. Restore a backup for corruption discovered after replacement. |

### Gateway observability

Add `--observability-bind` to the gateway command to listen on
`127.0.0.1:9090`, or supply an address such as `--observability-bind 127.0.0.1:9105`.
Omitting the flag leaves the listener off. These pull endpoints use plain HTTP
without authentication, separate from WebSocket and backup traffic even when
TLS is enabled. Keep them on loopback or restrict access to a trusted monitoring
network. Portable mode requires loopback. A bind failure logs a warning and
leaves the gateway running.

| Request | Result |
|---|---|
| `GET /health` | 200 `ok` while the process serves requests. |
| `GET /readyz` | 200 `ready` when the tag store lock is healthy, all running driver sessions are connected and the active project metadata index is readable. A 503 names the first unavailable subsystem, `tag_engine`, `driver` or `project_store`. |
| `GET /metrics` | Prometheus text version 0.0.4, with anonymous numeric samples and no tag paths, values or project identifiers. |

Use liveness for process restarts. A simulator started without a project store
can serve traffic while reporting `503 project_store`. An empty store can be
ready. Only drivers with mapped tags and the read-only input monitor take part
in connection checks. Individual signal freshness and quality require separate
checks. Readiness can temporarily fail during a release switch, when all four
index checks are busy or when an index read exceeds two seconds. The listener
allows 32 concurrent requests with a five-second deadline each.

| Metric | Meaning |
|---|---|
| `openwebhmi_websocket_connections` | Active WebSocket connections |
| `openwebhmi_subscriptions` | Active subscriptions across those connections |
| `openwebhmi_tag_updates_total` | Recorded snapshots since store creation, including invalidations |
| `openwebhmi_driver_connected{slot="0"}` | One sample per supervised driver, 1 connected or 0 disconnected. Slots start at zero in driver ID order and can change with the configuration. |
| `openwebhmi_tag_messages_dropped_total` | Full outgoing tag queue events plus updates skipped due to broadcast lag. Intermediate samples coalesced during recovery are excluded. |

Use `--log-format json` or `OPENWEBHMI_LOG_FORMAT=json` for one JSON object per
tracing event on standard output. Existing log filters still apply. The default
is `human`. Keep logs private. In JSON mode, first-run credentials and portable
startup instructions go to standard error. Keep that stream separate from the
JSON collector.

## 7. Security boundaries

- **Gateway is the trust boundary.** All PLC writes go through gateway authorization — no client talks to a PLC directly.
- **Drivers are trusted code** (in-process). Community drivers must be vetted before being recommended.
- **Scripts require trust.** Workers can use host resources and request gateway writes. Timeouts and process restart limit failures. OS resource limits and fine-grained grants remain work for the platform.
- **Operators are untrusted.** The gateway checks the session's write permission and the stored policy for its open views before routing an operator write. Project scripts use their separate audited write path.
- **Wire transport:** TLS via rustls in production. WSS + HTTPS only.

## 8. Out of scope for v1.0

(See §1's v1.0 scope envelope for positive bounds.)

- Mobile apps / native iOS/Android runtime.
- Redundant / failover gateways.
- Cluster / horizontal scale (single gateway only).
- Loads above the v1.0 envelope: > 50,000 live tags or > 50 concurrent runtime clients per gateway.
- MES-grade workflow engine (recipes, batch, OEE, traceability — Phase 5+, year-2 conversation).
- Vision-style desktop runtime client (web-only in v1; Tauri-based desktop runtime is post-1.0).
- Real-time control loops (we do supervisory control, not deterministic real-time).
- Safety-rated functions (we are *not* IEC 61508 / SIL-rated).
- SSO / AD / LDAP / OIDC (post-1.0; v1 is local users + JWT).
- Multi-tenant gateway (one gateway hosts one project's data; multi-project isolation is post-1.0).

## 9. Open architectural questions

Tracked in `wiki/architecture/` as they arise. Initial list:

- Per-tag ACLs remain a possible extension to the open-view write policy.
- Git is optional source collaboration; gateway publication metadata remains authoritative (DX/DR).
- Component plugin trust: signed packages vs informal allowlist.
- Disconnected source editing/validation is accepted in the [agent authoring plan](planning/agent-authoring.md). Local preview and revision-checked remote submission need DX/DY/DZ/DR implementation; browser filesystem APIs are not required.
- Multi-tenant gateway: should one gateway host multiple isolated projects, or is one-gateway-per-project the model?

## 10. Naming

- Repo & project: **OpenWebHMI**.
- Gateway binary: `owhmi-gateway`.
- Designer app: `OpenWebHMI Designer`.
- File extension for project archive: `.owhmi`.

These can change before 1.0 if a better identity emerges.

---

See also: [`docs/roadmap.md`](roadmap.md), [`docs/feature-matrix.md`](feature-matrix.md), [`docs/contributing.md`](contributing.md), [`wiki/`](../wiki/).

## 11. Accepted engine and delivery revision (2026-09-27)

The [engine and capacity plan](planning/engine-and-capacity.md) is authoritative
for the accepted extraction, workload profiles and release gates. Pure domain
code uses std/core; async services use narrow Tokio features; storage, protocol,
HTTP, drivers and Python are adapters. The gateway and an independent host must
consume the same public Rust engine API. No process-global services or mandatory
listeners belong in that API. Preserve the AGPL engine / MPL wire-policy boundary.

Axum/Hyper replaces custom HTTP parsing behind the existing JSON/WebSocket API.
Commands, event delivery, snapshots/gaps and read models get explicit contracts;
this does not require distributed CQRS, event sourcing or a broker. SQLite stays
the default while its Medium history workload is benchmarked before release.

Browser verification uses the shared renderer. Host
capabilities sit behind adapters. Draft saves use revision checks; publishing is
a separate atomic operation with rollback, audit and a paired runtime migration.
Until that work lands, existing saves/hot reload must not be represented as safe
draft/publish behavior. Native packaging remains optional, and responsiveness is
measured independently from gateway throughput.

The Designer and external terminal agents are peer authoring clients of a documented
project contract. DX/DY/DZ add portable source, offline validation, a thin Rust CLI
and conflict-aware draft synchronization; DR remains the publication authority.
No mandatory AI provider, model SDK or MCP server belongs in the engine or gateway.
Agent-assisted HMI/SCADA engineering includes creating layouts, bindings, controls,
alarms, trends and scripts, then validating and inspecting the rendered preview
before engineer review and explicit authorized publication. Preview feedback must
identify the candidate revision. A deferred optional MCP adapter may expose these
same authoring services while preserving their authorization and revision checks;
see the [authoring workflow and acceptance scenario](planning/agent-authoring.md).

## 12. Project engineering revision (2026-09-29)

The [project engineering plan](planning/project-engineering.md) owns the shared
source and CLI workflow, application scripting and deployment contracts.
Engine extraction primarily supports internal modularity and replaceable adapters;
the independent host remains proof. AGPL-compliant reuse is accepted without a
third-party product SDK commitment. Pure domain code targets std/core only.

All supported authoring configuration is text, with binary assets referenced by
relative path. DX/DY scaffold a Git-ready directory; DZ preserves valid external
edits and detects concurrent conflicts. Ordinary interface behavior uses bindings
and built-in actions. Custom TS components and scoped CSS follow one paired
Designer/runtime contract; arbitrary HTML/JS view execution and XML are not added.

Each HMI application may use its own local Git repository, independent of the
platform repository. Team members work in separate clones/branches and review
source with validation and preview evidence on GitHub or another Git host.
Provider-neutral instructions and offline CLI/CI support external coding agents;
Git operations never implicitly publish. The
[team workflow and two-developer fixture](planning/project-engineering.md#team-repositories-and-agent-friendly-collaboration)
remain implementation work under DX/DY/DZ and ED/DR.

Optional CPython services run event handlers, scheduled jobs and read-only UI-invoked calculations on Linux.
PDF/CSV artifacts have authenticated download/expiry; EC prepares pinned environments
explicitly per target. Python is absent from minimal builds and never executes on
project open or passive preview. Named local database access is Phase 5 (EE).

ED supplies target profiles, compatibility/dependency preflight, offline packages,
setup guidance and post-publish readiness. DR alone controls atomic activation and
rollback. Gateway installation/upgrades remain distinct from project publication;
remote OS provisioning is deferred. Agents use the same commands and permissions.

DV evaluates shared Tauri UI performance independently on macOS, Windows and Linux.
Native UI remains an optional scoped follow-up after measured optimization, with
unchanged engine/project contracts and continued browser support.
