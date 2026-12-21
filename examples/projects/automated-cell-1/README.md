# Automated Cell 1

Try an inspection line with synthetic parts, a conveyor and an optical inspection head.
This early machine HMI example runs entirely in a browser. No PLC, gateway, account
or camera is needed. OpenWebHMI remains pre-alpha.

[![Running inspection cell](../../../apps/website/public/screenshots/automated-cell-1-overview.png)](../../../apps/website/public/screenshots/automated-cell-1-overview.png)

## Try without installing

OpenWebHMI starts with the blue operating-state header, local date and time, icon navigation and shared command feedback. The ZIP also has an optional `rockwell/` folder. Its [assembly station](../cell1/README.md) uses a separate local build. Follow the [agent instructions](../cell1/AGENTS.md) for a Viewer session on loopback.

[Open the interactive demo](https://openwebhmi.com/play/) or [download the ZIP](https://openwebhmi.com/OpenWebHMI-demo.zip), extract it and open `index.html` beside its legal folder. Try Stop → Manual → Single cycle. Select a project theme and light or dark mode in the top bar. Switching themes preserves the active page, counters and faults. Reload to restore OpenWebHMI light. The back arrow opens the main website and requires connectivity from the offline ZIP. [Report feedback](https://github.com/sergiogallegos/OpenWebHMI/issues/new?template=cell-feedback.yml) without private machine details.

Configuration offers an agent prompt in both versions. Only the local development server on loopback offers profile editing and the [authenticated monitor handoff](../../../docs/rockwell-cell.md#configuration-tab). Save your profile before leaving the simulation.

## Run locally

From the repository root, use the Node version in `.node-version` and the pnpm
version in `package.json`. Install dependencies once with network access.

```sh
pnpm install --frozen-lockfile
pnpm --dir apps/runtime-web demo:cell
```

The command opens the demo in your browser. If the browser stays closed, use
the local address Vite prints and append `/automated-cell-1.html`. Stop the
server with Ctrl+C. Use `?screen=history` to start on the records screen.

For a static local build, run `pnpm --dir apps/runtime-web build:cell`.
Serve `apps/runtime-web/build/automated-cell-1` as the web root, for example
with `python3 -m http.server 0 --bind 127.0.0.1 --directory apps/runtime-web/build/automated-cell-1`.
Open the printed address with `/automated-cell-1.html` appended.
Keep the assets and legal directory together.

## Use controller tags

Give an agent the [Rockwell runbook](../../../docs/rockwell-cell.md) and [18-tag CSV](rockwell-tags.csv). It can map existing Logix tags or prepare the list of new interface tags, validate the inventory and stage a separate gateway-backed HMI. Use the standard runtime for that project.

## Make a second machine

Open the [Designer and Rockwell guide](../../../docs/machine-profiles.md) to clone a profile, preview disconnected data, export source and try the monitoring fixture. The [brochure](../../../apps/website/public/OpenWebHMI-brochure.pdf) provides a printable walkthrough.

## Try a shift

The header, screen navigation, controls and status bar stay in place. Scroll the center panel to reach longer content. Navigation moves above the content on narrow displays.

Overview separates shift totals from the latest 35 inspections. At startup, 34 of 35 passed (97.1%). The red × marks AC-1272, followed by 12 consecutive passes. The newest inspection appears on the right. Hover over a mark for the part ID, result and time, or open History to look up the record.

1. Start on Overview. Each automatic cycle takes four seconds. The clock shows simulated production time and pauses with the cell.
2. Press **Stop**, **Manual**, then **Single cycle**. The total increases by one. Open **History** to see the new part and mode.
3. Press **Auto** and **Start**. Choose **Simulate jam**. Check **Alarms** and **Diagnostics**. The drive stops and the start permissive drops.
4. Press **Clear jam**. The fault stays latched until **Reset**. Press **Start** separately to resume.
5. Sort [inspection history](../../../apps/website/public/screenshots/automated-cell-1-history.png) by result. Every 53rd part is rejected. Only the latest 35 observations stay in memory. Reload to restore the initial shift.

6. In History, select Reject and search for AC-1272. The counts describe matching observations in memory. The shift counters on Overview remain unchanged.
7. Open [Camera](../../../apps/website/public/screenshots/automated-cell-1-camera.png), stop the conveyor and wait 15 seconds. The simulated image expires. Refresh captures the same part again without cycling. In [Diagnostics](../../../apps/website/public/screenshots/automated-cell-1-diagnostics.png), check signal values, quality and age.

## Try the reusable layout

Append `?screen=layout` to the demo URL. This smaller example uses the same
offline reducer and renders [machine.json](views/machine.json) through ViewRenderer.
Stop the line, open Quality, then press Start and return to Overview. The same
command row stays visible and new inspection records appear when the line runs.
Stop again, select Manual and press Single cycle. Confirm one new part appears.
Open Diagnostics to check device states and I/O to see individual channels. Camera and History use the same simulated parts as Overview. Quality includes the host session display. In the illustrated overview, selecting
a device opens the detailed Diagnostics screen.

To edit the layout, open a disposable Designer view with an empty Container
root. Choose **Import widget** and select [machine.owhmi-widget](machine.owhmi-widget).
The first child of MachineLayout holds persistent controls. With **Use second
child as status header** enabled, the next child contains MachineStatusBar
and OperatorMessage. Each remaining child becomes a page in order. Edit the page names, title and optional logo
in Properties. An empty logo uses the OpenWebHMI mark.

The widget carries the layout and logical bindings only. Designer reports missing
paths if your project lacks the simulated tags. The demonstration host supplies
action handlers locally. In a gateway runtime, these controls require the
[server command policy](../../../docs/machine-commands.md). The example policy
only authorizes Start and Stop for the isolated EtherNet/IP simulator test. The offline host does not load it.

On the illustrated demo’s Diagnostics page, compare the start conditions while running, stopped, in Manual
and during a jam. The reusable [PermissiveList](views/diagnostics.json) shows
which conditions are met. Each SignalChip distinguishes a blocked condition
from unavailable data.

## How it works

The runtime's ViewRenderer renders [production totals](views/home.json) and
[inspection history](views/history.json) with Container, KpiCard and InspectionTable.
The illustrated demo also reuses the status header, CommandBar, ModeSelector, DeviceCard
rows, IoMonitor, OperatorSession, CameraViewer and ResultIndicator from the editable machine view. [Cell.tsx](../../../apps/runtime-web/src/cell/Cell.tsx) uses the shared MachineFrame and MachineCommand components and supplies the
simulated controls, alarms and diagnostics. [InspectionConveyor.tsx](../../../packages/component-library/src/components/InspectionConveyor.tsx)
shows three feedback states in the generated gateway project. [simulation.ts](simulation.ts)
owns the state transitions. The offline entry point never instantiates the gateway client.

This prototype needs that TypeScript host. Importing the JSON alone does not
recreate the complete application in Designer. The operator identity is illustrative.
There is no real command authorization, durable alarm journal, physical camera feed or
production historian. See [machine HMI tasks](../../../docs/agents/board.md#machine-hmi-work)
and [instructions for coding agents](AGENTS.md).
