# Build a station from an operator task

[Design system](README.md) · [Complete station view](../../examples/projects/cell1-station/views/machine.json) · [Gateway command policy](../../examples/projects/cell1-station/commands.json)

A cell has stopped at the outfeed. An operator needs to know whether a jam still exists, what prevented restart and whether the next part actually moved. Keep that question visible while designing each region.

## Place the evidence where the decision happens

| Decision | Read | Place |
| --- | --- | --- |
| Which cell stopped? | Station title, connection quality, state, mode | Header, visible on every page |
| Where in the cycle? | Current step, last result, affected part | Overview, then Sequence for detail |
| What needs attention? | Alarm code, time, active condition, response | Alarm count opens Alarms |
| What blocks starting? | Feedback, quality, permissions, permissives | Control status and Diagnostics |
| Did the request work? | Command outcome, actual running state, next step | Persistent controls, operating state and sequence |

A count of zero is meaningful only with fresh data. Preserve a distinct unavailable state even if the last value happened to be zero. A completed request and a running machine are different observations.

## Wire the structure

Start with the linked schema-v1 view. Its root is `MachineLayout`. The first child is the persistent `CommandBar`. With `customHeader: true`, the second child supplies indicators. Each remaining child corresponds by position to a name in `props.pages`. Moving a page means moving its name and its child together. Give each node a stable, unique ID. Keep exactly one page called `Alarms` so the default header can resolve its shortcut.

The gateway example declares Overview, Sequence, Manual tools, OEE, Alarms, Diagnostics and I/O. A runtime with production records can append Production. The browser example uses its own navigation. Copying that list alone would mislabel this project's children.

## Wire one action

This is the Start child from the linked station view, formatted for review. Insert a child only once. The fragment alone cannot load as a view.

```json
{
  "id": "start",
  "kind": "MachineCommand",
  "props": {
    "label": "Start",
    "action": "machine.start",
    "appearance": "start",
    "blockedReason": "Requires stopped Auto"
  },
  "bindings": [
    { "prop": "permitted", "source": { "kind": "tag", "path": "cell/startAllowed" } },
    { "prop": "actual", "source": { "kind": "tag", "path": "cell/running" } }
  ],
  "children": []
}
```

The [renderer](../../packages/component-library/src/components/MachineCommand.tsx) reads both bindings as good-quality Booleans. The request goes through the named action. The separately deployed [policy](../machine-commands.md) associates that action with a project, view, allowed roles, request bit, permissive, feedback and timeout. A static appearance, role label or enabled CSS class cannot grant control.

| Observation | Expected presentation | What to investigate |
| --- | --- | --- |
| No action in session | Disabled, read-only or action unavailable | Role, view access and loaded policy |
| Missing feedback or bad quality | Disabled, feedback unavailable | Path, data type, driver and connection |
| Permissive false | Disabled, reason for the block | Stopped state, mode and fault conditions |
| Request pending | Button cannot dispatch a second request | Wait for outcome and fresh feedback |
| Request rejected | Show rejection detail when available | Resolve the cause before another request |
| Timeout | Show “Check actual state” | Reconcile real feedback before deciding what to do |
| Running feedback true | Header and process indications reflect the actual signal | Verify sequence progression independently |

## Walk the fault path offline

Use the default OpenWebHMI palette on `/automated-cell-1.html`. Exercise the local simulation only.

1. Start on Overview as the demo Operator. Record the current part and watch the active step change.
2. Choose Simulate jam. The state changes to a warning triangle and Production fault. Check the count and open Alarms.
3. Acknowledge. The event appears in history. The active condition still prevents Start. Clear jam to remove the simulated cause.
4. Reset. Confirm the active alarm disappears and production remains stopped. Check that the newest entries read Reset, Cause cleared, Acknowledged and Activated.
5. Issue a separate Start. Watch the part change. Trigger a second fault and verify that the first cycle's events remain visible.
6. Log out and sign in as Viewer. Confirm that history remains available and Acknowledge and machine actions are disabled. Return to Operator to continue testing.

The demo retains the latest 100 alarm events in memory. Reloading starts a new session. Its A01 scenario differs from the gateway sample's [101 and 202 alarm definitions](../../examples/projects/cell1-station/alarms/alarms.json). A simulated sign-in exercises presentation and local guards. Test real authorization with the gateway independently.

## Check the connected version separately

Follow the [station walkthrough](../../examples/projects/cell1-station/README.md) using its loopback fixture. The snapshot holds a step and cannot execute a controller sequence. Check loss of quality and recovery, the unavailable presentation and read-only behavior. Record which transitions were observed and which require a controller. A browser screenshot cannot establish controller behavior, authorization or safety.
