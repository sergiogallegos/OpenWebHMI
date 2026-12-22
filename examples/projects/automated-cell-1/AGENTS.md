# Adapting the machine HMI example

Read the [walkthrough](README.md) and repository instructions first.
Use the example as an offline design reference. Keep the shared sample fictional.

## Station 01 and production reports

Use [the deployment and acceptance guide](../cell1-station/AGENTS.md) for the 67-signal project, role checks, alarm journal, SQLite capture and production reports. Keep browser session KPIs separate from the controller counters. A simulated sign-in exercises role behavior only.

## Rockwell agent entry point

For the ZIP's optional **59-signal assembly station**, read [the Cell 1 setup guide](../cell1/AGENTS.md). Its launcher and Cell1.ACD belong to a different project from the 18-signal inspection monitor below. Keep the offline browser page independent of both gateways.

For a real-data version of the inspection line, follow [the agent runbook](../../../docs/rockwell-cell.md) and [18-tag contract](rockwell-tags.csv). Use `scripts/rockwell_cell.py` to init, check and stage a private revision. If a user supplies Configuration JSON, skip init for that profile. Check it against the approved inventory. Rehearse separately with loopback defaults. Verify the deployed project independently before opening the monitor. Return to simulation and report what was verified. Run `node scripts/verify_rockwell_cell.ts` after building both binaries. Require an approved inventory for non-loopback staging. Report unresolved tags, deployment authority and rollback target explicitly. Never connect the browser-only page directly to a PLC.

## Reproduce and adapt

1. Run `pnpm --dir apps/runtime-web demo:cell` from the repository root after the frozen install. Exercise the walkthrough and record the initial totals and fault sequence.
2. For a new machine, create a separate project ID and working copy of the views. Keep private mappings, logos and network details in the owner's project. Inventory the requested screens, devices, product identifiers, modes, roles, permissives, feedback, units and missing-data behavior. Leave unknowns explicitly unavailable.
3. For another offline example, pair its own entry point with the copied views. Adapt the reducer and recent quality panel in a separate module. Replace the header brand only with approved artwork. Retain the simulation label and legal links. A new view needs a corresponding renderer and binding source.
4. Keep the view contract explicit. The sample binds numeric `cell/total`, `cell/passed`, `cell/failed` and `cell/yield` (percent). `cell/records` is a string containing a JSON array of objects with `time`, `part`, `model`, `mode` and `result`. Update both the producer and InspectionTable schema when changing fields.
5. Test the reducer and rendered controls with fake time. Check rejected parts, blocked commands, stale or missing values, reset without restart, bounded history and reload. Run `pnpm -r typecheck`, `pnpm -r test`, `pnpm -r build` and `pnpm --dir apps/runtime-web build:cell` for this example. Verify the intended panel resolution and a smaller viewport. Expand the tag mapping in Configuration, scroll to the last input and switch screens. Check that the header, navigation and commands stay in place and each screen starts at the top. Compare recent yield against the latest 35 records and shift yield against the shift totals.
6. For website captures, open a fresh session at 1440 × 900, browser zoom 100%, on the overview and again with `?screen=history`, `?screen=camera` and `?screen=diagnostics`. Capture the viewport before the first cycle. Capture Manual after one stopped single cycle, Alarms during a simulated jam and the layout via `?screen=layout`. Capture Designer in a new browser profile at `/?machine` in Disconnected and Simulate modes, then select Rockwell and capture Controller and Export. Use the default loopback address only. Capture the gateway Overview and I/O screens with the 18-tag loopback fixture. Capture Configuration from the packaged simulation and local source demo with default values. Inspect all fifteen PNGs under `apps/website/public/screenshots/`, keep the simulation indicator visible and rebuild the website. Do not publish automatically.

## Editing the reusable layout

- Use `?screen=layout` for the JSON-only view tree. Keep the offline host in charge of the simulation indicator. Never set it from project data.
- In `views/machine.json`, the first child is the persistent control slot. When `customHeader` is true the second child is the header. Add pages after the slots and keep the page names in order. Keep the `operator`, `controls`, `monitor`, `session`, `camera`, `equipment` and `result` node IDs stable or update the illustrated host’s section lookup. The header uses `cell/state`, `cell/message`, `cell/alarms`, `cell/operator` and `cell/clock`.
- MachineCommand consumes independent good-quality boolean bindings for `permitted` and `actual`. Start uses `cell/startAllowed` and `cell/running`. Stop uses `cell/stopAllowed` and `cell/stopped`. The host resolves action IDs through a local map and checks conditions again in the reducer. No direct tag write fallback is supported.
- Bind OperatorMessage’s priority input to `cell/faultMessage`, a string that is empty only when clear. Keep the normal instruction hidden when priority data is missing. Bind ResultIndicator to `cell/part` and `cell/result` from the same record. Supported result strings are Pass, Reject, Fail and Pending.
- Use one MachineCommand per mode. Bind `cell/auto` and `cell/manual` as independent actuals and `cell/autoAllowed` and `cell/manualAllowed` as permissives. Exactly one actual must be true. The simulation binds `cell/singleAllowed` and `cell/singleComplete` to eligibility and whether the latest inspection ran in Manual. The simulator gateway policy grants only Start and Stop.
- DeviceCard reads Boolean `cell/infeed`, `cell/vision`, `cell/outfeedClear` or `cell/running`. A stopped drive uses a neutral false state. Set the detail page to a unique page name. A missing, duplicate or already active target renders a read-only row.
- Use CommandBar to group MachineCommand and ModeSelector children. OperatorSession shows the runtime host identity and login roles. Never infer command permission from this display. IoMonitor subscribes to `tagPaths` in order and treats every channel as read-only.
- Register approved camera sources in the runtime host’s `cameras` map. Supply the rendered frame, capture time in Unix milliseconds, part ID and device result together. Bind CameraViewer’s `part` to the expected ID. Test missing, disconnected, stale and mismatched frames. The sample draws a simulated rotor locally. Keep credentials and device URLs out of the view.
- InspectionTable accepts the `cell/records` JSON string. Keep observation counts distinct from production totals. Preserve repeated IDs and use Pass, Reject, Fail or Pending as result strings.
- Keep the sample widget synchronized with the view root. Use Designer's `exportWidgetJson` with a fixed zero timestamp for reproducibility. Run `pnpm --dir apps/designer test src/__tests__/widget-io.test.ts` to verify import and export against the sample tag namespace.

## Verify the gateway contract separately

Follow the [isolated gateway test](../../../docs/machine-commands.md#reproduce-without-hardware).
The fixture `commands.example.json` is scoped to the machine view and a disposable simulator.
Keep the deployment allowlist separate from editable views. Never copy it to a live gateway automatically.
For UI changes, exercise the Diagnostics conditions and test missing, false and stale signals.

## Boundary for a real installation

Prepare a separate reviewed mapping of logical signals to approved gateway tags, types, units, quality, timestamps and access roles. Use the normal authenticated runtime for live data. Never attach these simulated buttons to PLC tags, substitute demo data on disconnect, or represent the sample operator as authentication. Keep machine control and interlocks in the PLC. Track action authorization, independent feedback, timeout, audit and disconnect behavior under CODEX-EM and CODEX-CR.

A request to reproduce this demo authorizes local simulation only. Obtain explicit site authorization before connecting to equipment or publishing a project. Report exactly what was simulated, what was tested against hardware and what remains unverified.

## Create another profile

Follow the [wizard guide](../../../docs/machine-profiles.md). Save a separate ID, inspect the disconnected state before simulating, and compare the profile JSON with the generated view and project TOML. Test the checked-in loopback fixture as Viewer. Keep the fixture, credentials and private production mappings separate. Do not connect to a physical controller or publish files without the owner’s explicit authorization.
