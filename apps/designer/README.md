# OpenWebHMI Designer

Designer is the browser companion to [source-based engineering](../../docs/engineering.md). Use it to preview snapshots and inspect components. Existing forms and scripts remain supported. Connected edits can affect the gateway. Use a test instance. Canvas expansion and desktop packaging are deferred under the [engineering priorities](../../docs/roadmap.md#engineering-priorities).

## Prerequisites

- Node from the root `.node-version` and pnpm from the root `package.json`.
- Rust from `rust-toolchain.toml` to build the gateway or optional desktop shell.
- Tauri v2 platform prerequisites only for desktop builds: <https://v2.tauri.app/start/prerequisites/>
- Python 3.11+ on `PATH` for project scripts (`OPENWEBHMI_PYTHON` can point at a specific interpreter). `numpy` and `pandas` are recommended optional packages for future scripting work.

## New Machine Wizard

Run `pnpm --dir apps/designer exec vite --host 127.0.0.1`. Open the printed address and select **New machine** before login. Append `?machine` for a direct link. The wizard works without Rust or a connection. See the [profile guide](../../docs/machine-profiles.md) for simulation, cloning, file export and the separate Rockwell example.

For the expanded inspection display, use the [agent-driven Rockwell mapping tool](../../docs/rockwell-cell.md).

## Run with the gateway

Start the gateway and runtime from the repo root, then run:

```sh
pnpm --filter @openwebhmi/designer dev
```

For the desktop shell:

```sh
pnpm --filter @openwebhmi/designer tauri dev
```

`pnpm --filter @openwebhmi/designer build` produces browser assets in `dist/`.
`pnpm --filter @openwebhmi/designer preview` serves them for local verification.
`pnpm --filter @openwebhmi/designer build:desktop` packages the optional desktop shell.
Production HTTPS hosting, same-origin gateway routing, offline editor assets, and
browser security validation remain release work; Vite preview is not a production server.

## Manual Smoke

Browser-build gate: serve the built designer, connect to a gateway, load/save a
view, and open the Python editor with internet access disabled. Repeat on current
Chrome/Edge, Firefox, and Safari. Verify no third-party requests and record failures;
the build-script change alone does not prove offline editor operation.

1. Start `examples/sim-rockwell` and the gateway with `examples/projects/phase1-demo/project.toml`.
2. Start `apps/runtime-web` on `http://localhost:5173`.
3. Open the designer and connect to `ws://localhost:8080`.
4. Open the `home` view.
5. Add a `Container` child, then add a `Label` and `ValueDisplay` under it.
6. Select the label, set text to `Pressure`, and verify save status returns to `saved`.
7. Select the value display, choose `rockwell-1/Pressure` in the tag browser, and bind its `value` prop.
8. Confirm the runtime preview iframe shows the live pressure value.
9. Edit the label text and confirm the runtime preview hot-reloads.
10. Edit the `Setpoint` NumericInput in the preview and confirm the value loops through `tag.write`.
11. Open `Theme`, change the primary color to red, save, reload runtime, and confirm a primary `Button` renders red.
12. Open `Alarms` in the project explorer and define `rockwell-1/Pressure > 200` with priority `2`.
13. Add an `AlarmTable` component to the `home` view, force the simulator pressure high, confirm the table shows the active alarm, ack it, then clear the pressure and confirm the row clears.
14. Add a `Trend` component with `windowSeconds=60` and `tagPaths` set to `rockwell-1/Pressure, rockwell-1/Counter`.
15. Confirm the runtime preview shows two SVG trend lines and appends live samples as the simulator updates.
16. Confirm the bundled `derived-setpoint` script writes `rockwell-1/Setpoint` to half of `rockwell-1/Pressure` whenever pressure is above `100`.
17. Open `Scripts`, select `derived-setpoint`, and change the multiplier from `0.5` to `0.6`.
18. Confirm `Setpoint` tracks roughly `0.6 * Pressure` within the next second while pressure remains above `100`.
19. Introduce a typo such as `sytem.tag.read`, save, and confirm the traceback appears in Recent events.
20. Click the traceback row and confirm the editor opens the offending line, then fix the typo and confirm the script resumes.
21. Start `examples/sim-modbus` with `cargo run -p sim-modbus -- --bind 127.0.0.1:5502`.
22. Configure a Modbus TCP driver pointed at `127.0.0.1:5502`, subscribe to `1/holding/100:2:f32` and `1/coils/0`, and confirm the runtime shows `12.5` plus a `true` coil value.
23. Start `examples/sim-opcua` with `cargo run -p sim-opcua -- --bind 127.0.0.1:4855`.
24. Configure an OPC UA driver pointed at `opc.tcp://127.0.0.1:4855/` using both explicit anonymous simulator settings in the [driver guide](../../docs/gateway-drivers.md), subscribe to the simulator `Pressure` node using the namespace index reported by the simulator/tests, and confirm live updates plus a write round-trip in the runtime.
25. Start `examples/sim-mqtt` with `cargo run -p sim-mqtt -- --bind 127.0.0.1:1883`.
26. Configure an MQTT driver pointed at `127.0.0.1:1883`, subscribe to `factory/line1/temperature`, `factory/line1/count`, `factory/line1/json`, and `spB/v1.0/group/DDATA/edge/device/Pressure`, and confirm generic plus Sparkplug B values update in the runtime.
27. Reconfigure the same MQTT driver with `transport="websocket"` and `host="ws://127.0.0.1:1884/mqtt"` (the simulator logs the WebSocket address on start), then confirm `factory/line1/temperature` continues updating.
28. TLS smoke uses an external TLS broker such as Mosquitto because the embedded `rumqttd` fixture is kept plaintext for deterministic CI. Start Mosquitto with a server cert signed by a local CA, set `transport="tls"`, `host`/`port` to the TLS listener, and `ca_cert_path` to that CA PEM; confirm the driver connects without setting `tls_insecure`.
29. Add a `Gauge` bound to `rockwell-1/Pressure`, set units to `PSI`, set warn/alarm thresholds around the simulator's live range, and confirm the SVG needle and colored bands render in the runtime preview.
30. Add a `ProgressBar` bound to `rockwell-1/Pressure`, try both horizontal and vertical orientations, and confirm the fill percentage tracks the live pressure value.
31. Add a `Slider` bound to a writable numeric tag such as `rockwell-1/Setpoint`, keep `commitMode=release`, drag and release the thumb, and confirm the tag write loops through the gateway.
32. Add a `Dropdown` with Auto/Manual options, bind `value` to a string memory tag, change the selected option in runtime mode, and confirm the selected primitive is written.
33. Add a `ToggleSwitch` bound to a boolean tag, click it in runtime mode, and confirm it writes the inverse boolean while designer mode suppresses live writes.
34. Add a `Button`, bind `target` to a constant/tag path for a writable tag, configure a constant `writeValue`, click it in runtime mode, and confirm the write occurs only after any configured confirmation prompt.
35. Add a `MultiState` bound to a small string or boolean tag, configure at least two label/color states, and confirm unmatched values fall back to the default label.
36. Add an `AlarmBanner` above the existing `AlarmTable`, trigger pressure alarms, and confirm Critical/Warning/Info counts update from the same alarm subscription stream.
37. Add `Tabs` with two child components, switch tabs by click and keyboard arrows, and confirm only the active child content is visible.
38. Add a `Modal` with a child label, configure confirm/cancel tag paths, open it from a boolean binding, then confirm the buttons write `true` and Escape/click-outside cancel.
39. Add a `DataGrid` bound to a string tag containing JSON row data, click column headers to sort, and use Prev/Next pagination with a small `pageSize`.
40. Add `BarChart` and `PieChart` components using the same JSON categorical data, verify bar/legend labels render, then toggle PieChart donut mode.
41. Add `Card`, `Divider`, `Spinner`, and `Stepper` components to the `home` view, verify children render inside Card, Divider labels align, Spinner hides when loading is false, and Stepper highlights the bound current step.
42. In TwinCAT 3, create a small PLC program with writable primitive symbols such as `MAIN.nCounter : DINT`, `MAIN.fPressure : REAL`, and `MAIN.bRun : BOOL`; activate configuration and start the runtime.
43. Confirm the OpenWebHMI machine has an AMS route to the TwinCAT target, then configure an ADS driver with `host`, six-octet `ams_net_id`, `source="request"` or `source="auto"`, and `ports=[851]`.
44. Browse ADS symbols and bind runtime components to `851:MAIN.nCounter`, `851:MAIN.fPressure`, and `851:MAIN.bRun`; confirm live values arrive through ADS notifications.
45. Write to `851:MAIN.bRun` from a `ToggleSwitch` and to a numeric primitive from `NumericInput`; confirm TwinCAT Online view reflects the writes.
46. Stop the TwinCAT runtime or remove the AMS route, confirm bad-quality updates or connection errors surface, then restore the runtime and confirm the driver can be reconnected.
47. Ctrl-C the gateway while simulator, runtime preview, alarms, historian, and audit writes are active; confirm it exits within 6 s and `PRAGMA integrity_check;` reports `ok` for the history, alarm, and audit SQLite databases.
48. In a disposable view with an empty Container root, import `examples/projects/automated-cell-1/machine.owhmi-widget`. Expect missing tag warnings if the sample namespace is absent. Edit the machine title and page names, add another page under MachineLayout, save and reopen. Navigate with Tab and Enter. Verify the command row persists and actions without a host stay disabled. Disconnect the gateway and verify that fixed-target Buttons also disable.
49. Add SignalChip and PermissiveList under a Container. Bind the chip to a Boolean and paste the list of Boolean paths and matching labels. Verify true, false and unavailable states in the runtime preview. A lost connection must never leave a green permissive.
50. Import the updated machine widget into a fresh Container. In Add child, check that MachineStatusBar, OperatorMessage, ModeSelector, DeviceCard, KpiCard and ResultIndicator are available. Under ModeSelector only MachineCommand should appear. Change a KPI label, bind the alarm message and edit a device label. Save, reopen and check that the status header stays above all six pages. In the offline layout, stop the drive, select Manual and run Single cycle. Confirm that the part ID and count advance together.
51. Inspect CommandBar in the sample. Check that only ModeSelector and MachineCommand are offered as children. Edit the IoMonitor channel names, the CameraViewer source ID, the InspectionTable page size and OperatorSession role visibility. Save and reopen. Check that a missing camera or session stays unavailable. In the offline demo, filter History by Reject, check Diagnostics for signal quality and age, then stop the line. Check that Camera hides the frame after 15 seconds and Refresh restores the same part without advancing production.
52. Before connecting, open New machine. Check unavailable states, select Simulate and advance a cycle. Save a revision, clone the ID, remove a device and inspect Diagnostics and I/O. Restore the first revision. Switch to Rockwell and check the disconnected preview. Confirm duplicate BOOL names block export. Download the four artifacts and import the profile in another browser session. Confirm the view rule survives in machine.json and no production connection starts.
53. Add InspectionConveyor under a Container and bind running, outfeedClear and vision. Check the generated Rockwell project against the loopback fixture. Check drive, inspection head and outfeed status against the three inputs. Missing or bad feedback must show unavailable.
54. Before login, open Graphics catalog or append `/?graphics` to the Designer URL. Search for permissive, inspect MachineCommand and check its two bindings. Preview different palettes and modes without sending commands. Verify grouped Add child options in the project view editor.
55. Open New machine with `/?machine`, compare OpenWebHMI, Fern and Tide, and embed a small approved PNG. Check preview, save and reload a revision, then download the profile, machine.json and theme.json. Verify the logo is in the view and the mode in the theme. Check a saved theme with a local gateway and verify Reset and Cancel in Theme.
56. Open **Preview project** before login or use `/?preview`. Import [assembly.preview.json](../../examples/authoring/assembly.preview.json). Follow the [offline simulation checks](../../docs/agent-projects.md). At 1100 × 590 scroll Inspection and confirm the header, Fern navigation and controls stay fixed. Import malformed JSON and check the previous view remains available.
57. In the expanded assembly preview, verify Auto and Manual are mutually exclusive. Run five cycles including three manual cycles. Check 80% yield, two fault transitions after raising and clearing one fault, eight simulated I/O rows and three manual cycles. Confirm a previous compact snapshot still opens.
58. Follow the [faceplate walkthrough](../../docs/agent-projects.md#check-a-device-faceplate) in Preview project. Verify keyboard expansion, per-device permissions, Stop from another page, fault recovery, and feedback-only camera and sensor cards. Repeat with a dark palette and check the status badge.
59. Generate the [final inspection candidate](../../docs/agent-edits.md). Import its preview with a base revision. Expand Review changes and compare the IDs and added devices with the CLI diff. Verify the eight-page simulation, then try a mismatched candidate revision and confirm the previous preview remains open.
60. Open the [assembly package and target previews](../../docs/offline-packages.md). Confirm the package count, generation 2 with Final inspection and generation 3 without it. Damage a resource and confirm the error leaves the last valid preview usable.

61. Follow the [screen revisions smoke](../../docs/screen-revisions.md) with an isolated gateway. Verify draft isolation, rejection of stale edits, administrator publication and rollback in a second Runtime window.
62. Select [Process](../../docs/process-display.md) in a scratch machine. Compare normal production and a simulated fault in light and dark modes. Check the alarm label and count, then restore OpenWebHMI and verify that Process styling clears.
63. Run the [mixed gateway simulator check](../../docs/gateway-drivers.md). Confirm a bad OPC UA node leaves healthy readings live and Modbus continues after the OPC UA server stops.

64. In the [interactive demo](https://openwebhmi.com/play/) switch from Process to Sky, Fern and Tide. Verify live updates, alarm retention, navigation placement and command access on the target panel. Check light and dark modes and the back link. See [layout coverage](../../docs/process-display.md).

65. Choose Sky and Dark in Graphics catalog. Select **New machine with Sky** and verify the wizard opens in Sky dark mode without a gateway connection. Download a Tide dark starter from the project catalog and a Sky light starter from the interactive demo. Import each via **New machine → Identity → Use a custom profile**. Confirm the 1920 px width, chosen mode, six pages and offline controller. Change the project ID and verify the exported theme and view. On OpenWebHMI check blue navigation and Start in both modes.

66. Select OpenWebHMI in both modes and confirm that the navigation, Start and selected modes show white text and icons on blue. Check that Configuration fits on desktop and phone. Verify the Process display keeps its neutral controls and blue readings.

67. Open New machine in OpenWebHMI, check the state, local clock, sidebar icons and compact controls in Disconnected and Simulate. Change to another palette and back. Confirm the page and simulated counts persist.

68. Connect to a [managed report release](../../docs/python-reports.md) using simulated tags. Choose Reports, run the calculation and refresh. Compare CSV, PDF and the run log with the Runtime and CLI. Sign in as Viewer and check rejection.
69. Open the [simulated batch project](../../docs/python-databases.md). Select `flow` in Scripts, expand Database grants and compare the read and insert permissions and column order with `project.toml`. Run Recent batches and compare the first batch ID in CSV and PDF.
70. Open the [scheduled flow project](../../docs/python-jobs.md) in Scripts. Select `flow` and compare its service, delay, timeout and read paths with `scripts/scripts.json`. Confirm the panel shows that tag writes are disabled.
71. Load the [on-demand flow check](../../docs/python-on-demand.md). Open Jobs and confirm no run starts until Run job is selected. Refresh, compare the percentage and result with the CLI, then check that another operator cannot see the result.
72. Run the [flow check](../../docs/python-on-demand.md#search-private-job-history) and wait for completion without pressing Refresh. Open History, search for the run ID and compare the original revision, result and log with the CLI after a gateway restart.
73. Add the [quality check](../../docs/python-on-demand.md#configure-a-job-catalog). As Administrator, switch between both jobs and verify separate results and history. As Operator, confirm only Check flow is available.
74. Add [Estimate batch](../../docs/python-on-demand.md#declare-typed-job-parameters) and open it as Administrator. Verify that 61 minutes prevents submission. Enter 2.5 minutes and batch ID UI, select m3 and check include quality. At 1,234 L/min expect `UI: 3.085 m3 (good)`. Switch jobs and confirm the fields disappear.
75. Publish [calculation limits](../../docs/python-capacity.md#configure-calculation-limits) with one worker. As Administrator, refresh Jobs and Reports to compare busy slots, queued runs and rejected starts with the CLI. Confirm an Operator with job access sees no Project capacity section.
76. Load the [scheduled metric example](../../docs/python-jobs.md#choose-a-recovery-policy). Select the script and compare the missed-period policy and retry count with the registration. Verify the same schedule in the store owner's CLI.

77. Run the [machine browser regression](../../docs/agent-projects.md#verify-the-rendered-machine). Compare the oversized and corrected station labels. On the corrected dark Fern overview confirm the navigation sits above the content, both station buttons have readable names and Start and Stop remain separate from navigation.

78. [Follow agent saves](../../docs/agent-projects.md#follow-agent-saves) from a working copy in Chrome or Edge. Advance one cycle. Save incomplete JSON, confirm the error and cycle count, then restore the same bytes. Pause updates, rename a station and save. Resume and check the new revision, label and reset counters. Stop following and import a file manually.

79. In an isolated editable project with two disabled Python scripts, open two Designer sessions. Edit A and switch to B before autosave. Save A from the other session. Return to A, verify [both copies](#resolve-python-source-conflicts), merge and save. Repeat with discard. Check B is unchanged.

80. In an isolated editable project change Dropdown options, leave the JSON incomplete, navigate to another screen and use **Resume** to finish it. Duplicate a container twice, change one nested label and verify all three labels independently after reload.
81. Open a screen in two sessions. Save different labels in the same screen and [compare the conflict](#resolve-screen-edits). Verify that a third change during comparison blocks replacement again. Try a separate screen and check that its changes save independently.
82. Disconnect the test gateway with unfinished JSON. Check that the editor stays open during the automatic retry. Restart the gateway and select **Reconnect** if needed. Confirm the text remains available and that failed commands have not been repeated.
83. Use simulated feedback in both default and Material controls. While feedback changes, type in NumericInput and drag a release-mode Slider. Verify typed text and drag position remain stable. Check that a clean blur and a canceled drag send no writes. Verify changed values commit once and controls return to current feedback.

84. [Preview a local workspace](../../docs/agent-projects.md#preview-a-workspace-in-designer). Check that the private session fragment disappears, duplicate reads retain simulation state, partial saves show an error and a complete candidate refreshes the same tab. Pause, resume and stop the CLI. Reload and verify that the original link is required.
85. [Review simultaneous edits](../../docs/screen-revisions.md#review-simultaneous-edits-in-designer) on a disposable script-free project. Edit a title and label locally, then stage a competing title and a separate label from the CLI. Check both independent edits survive the title choice, applying leaves the gateway untouched and staging leaves Runtime unchanged. Repeat after an administrator publishes and check that local text remains available for copying while saves are blocked.
86. [Recover an interrupted submission](../../docs/screen-revisions.md#recover-an-interrupted-submission). For the two-session browser test, build the debug gateway and Designer, then run `node scripts/test_screen_sessions.ts` with Node 24 and Chrome. Keep the build unchanged during the run. The test uses temporary projects and loopback ports, interrupts a connection and rotates the test session key.
87. Check [signal freshness](../../docs/gateway-drivers.md#monitor-signal-freshness) in Runtime with a simulated periodic numeric tag. Bind a value display, trend and input to the tag. Start at zero, pause samples while keeping the connection open, then resume at zero. Verify stale feedback, a gap in the trend and a disabled feedback-bound input during the pause. Verify recovery at zero and distinguish it from a tag with no sample.
88. In Runtime, subscribe to the same AlarmTable from two signed-in Operator sessions and one Viewer. Use a simulator to trip a fault, return it to normal without acknowledgment and trip it again. Check that **Normal · needs ack** and the new active row have different trip IDs, even with **Max completed events** set to one. Restart the gateway and sign back in. Both Operators should select the older trip and acknowledge it. Confirm that all three displays agree on the winning operator in All, that the newer trip stays active, and that the Viewer cannot acknowledge. See [journal migration](../../docs/architecture.md#alarm-journal-migration-and-recovery).
89. Use the [machine command simulator](../../docs/machine-commands.md#reproduce-without-hardware) in Runtime. Review 15 rpm and 19 rpm in separate Operator sessions before confirming both. Check for one acceptance and one rejection, independent actual feedback and a read-only Viewer with the observed decision. Verify that a rejected request never replaces the actual value.

90. [Inspect live bindings](../../docs/agent-projects.md#inspect-live-bindings) beside an operator browser. Confirm the same good value, check the command buttons stay disabled and switch pages. Change a draft label and confirm the published screen stays unchanged. Disconnect and verify that values disappear until a fresh sign-in. Select **Return to simulation** to resume synthetic feedback.

91. From **Preview project**, open [the pressure package](../../examples/authoring/pressure-badge.owhmi) and check that **Header pressure** shows **320.0 kPa** and **Good** with fixed simulation values. Verify no live inspection or cycle controls appear. In a disposable authenticated project, open a Container and select **Add child** → **PressureBadge**. Bind **value** to an existing numeric pressure tag. Change the label, wait for the save, reopen the view and verify its ID, package version and binding are unchanged. Check the same label and feedback in Runtime. A blank label must keep the edit unsaved until corrected.

92. Repeat the [signal freshness check](../../docs/gateway-drivers.md#monitor-signal-freshness) with Gauge and ProgressBar bound through `value` and Indicator bound through `state`. With both widget packs, verify that bound displays show **UNAVAILABLE** until the first sample. Confirm zero, **STALE** on expiry, **BAD** on disconnect, then zero again after recovery. Check that the needle and fill disappear during loss, the Indicator's accessible name matches the visible status and unbound controls keep their configured values.

93. With an isolated simulator, [interrupt the gateway during a command](../../docs/machine-commands.md#gateway-interruption-during-dispatch). Keep Runtime open. After reconnect, verify the original request ID, **Outcome unknown** and **Gateway interrupted** in the command details. Check that actual feedback comes from the simulator and only one command was sent. Open the same view as a Viewer and verify that the observed outcome appears without write access.

94. Open **All states** in a simulated AlarmTable as an Operator and a Viewer. Set **Clear retention ms** to 5000. Acknowledge an older normalized trip while a recurrence remains active. Change the recurrence's quality while the cleared row is visible. Verify each browser removes the completed row five seconds after receiving the clear, even if the gateway clock differs. Repeat with the row pinned and check that unpinning starts a new five-second interval. The Viewer cannot acknowledge either trip.

95. As Administrator on an isolated gateway, enter a new username and password in **Users**. Select **DraftAuthor** and verify that all other roles clear and become unavailable. Save the account, enter its username again and verify that only **DraftAuthor** is selected. Sign in with this account in a second browser and verify that Runtime, Designer and live inspection refuse access. Use the CLI to pull and stage a screen revision. Check that the Operator still sees the published screen after a reload.

96. Open the [two-drive preview](../../examples/authoring/drives.preview.json) and choose **Conveying**. Expand both drives, select **Manual** and press **Run drive** on Feed. Check that Feed reads 30 Hz and Discharge stays at 0 Hz. Select **High speed** for 60 Hz, then **Low speed** for 30 Hz. Stop Feed before running Discharge. Verify **Stop**, **Auto** and a simulated fault each release the manual output and reset both readings to 0 Hz.

## Resolve screen edits

In editable projects Designer keeps a separate save queue for each screen.
Changing selection leaves earlier edits queued. A delayed acknowledgement
advances the saved version and keeps later edits in the form. JSON list fields
commit on blur after parsing. Button write values also accept one typed tag
value. Use **Resume** to return to unfinished text or **Discard text** to drop
an invalid entry. Drafts live in the tab and can be lost on refresh or close.

If another writer saves the same screen, choose **Compare with gateway**.
Review the original, local and gateway copies. Finish incomplete JSON before
resolving. **Discard local screen edits** takes the displayed gateway copy.
**Save reviewed screen** replaces the entire screen, so incorporate any other
changes you need first. Designer checks the reviewed copy again on save.
If the screen was deleted, **Create missing screen** requires it to remain absent.

Use matching Designer and gateway builds. The WebSocket command
`project.save_view` includes `request_id`, `project_id`, `view` and `base`
(the last accepted screen, or null for creation). The store checks the screen
under its writer lock before saving. It rejects unsupported fields in existing
source that a typed save would lose. The response is `project.save_result` or
`project.save_rejected` for the corresponding request. Other screens can change
independently. Managed projects still require the revision workflow. Direct
filesystem writers and legacy unconditional saves bypass this protection.

After a connection loss, Designer attempts one reconnect with the existing
session, restores subscriptions and checks project access. Keep the tab open
and use **Reconnect** if the attempt fails. Compare any rejected writes before
retrying. The client never resends interrupted writes. If the session expired,
copy unsaved work before signing in again.

## Resolve Python source conflicts

Connected Designer keeps unsaved Python text in this tab when you switch
scripts or modules. Reopen the script to resume editing. Resolve drafts before
renaming or deleting the script. Closing or refreshing the tab can lose drafts.

When another writer saves through the gateway, a clean editor refreshes. With
unsaved changes, Designer shows the original text and gateway text above your
local draft. Edit the local draft to combine the changes. **Save reviewed draft**
resumes autosave against the displayed gateway copy. A later change triggers
another comparison. **Discard draft and use gateway source** drops local edits.
If the source is unavailable, copy your draft somewhere safe before closing the
tab and use **Reload and compare** after access returns.

Use matching Designer and gateway builds. The editor sends a
`project.save_artifact` request for `script_source` with a request ID and
`{ "base_source": "...", "next_source": "..." }`. The gateway checks the exact
UTF-8 source under its project-store writer lock. A rejected comparison returns
`project.save_rejected` with the request ID and a message. No version is
allocated on mismatch. Older gateways require the legacy `source` field and
cannot apply these conditional requests.

This protects editor autosaves in editable projects. Legacy unconditional
writes, script registration changes and direct filesystem writers do not share
the comparison guarantee. The offline machine preview is separate.

## Manual smoke -- Beckhoff TwinCAT 3

Current scope: `backend: "auto"` prefers the Windows TwinCAT-router backend through Beckhoff `TcAdsDll.dll` when TwinCAT is installed, and falls back to the pure Rust `ads = 0.4.4` plain ADS-over-TCP backend otherwise. Direct plain TCP to an XAE-created Secure ADS target is expected to fail; use the router backend for those routes.

1. Setup: install TwinCAT 3 XAR/XAE or use an existing TwinCAT 3 target. Confirm the target AMS Net ID, for example `192.168.1.10.1.1`, and confirm the OpenWebHMI gateway machine has an AMS route to that Net ID. For Secure ADS, run the gateway on a Windows machine where TwinCAT's own route works.
2. PLC project: create a minimal TwinCAT 3 PLC project with `MAIN.bRunning : BOOL`, `MAIN.nCounter : INT`, `MAIN.fSetPoint : REAL`, and `MAIN.sStatus : STRING(80)`. Use the sample `MAIN.PRG` in `examples/twincat-smoke/README.md`, activate the configuration, and start the PLC runtime on port `851`.
3. OpenWebHMI project: configure an ADS driver with `backend: "auto"`, `host`, `ams_net_id`, `tcp_port: 48898`, and `ports: [851]`. Add four tags bound to `851:MAIN.bRunning`, `851:MAIN.nCounter`, `851:MAIN.fSetPoint`, and `851:MAIN.sStatus`.
4. Browse test: connect from the designer project explorer and verify the four symbols appear in the ADS browse tree with types `BOOL`, `INT`, `REAL`, and `STRING(80)`.
5. Read test: observe `MAIN.nCounter` incrementing in the runtime view. Confirm direct reads return changing values.
6. Write test: write `42` to `MAIN.nCounter` from a `NumericInput` component and confirm TwinCAT Online view reflects the new value.
7. Notification test: change `MAIN.bRunning` from TwinCAT Online view and confirm the runtime receives the update via native ADS device notification, not by a polling read. With `RUST_LOG=openwebhmi_driver_ads=trace`, check for `ADS native device notification update`.
8. Reconnect test: stop the TwinCAT runtime and observe OpenWebHMI quality degrade to Bad. Restart TwinCAT and confirm quality recovers and notifications resume without restarting the gateway.
9. Handle leak check: reconnect 50 times by repeatedly stopping and starting the TwinCAT runtime or disconnecting and reconnecting the driver. Confirm TwinCAT's notification handle pool stays bounded; the OpenWebHMI subscription guard should delete notification handles on every disconnect.
