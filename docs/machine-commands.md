# Supervisory machine commands

The opt-in gateway profile accepts equipment-qualified actions such as
`machine.start`. A trusted operator supplies a separate deployment JSON file
with `--machine-commands <policy.json>` alongside `--project <project.toml>`.
Keep that file outside writable project storage. The gateway reads it at startup.
The [sample policy](../examples/projects/automated-cell-1/commands.example.json)
and [matching view](../examples/projects/automated-cell-1/views/machine.json)
are fixtures for the loopback test below. They contain no plant endpoints.

## Scope

Enable the policy for one running, script-free project. The gateway then rejects
**all WebSocket `tag.write` messages**, including writes to unrelated tags.
Without the policy, named commands are disabled and raw writes use normal view
permissions. Each connection has one active command view.

Each action names a view and built-in roles with WriteTags. Include Administrator
explicitly if needed. View permissions still apply. Bind MachineCommand
`permitted` to the configured Boolean permissive and `actual` to feedback.
Map distinct tags on one driver. Keep request addresses separate from other
controls and inputs. The gateway compares address text case-insensitively.
Check for equivalent native addresses during commissioning.

For a Boolean command, the driver reads the request, feedback and permissive.
The request must be clear. The gateway writes true once and the PLC must
clear it. A failed read, type mismatch or false permissive blocks dispatch.
If configured, the Boolean `remote_mode` must also be true. The PLC owns
interlocks, sequencing and safety. Never use a supervisory stop as an emergency stop.

### Numeric setpoints

The Windows simulator check creates this deployment policy.

```json
{
  "project": "cell1-station",
  "commands": [{
    "action": "machine.speed", "view": "speed", "roles": ["Operator"],
    "request": "cell/request", "permissive": "cell/allowed",
    "feedback": "cell/actual", "remote_mode": "cell/remote",
    "timeout_ms": 1500,
    "setpoint": { "unit": "rpm", "min": 0, "max": 50, "scale": 2, "offset": 1 }
  }]
}
```

Use REAL request and feedback tags. Runtime presents a review and confirmation
step. The server checks confirmation, exact unit and inclusive engineering
limits, then computes `raw = value × scale + offset`. Use a finite nonzero
scale and finite offset. A request for 15 rpm writes 31. If independent
feedback remains 21, the operator sees 10 rpm even after acceptance.
Observers without a setpoint grant see raw feedback. Confirmation is a client
assertion and provides no electronic signature.

## Request lifecycle

1. Opening an authorized view issues `command.ready` with allowed actions,
   any setpoint definitions and a single-use socket request ID. A new view
   replaces the grant. Runtime blocks a second request while pending.
2. Send `command.request` with `request_id` and `action` for Boolean actions.
   For `command.setpoint`, also supply `value`, `unit` and `confirmed`.
   The client cannot select an address. The gateway checks session, current
   identity and roles, view grant and project revision. Reopen after edits.
3. Actions share authority by equipment prefix before the first dot, ignoring
   ASCII case. The first eligible dispatch claims that equipment. Concurrent
   attempts receive `equipment_busy` and earlier offers become `stale_offer`,
   even after a failed preflight. A fresh offer permits another deliberate
   attempt. Authority lasts for one dispatch.
4. The gateway journals request and authorization before dispatch. The
   1–5000 ms driver deadline starts before audit I/O and bounds dispatch.
   Journal latency can delay the response. The gateway records the decision
   before sending `command.result`. Audit events identify actor, IP, project,
   view, action, request ID and stage.
5. Authorized readers use `command.watch` with `project_id` and `view_id` for
   the latest decisions and live changes. `command.status` separates requested
   and accepted values from independently subscribed feedback. Acceptance
   establishes driver success only. On `command.resync_required`, reconnect
   and refresh the view.

### Modbus commands during polling

The current group read can finish while the gateway handles a command.
The shared client serializes each exchange. Waiting for the current read
uses part of the command deadline. If the subscription ends, the in-flight
read can finish or time out. No additional group starts on that subscription.

### Rockwell commands during polling

Group polls, command checks and writes share one EtherNet/IP session per driver.
Each exchange waits for the preceding exchange to finish. Waiting for a poll
uses part of the existing command deadline. Check the poll duration and
packet limits on the target controller when commissioning a command.
The driver does not retry a command after a lost reply. Check the command
status and independent feedback before issuing another request.

### Lost replies

Runtime retains the latest unresolved ID per action in the open view across
transport loss. It sends `command.lookup` with the ID and action after reconnect,
without resending the write. Closing the view, signing out or reloading clears
local tracking. An authorized reader with the ID can still query a retained
decision in the same audit database. Unknown or expired IDs return
`timeout/unknown_request`. A driver timeout, missing result or
`audit_unavailable` can leave the physical outcome unknown. Check equipment
feedback before considering a new request.

### Gateway interruption during dispatch

After the gateway claims the equipment, it records `dispatch_intent` on the
allowed authorization event before driver preflight. For a setpoint this
includes the requested engineering value and unit. The equipment stays
claimed through the result commit.

On restart with the same audit database, `command.lookup` returns
`timeout` with reason `gateway_interrupted` for a retained intent without
a committed decision. The initial `command.watch` snapshot includes that
status if it is the latest for the action. The gateway derives the status
from the journal without writing a synthetic result or reissuing the command.
Earlier versions recorded no intent, so an unfinished request from those
versions still returns `unknown_request`.

Runtime shows **Outcome unknown**. The gateway could have stopped before
preflight or after the device applied the write. Check independent feedback
and the equipment state before deciding whether to make a new request.
Keep one gateway process per deployment and reuse its audit database and key.

## Reproduce without hardware

From the repository root on Windows with Node 24+ and Chrome installed,
run these PowerShell commands. Set `STATION_CHROME` for a custom Chrome path.

```powershell
cargo build --locked -p sim-rockwell -p openwebhmi-gateway
$env:OPENWEBHMI_SIM_RUNNING = '1'
cargo test --locked -p openwebhmi-gateway --all-features --test phase1_e2e machine_command_reaches_loopback_rockwell_simulator
cargo test --locked -p openwebhmi-gateway --all-features --lib machine_
pnpm --filter @openwebhmi/runtime-web build
node scripts/verify_station_alarms.ts --commands
```

The loopback EtherNet/IP test races operators, drops a client reply, checks
revision changes and reads retained decisions after reopening the audit store.
The Chrome check races two setpoints with a read-only Viewer. The simulator
does not implement machine sequencing. The browser-only Automated Cell 1 demo
uses local simulated state and never opens a gateway connection.

To interrupt a Boolean Start command on a disposable Modbus simulator, run
these checks from the repository root with Node 24 and the Runtime workspace
dependencies installed.

```powershell
cargo build --locked --bin openwebhmi-gateway --bin sim-modbus
node scripts/verify_command_crash.ts
node scripts/verify_command_crash.ts --browser
```

The fixture withholds the simulator's successful write reply and terminates
only its own gateway process. It reuses temporary gateway data and credentials
across restarts. The protocol check retries the original ID to verify rejection
and checks the retained outcome after a second restart. The browser check
keeps the Operator tab open to observe the original ID, automatic lookup
and independent feedback. A new Viewer profile must recover the same ID
with Start disabled. Both checks count writes at the simulator connection.

## Shared gateway pilot

Run from the repository root with Node 24, the installed Runtime workspace
dependencies and Chrome. Set `STATION_CHROME` if Chrome is in a custom location.

```sh
cargo build --locked --bin openwebhmi-gateway --bin sim-modbus
node scripts/verify_shared_pilot.ts
```

The pilot runs a single gateway and a Modbus simulator on loopback. It creates
a temporary project, data directory, keys and accounts. Three independent
Chrome profiles open the same view. The simulator starts with permission
to run on coil 0. Coil 1 latches a Start request. Independent running
feedback on coil 2 stays false throughout the exercise.

1. Pause the Viewer page while two Operators submit Start from different
   offers. Both accounts have permission. Only one request can claim the
   equipment. The other must report `equipment_busy` or `stale_offer`.
2. Resume the Viewer. All screens must agree on the latched request,
   inactive feedback and the same alarm occurrence. A command can succeed
   while the machine remains stopped.
3. Terminate the gateway after both decisions, leaving the simulator running.
   Restart with the same data and credentials. The open pages must reconnect
   and recover the original trip. The Operator acknowledges it while the
   request remains latched.
4. Compare both command decisions with the audit records and look them up
   by ID through a read-only session. The journal must contain one activation
   and one acknowledgment. The Modbus relay checks for exactly one write
   across both boots and three individual preflight reads. The number of
   periodic group reads varies with run duration.

Save standard output to retain the screen and request trace. Temporary
databases are removed at exit. The pilot checks a restart after dispatch.
The [interrupted dispatch check](#gateway-interruption-during-dispatch)
separately exercises a lost reply.

The watch snapshot shows the most recently recorded decision for the action.
The losing request can finish last, so a screen can show **Observed rejected**
while the winning request remains latched. Match each result to its request
ID and use the independent feedback to determine whether the machine is running.

### Change an Operator to a Viewer

Run both checks with the same prerequisites as the shared gateway pilot.

```sh
node scripts/verify_shared_pilot.ts --revocation
node scripts/verify_shared_pilot.ts --revocation-browser
```

The first check opens two sockets for one Operator. An administrator changes
the account to Viewer while a Start offer and an unacknowledged alarm are
visible. Both sockets must end and the old token must fail on reconnect.
Signing in again with the same password must allow inspection of the same
occurrence while denying Start and acknowledgment.

The Chrome check pauses the final Modbus permissive read after Start is
pending. The administrator changes the role before the relay releases the
read. Runtime must return to sign-in and clear the old credentials. After
sign-in the controls must be read-only. The audit log must link the original
request to an allowed authorization and a rejected result with reason
`authorization_changed`, and attribute the role change to the administrator.
Both checks require zero Modbus writes.

Changing a role cannot recall a write already sent to the device. Check the
command result and independent machine feedback before deciding what to do next.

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
