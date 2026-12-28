# Gateway driver selection and subscription health

The gateway reads each project's `[[drivers]]` entry, selects by `type`, and passes the nested configuration to that driver. Drivers without mapped tags are skipped. Keep connection names distinct and match the tag path prefix to the driver ID. The browser simulation runs independently of gateway drivers.

| Project type | Adapter | Evidence and boundaries |
|---|---|---|
| `rockwell` | EtherNet/IP | [Cell 1 bench](../examples/projects/cell1/README.md) passed 59 signals, six commands and three cable pulls. |
| `opcua` | OPC UA client | Local trust rejection and encrypted read, cleanup, namespace aliases and gateway recovery. [Cell 1 bench](../examples/projects/cell1-opcua/README.md) passed 53 read-only signals and three cable pulls. |
| `modbus` | Modbus TCP or RTU | TCP simulator alongside OPC UA. [Cell 1 hardware](../examples/projects/cell1-modbus/README.md) passed 53 read-only signals using FC02 and FC04. Serial hardware untested. |
| `mqtt` | MQTT and Sparkplug B | [Cell 1 loopback demo](../examples/projects/cell1-mqtt/README.md) covers 53 JSON fields and TCP recovery. Broker loss degrades all cached values. Invalid payloads affect individual mappings. |
| `ads` | TwinCAT ADS | [Cell 1](../examples/projects/cell1-ads/README.md#validation) verified 56 tags, Start, Stop, Reset alarm and three process recoveries with the Windows router and Usermode Runtime. Physical Cell 1 hardware remains untested. |

## Python write targets

`system.tag.write` uses the first path segment to select a destination.
Use the exact driver ID from the project. The remainder of a driver path
is the native address, including any additional slashes.

```python
# In a gateway script, keep a computed display value in process memory.
system.tag.write("mem/line1/display_speed", 12.5)
```

| Target | Gateway behavior |
| --- | --- |
| `mem/line1/display_speed` | Publishes a Good sample in the gateway tag store. No driver receives a write. |
| `rockwell-1/Setpoint` | Enqueues a write when the configured driver has a live subscription and queue space. |
| `rockwel-1/Setpoint` with no matching driver | Raises `RuntimeError` with `unknown driver 'rockwel-1'` and leaves existing data unchanged. |
| `Setpoint`, `mem/` or `mem//speed` | Raises `RuntimeError`. Memory names require nonblank segments. |

When upgrading, move intentional memory values and their readers to the same
`mem/...` path. Check spelling before changing a rejected path. Projects
that declare scripts reserve `mem` and driver IDs starting with `mem/`.
Rename conflicting drivers and update their references before loading.
Projects without scripts retain their existing driver naming rules.
The memory namespace applies to gateway scripts. WebSocket `tag.write` still
requires a driver.

With auditing enabled, a rejected request records one failure with the
requested path, value and reason. A memory write records success immediately.
For known drivers, the gateway defers the audit result until completion or
discard. A normal return to Python means the queue accepted the request.
Verify actual feedback separately.

Run the worker and sink checks from the repository root with Python configured.

```powershell
cargo test --locked -p openwebhmi-gateway --all-features --lib script_namespace
cargo test --locked -p openwebhmi-gateway --all-features --lib script_writes
cargo test --locked -p openwebhmi-gateway --all-features --lib known_script_write
```

## Raw writes across reconnects

A known driver accepts raw writes only while its subscription is live. Each
subscription has its own 64-entry FIFO. A full queue returns `tag.write.busy`.
An offline driver returns `tag.write.failed`. Disconnect discards the old
queue when the driver subscription ends, even for a brief interruption.
An [MQTT broker reconnect](#mqtt-broker-recovery) can keep that subscription
alive. Check current feedback before issuing a fresh write.

Runtime shows a dismissible alert with the path and reason. If the browser
loses its gateway connection, Runtime declines the write locally. For a path
the browser subscribes to, it also rejects writes until that path has a
Good reading. An update on another path cannot clear this condition.
Write-only paths have no such feedback check. Runtime never replays the
rejected request.

With auditing enabled, the gateway records a failed write for an offline
request or an entry discarded before dispatch. For a dispatched write, success
means the driver returned success. The PLC may have received a write even
when the reply was lost. Check feedback if the outcome is unknown. A script's
enqueue return only indicates admission. The audit result arrives separately.
Last sampled numeric values retain their type when quality goes Bad.

These rules apply to raw writes to known drivers. The
[machine command profile](machine-commands.md) disables raw WebSocket writes.

Run the loopback regression from the repository root.

```powershell
cargo test --locked -p openwebhmi-gateway --all-features --lib raw_write
cargo test --locked -p openwebhmi-gateway --all-features --lib offline_script_write
cargo test --locked -p openwebhmi-gateway --all-features --lib rejected_write_and_disconnect
```

The Modbus test drops a TCP connection and tries to set a coil while offline.
It waits for a different coil to change after reconnect before verifying
that the first coil stayed clear. No plant address is required.

## Monitor signal freshness

For a periodic driver, set `freshness_timeout_ms` under its existing `[drivers.config]`. This example expects a poll every 250 ms and tolerates 1.5 seconds of silence. Choose a margin above the longest normal scan including retries and shared requests.

```toml
[[drivers]]
id = "cell"
type = "modbus"

[drivers.config]
transport = "tcp"
host = "127.0.0.1"
port = 5502
poll_rate_ms = 250
freshness_timeout_ms = 1500
```

Omitting the option disables expiry. Supply a positive integer in milliseconds within the platform timer range. Leave it unset for change-only sources such as MQTT or event subscriptions unless they guarantee periodic refreshes. Use independent connection health or a heartbeat for those sources.

- The first good sample starts a monotonic timer for its address. Aliases share the deadline. Every good sample renews it, even when the value is unchanged. Repeated replies from a frozen PLC can therefore look healthy.
- Silence produces one `stale` transition. A failed read or lost connection produces `bad`. Both retain the last typed observation and driver timestamp when available. Before the first observation a failure can carry a diagnostic string. Always check quality before using the value.
- A good sample restores quality, even at zero. Ending the acquisition subscription drops its timers. After gateway restart the live cache starts empty. Driver clock skew cannot move a deadline. PLC interlocks remain responsible for machine safety.

In a WebSocket tag update, `ts` records the gateway observation in Unix milliseconds. The optional `driver_ts_ms` identifies the driver's observation. ADS notifications use the [device timestamp](https://infosys.beckhoff.com/content/1033/tcadsdll2/12444778123.html) when valid and local driver time otherwise. A missing BOOL payload or a mismatched notification size produces Bad quality. An explicit zero byte is a valid false reading.

Before a bound signal arrives, the Runtime shows `UNAVAILABLE`. A Value Display can show the last number alongside `STALE` or `BAD`. Gauge, Progress Bar and Indicator replace the reading with the quality label until a good sample arrives.

To reproduce a silent interval on an open TCP connection, run the following simulator test. It advances virtual time between polls. An existing browser protocol client and a late subscriber both see the same false coil go stale and recover.

```sh
cargo test --locked -p openwebhmi-gateway --features sim-tests --test phase1_e2e modbus_freshness
```

For process restart and history checks, use Node 24 from the repository root. The optional browser run repeats the process checks and requires Chrome and the installed Runtime workspace dependencies.

```sh
cargo build --locked --bin openwebhmi-gateway --bin sim-modbus
node scripts/verify_freshness.ts
node scripts/verify_freshness.ts --browser
```

The fixture uses temporary gateway data, generated credentials and loopback ports. It holds replies for two Modbus connections while both remain open. Only the driver with expiry enabled should go stale. The reference driver demonstrates the default policy for silence. Both drivers poll a simulator. The browser run also stops the simulator and checks that both readings become Bad.

## MQTT broker recovery

After an established broker connection fails, the MQTT driver marks cached
readings Bad and retries after one second. The gateway subscription can
remain `connected` during this interval. Check each signal's quality in
Runtime. The Cell 1 Overview shows **Data unavailable** during broker loss.
A bound Value Display shows `UNAVAILABLE` before its first sample and
`BAD` for a failed reading. A Good zero is displayed as a number.

The driver subscribes again after the broker handshake. Each mapping needs
a valid publication to return to Good. A retained message can supply that
publication, so check the source timestamp or heartbeat if freshness matters.
If only one field remains Bad, check its payload type and JSON path. After
reconnect, Sparkplug aliases require a new birth message.

An accepted MQTT write can still be queued in the client during broker loss
and reach the broker later. Check independent device feedback before retrying.

The [Cell 1 test](../examples/projects/cell1-mqtt/README.md) checks recovery
of 53 mappings over loopback TCP. It requires no external broker.

```sh
cargo test --locked -p openwebhmi-driver-mqtt --features sim-tests --test integration cell1_recovers_all_signals_after_tcp_loss
```

## PackML recovery on loopback

Use the source checkout with Node 24, workspace dependencies and Chrome.
Set `STATION_CHROME` if Chromium is installed elsewhere. Run from the
repository root.

```sh
cargo build --locked -p openwebhmi-gateway
pnpm --filter @openwebhmi/runtime-web build:packml
node examples/projects/packml-ads/packml_ads.ts --check
node scripts/verify_packml_recovery.ts
```

The first Node command checks the kit's source and mapping offline. The
second serves the built Viewer and starts a temporary gateway with a local
ADS/TCP test peer. It takes no target arguments. The gateway reads the
uploaded array symbol and subscribes to the 21 indexed DINT status words
using `ads_rs_tcp`. The peer uses the offline carton model to supply selected
states. The test leaves the kit's TwinCAT router configuration unchanged.

| Observation | Expected Viewer behavior |
|---|---|
| Stopped with zero cartons | Show zeros and leave yield undefined. |
| Execute, Held, Execute | Retain three accepted cartons across the hold. |
| Heartbeat stops changing for more than three seconds | Show Unavailable and hide the counters even while ADS is connected. |
| ADS disconnects | The active Viewer and a new subscriber receive Bad quality on all 21 words. The screen hides the last counts. |
| Two cartons finish during the outage | After fresh measurements and a changing heartbeat, show Complete, four accepted, one rejected and 80.0% yield. |
| The next seal passes | Show five accepted and one rejected. |
| Second interruption with a simulated counter restart | Show Unavailable, then Stopped with zero counts. |

The check also rejects write requests at the peer and compares the screen
with an independent WebSocket subscriber. The gateway can retain the last
number on a Bad sample. Treat it as unavailable. These results cover the
loopback transport and read-only Viewer. They do not establish PLC scan
timing, physical equipment behavior or recovery through the Windows
TwinCAT router. For the separate router workflow see the
[PackML kit](../examples/projects/packml-ads/README.md).

## ADS notifications and integer limits

With `backend = "ads_rs_tcp"`, one receiver per ADS client routes notifications
by handle. Overlapping subscriptions can receive their own updates while an
old subscription is being replaced. On Windows, `auto` prefers the local
TwinCAT router when available. That backend uses separate DLL callbacks.
The [Cell 1 router checks](../examples/projects/cell1-ads/README.md#validation)
cover a different path from the TCP receiver tests.

If the gateway reports `duplicate active ADS notification handle`, check
whether multiple runtime ports share the TCP client. The client receives
the handle without the source port. An ambiguous registration stops all
notifications on that client until it reconnects.
Configure separate driver IDs for the conflicting ports and update their
tag mappings.

Check the symbol type before entering a setpoint. The ADS driver accepts
these integer ranges on both backends.

| Width | Signed | Unsigned |
|---|---|---|
| 8 bits | `SINT` −128 to 127 | `USINT` 0 to 255 |
| 16 bits | `INT` −32,768 to 32,767 | `UINT` 0 to 65,535 |
| 32 bits | `DINT` −2,147,483,648 to 2,147,483,647 | `UDINT` 0 to 4,294,967,295 |
| 64 bits | `LINT` −2⁶³ to 2⁶³ − 1 | `ULINT` 0 to 2⁶³ − 1 |

The gateway represents integers as signed 64-bit values. A larger `ULINT`
reading produces Bad quality. Browser controls use JavaScript numbers.
Keep exact integer inputs within ±9,007,199,254,740,991.

For example, the driver rejects 70,000 for an `INT` before sending a symbol
write. The gateway marks the mapped feedback Bad. Runtime can show the
generic `driver write failed, outcome unknown` alert. Check the gateway's
`driver write failed` warning for the address, requested value and target type. Confirm
the range error and wait for Good feedback before submitting a correction.

```sh
cargo test --locked -p openwebhmi-driver-ads notification_
cargo test --locked -p openwebhmi-driver-ads symbols::tests
```

## Verify shared Modbus reads

Run the following from the checkout root. The test uses a single simulated coil, the real Modbus TCP driver and separate WebSocket clients on ephemeral loopback ports. It advances Tokio time between scans while allowing real network I/O during each exchange.

```sh
cargo test --locked -p openwebhmi-gateway --features sim-tests --test phase1_e2e modbus_polling_is_shared
cargo test --locked -p openwebhmi-gateway --test integration tag_stream
```

Three Windows debug runs verified one startup read and zero extra reads when adding subscribers. The simulator counted three FC01 requests for three scan intervals with one client and three more for three intervals with ten clients. Every reader received the coil value and good quality. This checks fan-out for one address. It supplies no latency, physical controller or plant capacity measurement.

The separate WebSocket tests exercise an empty path, a snapshot larger than the 256-message outbound queue, lag recovery and resubscription. Under pressure the gateway can skip intermediate samples to restore the latest state. Alarm occurrences and history need their own delivery guarantees.

## Reproduce Modbus TCP recovery

Run these from the checkout root. Both tests use loopback and ephemeral ports. No controller or serial adapter is required.

```sh
cargo test --locked -p openwebhmi-driver-modbus --features sim-tests
cargo test --locked -p openwebhmi-gateway --lib --features sim-tests modbus_silent_socket_marks_bad_then_resubscribes
```

The gateway test leaves the first TCP socket open without responding. After the configured 250 ms request deadline the coil reports Bad. A fresh connection reads `1/coils/0` as Good and true from the simulator.

In a Modbus project, set `host` to a hostname or IP address. The default `connection_timeout_ms` of 5000 covers DNS and TCP connection attempts together. The default `request_timeout_ms` of 2000 covers one request including the shared client wait. The default `poll_rate_ms` of 250 sets the polling interval. A timed-out write has an unknown outcome. Verify device feedback before issuing another command.

## Reproduce the mixed project test

Run from the repository root with the pinned Rust toolchain. The test starts both simulators on local ephemeral ports, creates a disposable project and starts the gateway's project driver loop. No PLC or external broker is required.

```sh
cargo test --locked -p openwebhmi-gateway --all-features --lib project::tests::opcua_project_keeps_healthy_node_live_and_marks_loss
```

The project maps the pressure node to two paths. A malformed address reports Bad independently. The simulator changes pressure from 12.5 to 8.25. On simulator shutdown the OPC UA paths report Bad, the driver reports disconnected and retries, and Modbus continues delivering its coil value. After restart on the same endpoint both pressure paths return Good and read 6.75. The gateway also receives both `i=2259` and `ns=0;i=2259` for the same server state. This test covers the gateway tag store. Authentication, browser delivery and physical equipment require separate validation.

For a scratch OPC UA project, use the endpoint printed by `cargo run --locked -p sim-opcua -- --bind 127.0.0.1:0`. Replace placeholders with the simulator's endpoint and namespace index. Use a private local scratch folder for PKI.

```toml
[[drivers]]
id = "ua"
type = "opcua"
[drivers.config]
endpoint = "opc.tcp://127.0.0.1:<port>/"
security_policy = "None"
message_security_mode = "None"
sampling_interval_ms = 250
pki_dir = "./local-simulator-pki"
```

```json
[{"path":"ua/pressure","driver":"ua","address":"ns=<index>;s=Pressure"}]
```

## OPC UA security and migration

New and existing connections without explicit settings request `Basic256Sha256` with `SignAndEncrypt`, `trust_server_certs = false` and `verify_server_certs = true`. The simulator above is an isolated, anonymous exception. Old projects using an unsecured simulator must explicitly select both None fields. The client rejects mixed modes and requires encryption, certificate verification and preconfigured trust for username authentication.

For a secured endpoint, omit both None fields. Arrange peer trust with the server administrator using the site's approved process and a dedicated PKI directory. Check each peer's identity independently before approving its public certificate. Keep private keys and credentials outside project source control. See [OPC UA Part 4, service behaviours](https://reference.opcfoundation.org/specs/OPC-10000-4/6).

For a soft PLC on the gateway host, `connect_via_loopback = true` under `[drivers.config]` routes discovery and session traffic to 127.0.0.1 at the configured port. Keep the advertised hostname in `endpoint` for certificate validation. This option defaults to false. Leave it off for remote controllers.

```sh
cargo test --locked -p openwebhmi-driver-opcua --all-features
```

The secure loopback test first rejects an untrusted peer, then exchanges fixture certificates and reads pressure over a signed, encrypted channel. The separate mixed project test uses anonymous simulator mode. Dropping a stream requests deletion of its subscription, which removes its monitored items on the test server. If the connection is already gone, server-side expiry can still be necessary. Validate against the intended server, including identity rejection, certificate rotation, long-duration reconnects and subscription counts. No physical PLC or 24-hour soak has been verified.

## Diagnostic behavior

- Watch `system/drivers/<id>/status` for connecting, connected, disconnected, or a terminal unknown-type error. Connected describes the subscription, not every mapped address. Known driver connection and subscription errors retry with the supervisor's jittered exponential backoff from 250 ms to an 8 s base cap. A good update resets the delay.
- A tag sample carries its own quality. A bad address does not by itself restart a device. Rockwell group read failures end the stream after the final bad samples. The default poller distinguishes address errors from I/O loss. Native subscriptions signal loss by ending their update streams. The supervisor-facing event stream converts termination into Disconnected.
- Unknown types with mapped tags stop without falling back to Rockwell. Inspect invalid configurations using the driver logs. A stalled transport that never closes its stream can still require driver-specific timeouts. A disconnected driver cannot establish whether an earlier command took effect.
