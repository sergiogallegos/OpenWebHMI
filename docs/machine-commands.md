# Supervisory machine commands

The opt-in gateway profile accepts equipment-qualified actions such as
`machine.start`. A trusted operator supplies a separate deployment JSON file
with `--machine-commands <policy.json>` alongside `--project <project.toml>`.
Keep that file outside writable project storage. The gateway reads it at startup.
The [sample policy](../examples/projects/automated-cell-1/commands.example.json)
and [matching view](../examples/projects/automated-cell-1/views/machine.json)
are fixtures for the loopback test below. They contain no plant endpoints.

## Scope

- This first implementation supports a single running, script-free project and
  a single active command view per connection. Enabling the policy rejects
  **all** WebSocket `tag.write` messages, including edits to unrelated setpoints.
  Without it, existing tag writes follow the normal view ACL. Named actions
  are disabled by default.
- Each entry maps a unique action to a specific view, explicit built-in roles,
  and three distinct Boolean tags on one driver. The project maps the logical
  tags to native addresses. Roles must have WriteTags. Include Administrator
  explicitly if intended. View ACLs also apply.
- The only request value is true. This is a request bit that the controller
  must clear. There is no timed reset, toggle, arbitrary operand or numeric
  setpoint API. The driver reads the request bit, feedback and permissive
  before dispatch. An asserted request, failed read, type mismatch or
  false permissive prevents a new write. The PLC owns interlocks, permissives,
  sequencing and safety. A supervisory stop is never an emergency stop.
- A matching MachineCommand must bind `permitted` and `actual` to the configured
  permissive and feedback. A widget confirmation is local UX. Server-enforced
  signatures, reasons and numeric ranges remain outside this implementation.

## Request lifecycle

1. Opening a matching authorized view issues `command.ready` with a fresh
   single-use request ID, project, view and allowed actions. Opening another
   view replaces the offer. Closing a view in the active project, logging out
   or disconnecting clears it.
2. The client sends only `kind: "command.request"`, `request_id` and `action`.
   The server rejects extra fields at parse time. The runtime consumes the
   offer synchronously and blocks additional requests while pending.
3. The server verifies the open-view grant, project revision, session expiry
   and current user identity and roles. A changed project revision requires
   a fresh view open. The gateway awaits journal entries for request and
   authorization before dispatch. MachineCommand events include actor,
   source IP, action, request ID, project, view, stage and decision.
4. The driver channel belongs to one live subscription. Its 1–5000 ms
   deadline starts before audit I/O, so delayed authorization cannot enqueue
   an expired action. The budget bounds driver dispatch, not journal latency.
   The result is recorded before the server sends `command.result`. A journal
   failure returns an unknown outcome and can leave a missing terminal entry.
5. **Accepted** means the driver acknowledged the write. Only the feedback tag
   indicates actual state. **Rejected** includes a reason code. **Timeout**
   means completion is unknown. The browser also reports timeout after eight
   seconds without a result. Neither side automatically retries a request.
   A disconnect or timeout cannot retract an in-flight write. Verify actual
   state before reopening the view and issuing another command.

## Reproduce without hardware

From the repository root, build the existing simulator and run the socket test.

```sh
cargo build --locked -p sim-rockwell
OPENWEBHMI_SIM_RUNNING=1 cargo test --locked -p openwebhmi-gateway --features sim-tests --test phase1_e2e machine_command_reaches_loopback_rockwell_simulator
```

The test creates a temporary project, operator and audit log, then starts the
simulator and gateway on ephemeral loopback ports. It checks the request
transition through EtherNet/IP while simulated running feedback remains false.
The simulator latches the request for this assertion. It implements no machine
sequence. The browser-only Automated Cell 1 demo continues to run locally with
its own simulated state and never opens a gateway connection.

## Display components

SignalChip binds one Boolean `value` and offers custom true and false text.
PermissiveList subscribes to `tagPaths` and pairs each with the corresponding
entry in `labels`. Only good Boolean true counts as met. False is blocked.
Missing, stale, uncertain, disconnected and non-Boolean values are unavailable.
These displays do not confer permission. See the [diagnostics example](../examples/projects/automated-cell-1/views/diagnostics.json).

### Editable machine controls

The [six-page example](../examples/projects/automated-cell-1/views/machine.json)
uses the first MachineLayout child for persistent commands. Enable `customHeader`
to reserve the second child for a shared header. Subsequent children follow
the order of `pages`. Existing layouts default to the built-in header.

| Component | Binding behavior |
| --- | --- |
| MachineStatusBar | Reads string `state`, optional string `mode` and optional nonnegative integer `alarms`. |
| OperatorMessage | A nonempty `alarm` takes priority over `message`. Bind an empty string when clear. Invalid priority data suppresses the normal instruction. |
| ModeSelector | Add at least two MachineCommand children. Each needs a distinct action and independent Boolean `actual` and `permitted` bindings. The group requires exactly one active mode and blocks new selections during pending requests. |
| DeviceCard | Reads Boolean `healthy`. Configure both labels and optionally a neutral false state. A unique `detailPage` opens another page in the surrounding layout. |
| KpiCard | Reads finite numeric `value`. Set label, decimals, unit and accent in Properties. |
| ResultIndicator | Reads Pass, Reject, Fail or Pending from `value`. If bound, `part` must also contain a valid identifier. |

Adding a mode to the view never grants a gateway action. The example policy
only enables Start and Stop. Manual, Auto and Single cycle run locally in
the offline demonstration. See the [adaptation guide](../examples/projects/automated-cell-1/AGENTS.md).

### Operations widgets

**CommandBar** groups MachineCommand and ModeSelector children. It delegates
requests and all disabled states to the individual controls. The bar itself
has no write path.

**OperatorSession** displays the host-provided session name and optionally the
roles returned at sign-in. The browser retains this display identity in memory.
A restored token alone gives no identity display. Disconnect hides the identity.
Login roles are descriptive and can change during a session. Gateway checks
remain authoritative for each command.

**IoMonitor** subscribes to ordered `tagPaths` and uses corresponding `labels`
when supplied. Age measures time since the sample timestamp in Unix milliseconds.
A missing or future timestamp produces a dash. A non-good channel hides its value
and shows its quality. The monitor is read-only.

**CameraViewer** looks up `source` in the host’s `cameras` map. A CameraSource
can supply a frame and a refresh callback. A frame carries a rendered image,
capture timestamp in Unix milliseconds, part identifier and optional device
result. The host owns transport and decoding and must clear failed frames.
The viewer hides expired images and suppresses mismatches when `part` is bound.
The offline example supplies a local illustration. The standard gateway client
does not currently provide a camera adapter.

**InspectionTable** expects a JSON string containing an array of observations.
Each row requires nonempty string fields `time`, `part`, `model`, `mode` and
`result`. Filtering by part substring and result updates the displayed counts.
Fail and Reject count as failed observations. Pending remains separate.
The table preserves duplicate part IDs and delegates sorting and pagination to
DataGrid. Invalid records make the whole dataset unavailable to avoid partial
totals. These counts cover only the received rows.

**InspectionConveyor** shows the shared rotor diagram when `running`, `outfeedClear` and `vision` carry good Boolean feedback. Loss of any one hides the diagram. Rotor positions are illustrative. See the [Rockwell agent guide](rockwell-cell.md) for signal definitions.
