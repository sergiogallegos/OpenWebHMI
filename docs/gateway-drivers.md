# Gateway driver selection and subscription health

The gateway reads each project's `[[drivers]]` entry, selects by `type`, and passes the nested configuration to that driver. Drivers without mapped tags are skipped. Keep connection names distinct and match the tag path prefix to the driver ID. The browser simulation runs independently of gateway drivers.

| Project type | Adapter | Evidence and boundaries |
|---|---|---|
| `rockwell` | EtherNet/IP | Loopback simulator and scripted group events. Hardware commissioning pending. |
| `opcua` | OPC UA client | Local simulator with a malformed address and a valid pressure node. Security hardening pending. |
| `modbus` | Modbus TCP or RTU | TCP simulator, including operation alongside OPC UA. Serial hardware untested. |
| `mqtt` | MQTT and Sparkplug B | Local broker adapter tests. Broker loss differs from an invalid payload. |
| `ads` | TwinCAT ADS | Routing and mock notification tests. Native router behavior and hardware unverified. |

## Reproduce the mixed project test

Run from the repository root with the pinned Rust toolchain. The test starts both simulators on local ephemeral ports, creates a disposable project and starts the gateway's project driver loop. No PLC or external broker is required.

```sh
cargo test --locked -p openwebhmi-gateway --all-features --lib project::tests::opcua_project_keeps_healthy_node_live_and_marks_loss
```

The project maps the pressure node to two paths. A malformed address reports Bad independently. The simulator changes pressure from 12.5 to 8.25. On simulator shutdown the OPC UA paths report Bad, the driver reports disconnected and retries, and Modbus continues delivering its coil value. The test exercises the gateway tag store. It does not test authentication, browser delivery, successful reconnection to a restarted server or physical equipment.

For a scratch OPC UA project, use the endpoint printed by `cargo run --locked -p sim-opcua -- --bind 127.0.0.1:0`. Replace placeholders with the simulator's endpoint and namespace index. Use a private local scratch folder for PKI.

```toml
[[drivers]]
id = "ua"
type = "opcua"
[drivers.config]
endpoint = "opc.tcp://127.0.0.1:<port>/"
sampling_interval_ms = 250
pki_dir = "./local-simulator-pki"
```

```json
[{"path":"ua/pressure","driver":"ua","address":"ns=<index>;s=Pressure"}]
```

**OPC UA test boundary.** The current client uses security policy None and skips server certificate verification. Use an isolated anonymous simulator. Keep credentials and production endpoints out of these examples. Certificate trust, secure modes and subscription cleanup require additional work before deployment.

## Diagnostic behavior

- Watch `system/drivers/<id>/status` for connecting, connected, disconnected, or a terminal unknown-type error. Connected describes the subscription, not every mapped address. Known driver connection and subscription errors retry with the supervisor's jittered exponential backoff from 250 ms to an 8 s base cap. A good update resets the delay.
- A tag sample carries its own quality. A bad address does not by itself restart a device. Rockwell group read failures end the stream after the final bad samples. The default poller distinguishes address errors from I/O loss. Native subscriptions signal loss by ending their update streams. The supervisor-facing event stream converts termination into Disconnected.
- Unknown types with mapped tags stop without falling back to Rockwell. Inspect invalid configurations using the driver logs. A stalled transport that never closes its stream can still require driver-specific timeouts. A disconnected driver cannot establish whether an earlier command took effect.
