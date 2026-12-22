# Reusable station screen templates

[Design system](README.md) · [Component specifications](components.md) · [Worked command](station-example.md) · [Source view](../../examples/projects/cell1-station/views/machine.json)

These are recipes for reusing existing view nodes. Each heading pairs the operator's page name with its exact source node ID. Start from a copy of the source view. Use the node and its descendants together so bindings, group order and labels stay aligned. The source view is a gateway example using a loopback simulator.

## Shared frame

The root `MachineLayout` has `customHeader` enabled. Its first two children, `controls` and `operator`, stay outside the page list. Keep the command group, machine status and operator message available as the selected page changes. The next seven children map in order to `root.props.pages`.

To reuse one page, copy the named child into the target layout after its persistent slots. Add the page name at the matching index in `pages`. Give copied descendants unique IDs and update any `detailPage` targets. Replace logical paths, labels, engineering units and precision together. Preserve the separation between viewing a device and commanding it. Remove unapproved requests and leave any unverified function read-only.

The following Python example lists each copyable subtree from the source root without changing files.

```python
import json
from pathlib import Path

source = Path("examples/projects/cell1-station/views/machine.json")
root = json.loads(source.read_text(encoding="utf-8"))["root"]
offset = 2 if root["props"].get("customHeader") else 1
pages = dict(zip(root["props"]["pages"], root["children"][offset:], strict=True))
for page, node in pages.items():
    print(page, node["id"], node["kind"])
```

## Seven project pages

### Overview · `production`

**Decision** Is the station producing acceptable parts, and where is the current part?

**Compose** Keep the `totals` row above `live`, then `station` and `station-devices`. The top four KpiCards use `cell/total`, `cell/passed`, `cell/failed` and `cell/oee`. Pair `cell/result` with `cell/part`. Show infeed, running and outfeed conditions before individual devices.

**Adapt** Choose counts with the same reporting window. Keep a result distinct from a machine fault. One rejected part can coexist with Running.

**Verify** Check zero accepted parts, a rejection and a missing part ID. Disconnect the source and check that counts cannot be read as current.

### Sequence · `sequence`

**Decision** Which step is active and which feedback is missing?

**Compose** Lead with `progress` containing step, cycle time and torque. Follow with part present, clamp, press, torque, inspection and reject gate feedback. Preserve the process order.

**Adapt** Match the unit and range for `cell/torque`. If using Stepper, translate `cell/step` to validated step IDs first. Use a visible unknown state when the mapping fails.

**Verify** Check the first step, an intermediate waiting condition and a missing input. A held step must remain still. The loopback snapshot alone cannot verify progression.

### Manual tools · `manual-tools`

**Decision** Which device can be operated and what is its actual position?

**Compose** Keep the instruction above four groups, `manual-robot`, `manual-clamp`, `manual-servo` and `manual-vision`. Pair each DeviceCard with its named MachineCommand. Read `cell/robotAtPick`, `cell/clampClosed`, `cell/servoIndexed` and `cell/visionPassed` as feedback.

**Adapt** Verify each request against the [policy](../../examples/projects/cell1-station/commands.json). Document required role, mode, stopped condition and permissive. Use meaningful states such as Home and Indexed.

**Verify** Opening this page cannot change mode. Check Viewer, Auto, unmet permissives, pending requests and lost feedback with a controlled fixture. The static snapshot does not execute motion.

### OEE · `metrics`

**Decision** Which production factor explains the reported effectiveness?

**Compose** Put `factors` before `times` and `formula`. Use `cell/availability`, `cell/performance` and `cell/yield` alongside planned, running, down and ideal times.

**Adapt** Identify the source time window and whether values arrive as fractions or percentages. Label time units explicitly. Keep OEE neutral unless approved thresholds and response rules exist.

**Verify** Reconcile a known time window with the [calculation guide](README.md#8-data-visualization). Check zero denominators, incomplete samples and a counter reset. The offline session uses a different time basis.

### Alarms · `alarm-page`

**Decision** What happened, what condition remains and when can the operator reset?

**Compose** Lead with `alarm-data` for fault code, event count and service interval. Follow with `cell/clear`, `cell/airOK`, `cell/resetAllowed` and response labels. Keep one unique Alarms page for the header shortcut.

**Adapt** The source subtree presents controller conditions. A live AlarmTable requires the correct project subscription and authorized acknowledgement callback. A durable journal requires a history source. Keep those responsibilities explicit.

**Verify** Exercise code 101 and 202 separately with fixture data. Check unavailable quality, cause cleared, reset allowed and restart as distinct observations. The [offline walkthrough](station-example.md) exercises a separate A01 scenario.

### Diagnostics · `diagnostics`

**Decision** Is a process condition, connection or permission blocking the operation?

**Compose** Pair pressure with heartbeat in `process`. Follow with vision, stopped and start permission signals and OperatorSession.

**Adapt** Include the source and time basis for heartbeat interpretation. A PermissiveList can show additional approved conditions. Keep the authoritative action permissive independent.

**Verify** Compare a false start permissive with missing quality. Verify heartbeat loss, a session change and disconnected data separately.

### I/O · `monitor`

**Decision** What raw value and quality does each logical signal have?

**Compose** Reuse IoMonitor directly. Configure ordered `tagPaths` and matching `labels`. The source starts with `cell/infeed`, `cell/vision`, `cell/outfeedClear` and `cell/running`.

**Adapt** Group paths by subsystem. Keep quality and age readable in a narrow viewport. Omit unused empty paths before aligning labels.

**Verify** Inject true, false, stale and missing values. Check that the same logical signal agrees with Overview after recovery. This page is read-only.

## Optional runtime and offline pages

The runtime can append **Production** through its frame when a recorder is available. Verify recorded part IDs against the live count, the recording window and export scope. Keep unsupported recorder functions out of projects without that service.

For the [browser inspection example](../../apps/runtime-web/src/cell/Cell.tsx), reuse these patterns separately. The screen names below are compositions. Look up registered kinds before serializing a view.

| Task | Composition | Acceptance |
| --- | --- | --- |
| Inspect a part | History with InspectionTable and part/result filters | Compare the filtered count with visible rows. Distinguish an empty set from invalid JSON. |
| Check image evidence | CameraViewer with part binding, age limit and result | Present fresh, stale, missing and mismatched frames. Identify simulation. |
| Review a session | Performance with reporting period, availability, speed, quality and exports | Reconcile counts, units and exported scope. Mark incomplete ratios Pending. |
| Prepare a mapping | Configuration with project identity, validated logical paths and profile export | Check invalid input and inspect the exported artifact. Saving a profile leaves equipment unchanged. |

## Acceptance before handoff

Run `python scripts/test_component_catalog.py` to compare the catalog with registered kinds and the seven page references with the view. This checks documentation coverage. Use the [browser and interaction review](README.md#6-agent-instructions) to verify the actual target. Record the data source, role, viewport, fault or quality changes and any controller behavior still unverified.
