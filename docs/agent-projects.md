# From a machine description to a local HMI

This experimental workflow creates a simulation for a station-based machine. Write the JSON specification [in your editor](engineering.md) or ask an external coding agent to translate the prompt. The Rust CLI builds the project deterministically. Designer renders the resulting view with the shared HMI components. No AI account, model or controller is required once you have the specification.

Already have a generated HMI? [Edit a candidate, compare revisions and simulate the changes](agent-edits.md). [Transfer a package and rehearse rollback](offline-packages.md).

For your own project, start with the [requirements template and acceptance examples](requirements.md). Ask the agent to translate supported requirements into the JSON specification and list gaps separately.

## Choose the input

- **Requirements first.** Use [the versioned brief](requirements.md#generate-from-a-structured-brief) when you need operator goals, proposed controller addresses, missing mappings and acceptance checks. Run `project plan --requirements FILE` before `project init DEST --requirements FILE`. The catalog exposes `requirements_schema`.
- **Existing machine specification.** Run `project plan --spec FILE` to see the revision, simulated signals and package manifest before writing files. Use `project init DEST --spec FILE` below for the lower-level machine layout. Both paths produce the same offline project format. Keep the brief and its reports outside the generated directory.

## Create a standalone workspace

Run `owhmi --help` for JSON command discovery. Each entry in `commands` gives its argument syntax and effect. The values are `read_only`, `create`, `update_local_target`, `loopback_preview`, `gateway_pull`, `gateway_read` and `stage_draft`. Only local rehearsal install and rollback change an existing local rehearsal target. Only `project serve` opens a local preview listener. `owhmi project catalog` includes the same commands alongside the offline schemas. The [screen revision workflow](screen-revisions.md#pull-and-stage-from-the-cli) uses `project pull` to read a gateway into a new file, `project changes` to compare offline and `project submit` to stage a reviewed draft on that gateway. `project reconcile` checks the gateway after an interrupted submission without changing it.

After generating and validating a machine or pump project, create a fresh team folder. The example uses the [assembly draft](requirements.md#generate-from-a-structured-brief) and the CLI from the repository root.

```sh
target/debug/owhmi project migrate target/assembly-draft --to workspace-v1 --out target/team
target/debug/owhmi project validate target/team/project
target/debug/owhmi project preview target/team/project > target/team/preview.json
```

The workspace contains README.md, AGENTS.md, .gitignore and the generated tree in `project/`. The CLI validates the copy and returns its revision. The input stays intact. The migration preserves canonical project content and may normalize source formatting and line endings. It handles the directory layout of valid simulation projects only. Unsupported schemas, generated file drift and arbitrary Designer projects still require separate resolution.

Keep team notes and any reviewed requirements outside `project/`. The migration copies no external briefs, evidence, Git history, hooks or private databases. Check the files for sensitive information before explicitly initializing or sharing a repository. The command never calls Git. Use a new destination after a partial filesystem failure.

On another checkout run `owhmi project validate project --revision EXPECTED_ID` from the workspace root. Supply the reviewed ID from the original handoff. A mismatch returns exit 2 with `revision_mismatch` and the actual revision. This verifies the simulation tree only. Review surrounding documentation separately.

## Check where a tag is used before editing

Run the read-only impact query against a local source directory. Copy the
returned `revision` into the second command to repeat the check on the same
source. Use a complete, case-sensitive tag path.

```sh
target/debug/owhmi project impact examples/projects/phase1-demo --tag rockwell-1/Pressure
target/debug/owhmi project impact examples/projects/phase1-demo --tag rockwell-1/Pressure --revision EXPECTED_ID
```

Each entry in `references` identifies a resource, file, reference kind and
location. Follow JSON pointers in the parsed configuration and one-based
`line:N` locations in Python. For a generated pump project, querying
`header/pressure` also finds `pump.spec.json` at `/pressure_binding`. Edit
the source specification and regenerate into a new folder.

Review `unresolved` before deciding whether to change a tag. The scanner
recognizes simple literal first arguments, including `path=`, in
`system.tag.read`, `system.tag.write` and both forms of
`system.on_tag_change`. It marks computed, escaped and split arguments on
recognized call lines as `python_dynamic`. Every Python file also receives
`python_review` because aliases and other expressions can hide uses.
Literal matches are candidates. The query never imports or runs scripts.

Exit 2 with `tag_missing` retains the revision and unresolved locations.
A missing static reference alone cannot establish that a tag is unused.
On `revision_mismatch`, review the changed source before querying again.
See [diagnostic replay](diagnostic-replay.md#inspect-tag-impact-offline)
for file limits and exclusions.

## Give your coding agent this prompt

> Read docs/agent-projects.md and use the offline OpenWebHMI project CLI. Create an Assembly Cell HMI in a fresh folder with the Fern light palette. Loading has feed and index motors plus clamp and lift cylinders. Inspection has a discharge motor, locator and reject cylinders and a camera. Set operator_pages and faceplates to true. Include the overview, station pages, production, alarms, I/O, maintenance and Auto and Manual controls. Preserve stable IDs from examples/authoring/assembly.json. Suggest read-only Rockwell feedback names. Validate the project, generate a preview and test each manual device, both modes, cycle counts, alarm history, I/O and maintenance in Designer. Give me the project path, preview file, screenshots, observed results and any assumptions or unsupported requests. Do not contact a PLC, run project scripts, publish or deploy.

For another machine, change the station names and equipment in the prompt. Ask for clarification when a signal's meaning is unclear. Report unsupported requirements explicitly. Do not substitute another device type.

## Try the sample

With the repository toolchains installed, run from the repository root. The build may need to fetch locked dependencies. The built CLI runs offline without Node, Python, a gateway or a model provider. Use an empty **parent** workspace you control. The example uses a temporary directory on macOS or Linux.

```sh
cargo build --locked -p openwebhmi-cli
work=$(mktemp -d)
echo "$work"
target/debug/owhmi project catalog > "$work/catalog.json"
target/debug/owhmi project init "$work/assembly" --spec examples/authoring/assembly.json
target/debug/owhmi project validate "$work/assembly"
target/debug/owhmi project inspect "$work/assembly" > "$work/inspection.json"
target/debug/owhmi project preview "$work/assembly" > "$work/preview.json"
```

Check the exit code after each command. Stop on failure. Keep redirected files outside the generated folder. Use a permanent location for work you want to keep. On Windows use the built `target\debug\owhmi.exe` and an available destination path.

For the browser preview, install repository dependencies with `pnpm install --frozen-lockfile` once, then run the following command.

```sh
pnpm --dir apps/designer exec vite --host 127.0.0.1
```

Open the printed address and select **Preview project** before login, or append `?preview`. Choose the generated preview JSON. To try the example without building Rust, use [assembly.preview.json](../examples/authoring/assembly.preview.json) directly.

1. Check the offline simulation badge and the initial stopped state. **Advance one cycle** is disabled.
2. Press **Start** and advance one cycle. The counter reads 1. Open **Loading** and verify the feed motor is running and the clamp is extended.
3. Open **Inspection**. Confirm the camera is online. Advance another cycle and check that the cylinders retract.
4. Select **Simulate fault**. Both stations report a fault, the camera goes offline, the alarm count reaches 1 and Start is blocked.
5. Select **Clear fault**. The alarm count returns to 0. The machine stays stopped until a new Start. Start, press **Stop** and verify the count stays at 2.
6. Open **Alarms**. Check that the active count is zero and the journal contains both the raised and cleared events for cycle 2. The newest event appears first.
7. Select **Manual** while stopped. Start stays disabled. Press **Single cycle** three times. In **Production**, verify four accepted parts, one reject and 80% yield at cycle 5. Each bar shows cumulative yield at the indicated cycle, up to eight cycles.
8. Check **Maintenance** for one fault event, three cycles since the fault and three manual cycles. Open **I/O** and compare all eight device labels and proposed feedback names with `mapping.json`. Quality and age reflect the local fixture.
9. Return to **Auto**, press Start and verify mode changes and Single cycle are blocked until Stop. A fault blocks both modes from cycling. Clearing it preserves the selected mode and leaves the cell stopped.

Every fifth simulated part is rejected. Manual cycles increment the counts without starting continuous operation. Auto advances only when the operator presses **Advance one cycle**. The last 100 alarm transitions stay in browser memory until the preview is reloaded. No acknowledgment or historian service runs.

In Auto this fixture toggles all cylinders together and applies a global fault. Camera status is synthetic. The simulation does not model machine sequencing, camera acquisition or PLC interlocks.

## Preview a workspace in Designer

Run these commands in PowerShell from the repository root with the pinned Rust,
Node and pnpm versions. Use a fresh destination for the sample. For an existing
generated machine, skip `project init` and replace `target/assembly-review` with
the project directory. In a standalone checkout select its `project` subdirectory.

```powershell
pnpm install --frozen-lockfile
pnpm --filter @openwebhmi/designer build
cargo build --locked -p openwebhmi-cli
target/debug/owhmi.exe project init target/assembly-review --spec examples/authoring/assembly.json
target/debug/owhmi.exe project serve target/assembly-review --designer apps/designer/dist
```

1. Open the full `url` from the startup JSON in a local browser. Keep the link
   private. Anyone on the machine who has it can read the simulation while the
   service runs. Leave the terminal open. No browser file permissions are needed.
2. Check **Read-only workspace** and the revision. In a second terminal run
   `target/debug/owhmi.exe project validate target/assembly-review` to compare IDs.
   Run a simulated cycle. Choose **Check now** and verify the counter stays put.
3. Have the agent [generate a separate candidate](agent-edits.md#rehearse-the-change)
   and review its diff. Apply the reviewed source changes in the selected checkout.
   Designer rescans on focus and every 1.5 seconds. **Pause updates** holds the
   displayed revision. **Resume updates** reads the latest complete project.
4. An incomplete save or Git conflict displays a diagnostic and retains the last
   valid simulation. Restore all matching generated files. A new accepted revision
   starts a fresh simulation. Compare its ID with the CLI before recording results.
5. Press Ctrl+C to end the session. A page reload clears the browser's in-memory
   credential. Reopen the original link while the process runs, or start a new
   process and use its new link. Do not paste session links into reports or Git.

The service reads a trusted local project and a separate trusted Designer build.
Use the build from this checkout. It serves the index and referenced JS/CSS
assets from memory. It never serves arbitrary project files. The default workspace
allows only its own simulation connection. Live inspection requires separate
authorization. The workspace service cannot execute Python, contact PLCs,
edit files or publish a project. Pump projects and remote workspaces
are outside this mode. Use [file following](#follow-agent-saves) for an individual
spec or requirements file.

The CLI binds to an operating-system assigned port on `127.0.0.1`. Designer
removes the credential fragment from the address bar and authenticates each
same-origin WebSocket upgrade at `/workspace`. The server checks the exact host
and origin. Each connection accepts a single `workspace.preview` request with
the browser's last accepted `base_revision` or null. The `workspace.snapshot`
reply echoes that base and carries a validated preview or diagnostic. The
browser discards mismatched replies. A rescan requires two complete validations
with matching content revisions. Rescanning leaves the filesystem
unlocked. Avoid untrusted local writers that can replace directories during reads.
The request limit is 1 KiB and the preview limit is 1 MiB.

Run `node scripts/test_workspace.ts` after both builds to check the service and
browser workflow using temporary projects under `target`. The test uses installed
Chrome. Set `STATION_CHROME` to the executable path for a different installation.

## Inspect live bindings

Use a trusted gateway that already publishes the tag paths in your machine
draft. For example, a gateway could map the Rockwell address `Cycles` to
`cell/cycles`. Suggested PLC tag names in a draft never configure a driver.
The portable starter project's `system/sim` signals do not supply `cell/*`.

1. Build Designer and the CLI as above. For the local workspace, explicitly
   allow the gateway's loopback address when starting the helper.

   ```powershell
   target/debug/owhmi.exe project serve target/assembly-review --designer apps/designer/dist --preview-gateway ws://127.0.0.1:8080
   ```

2. Open the returned workspace URL. Select **Inspect live bindings**, check
   the gateway address matches the flag, and sign in with a tag reader account.
   Select **Connect read-only**. The browser opens a separate socket at
   `/preview`. No draft, workspace link or operator token is sent to the gateway.
   For an imported preview in a separately hosted Designer, use a trusted
   `wss://` origin for remote access or a local loopback address. Omit paths,
   credentials and query strings. The CLI workspace accepts only
   `ws://127.0.0.1:PORT` and reports `preview_gateway` for invalid endpoints.
3. Check **Visible bindings** while switching pages. The table shows the
   tag path, provider prefix, current value, configured KPI unit if present,
   quality and gateway publication time in UTC. A gateway may itself use a
   simulator. Verify the actual driver configuration before drawing conclusions
   about a controller. The live indicator describes the connection.
4. The browser subscribes to the current page, command bar and header, up to
   64 distinct paths. A smaller gateway quota still applies. Missing paths
   stay empty. After the gateway first publishes one, reconnect or leave and
   re-enter the page to subscribe again. Samples with non-good quality are
   hidden. A good sample becomes stale after ten seconds based on the browser
   clock. Check clock synchronization and the source's update interval.
5. Disconnect or stop the gateway. Values disappear and inspection stays
   selected. Sign in again to reconnect. Choose **Return to simulation** to
   explicitly start a new local simulation. **Pause updates** controls draft
   rescans only. It does not pause the independent tag stream.

The [gateway policy](architecture.md#read-only-preview-sessions) applies to
every preview login, including administrators. The browser selects visible
paths. The gateway enforces tag read permission and the session limit. It
cannot verify which page an unpublished draft displays.

To reproduce the paired browser check, build Designer, Runtime, the CLI,
gateway and simulator from the same checkout, then run the following with
Chrome installed. The script uses disposable projects and two separate
browser profiles. It changes the draft and verifies that the operator view
and its published source stay unchanged.

```powershell
pnpm --filter @openwebhmi/designer build
pnpm --filter @openwebhmi/runtime-web build
cargo build --locked -p openwebhmi-cli -p openwebhmi-gateway -p sim-rockwell
node scripts/check_live_preview.ts
```

## Follow agent saves

Run Designer on localhost as above. In a second terminal at the repository
root, build the CLI and point the helper at a working copy of your machine spec.
Use the repository's Node version.

```sh
cargo build --locked -p openwebhmi-cli
node scripts/watch_machine.ts --spec examples/authoring/assembly.json
```

In **Preview project**, choose **Follow file** and select the temporary
`preview.json` printed by the helper. Use a trusted local source. Give the
browser read access only to that output file. If the browser lacks the file
picker API, use **Preview JSON** to import snapshots manually.

Change a station label in your working copy and save. The helper runs
`owhmi project preview --spec FILE` every 1.5 seconds and atomically replaces
the output when it changes. Designer checks every 1.5 seconds and on focus.
**Check now** rereads the output. A new snapshot starts a fresh simulation.
Identical output preserves the current page and counters. Partial JSON, Git
conflict markers and validation errors leave the last good simulation visible.
Correct the source to resume. **Pause updates** holds the visible revision
until **Resume updates** reads the latest file.

Use `--requirements FILE` for a machine brief or pass a generated machine
directory alone to check all generated resources for drift. Single-file
preview generates the candidate in memory and ignores neighboring files.
Directory checks can observe intermediate saves. There is no transaction lock.
Keep the helper running during review. A stopped helper leaves a static file,
so compare the displayed revision with fresh CLI output before accepting work.
Select **Stop following**, press Ctrl+C in the helper terminal and remove its
temporary directory after review. It may contain project details.

This is read-only offline simulation. It cannot merge connected Designer form
edits, publish, start Python or send PLC commands.

## Check a device faceplate

1. Stop the simulation, select **Manual** and open **Loading**. Expand **Feed motor** with a click or the Enter key. Check the proposed feedback name against `mapping.json`.
2. Press **Run motor**. The motor reports Running and the header identifies the active tag. Verify that the index motor and **Single cycle** are blocked. Only one simulated output can be active.
3. Collapse the card and open **I/O**. The simulated output stays active across navigation. Press the fixed **Stop** button and check that feedback returns to false.
4. Return to **Loading** and extend the clamp cylinder. Simulate a fault, clear it and verify that the clamp stays retracted. Repeat with **Auto** instead of a fault. A mode change releases the output.
5. Verify the inspection camera has feedback only. If the machine includes a valve, test Open valve and Close valve. Sensors also have feedback only.

These actions change local simulation state. No command addresses are generated. Keep `mapping.json` limited to read-only feedback. For offline Logix review compare proposed names, types and scope against an approved inventory, following the [offline Logix comparison guide](logix-inventory.md). Do not use the separate 18-tag demo profile as a substitute for a generated machine inventory.

## Simulate two variable-frequency drives

Open [the drive preview](../examples/authoring/drives.preview.json) in
Designer with **Preview project**. To regenerate it from the
[conveyor specification](../examples/authoring/drives.json), use a fresh
output directory and the same CLI build as the assembly example.

```sh
target/debug/owhmi project init target/conveyor --spec examples/authoring/drives.json
target/debug/owhmi project validate target/conveyor
target/debug/owhmi project preview target/conveyor > target/conveyor.preview.json
```

Both devices use `"kind": "vfd"`. The device ID determines each binding and
action name. Reordering the equipment array changes display order while
preserving the paths.

| Drive | Running feedback | Simulated frequency | Proposed read-only BOOL |
|---|---|---|---|
| Feed | `cell/device/feed` | `cell/feed/hz` | `HMI_feed_Running` |
| Discharge | `cell/device/discharge` | `cell/discharge/hz` | `HMI_discharge_Running` |

1. Select **Manual** and open **Conveying**. Expand **Feed drive**. Run it at
   30 Hz, select **High speed** for 60 Hz, then **Low speed** for 30 Hz.
   Discharge stays stopped at 0 Hz. Only one manual output can run at once.
2. Select **Stop drive**. Repeat on **Discharge drive** and check that Feed
   stays at 0 Hz. A stop, mode change or fault releases the manual output.
3. In **Auto**, press **Start**. Both drives show 30 Hz. A simulated fault
   stops both. Clearing the fault leaves them stopped.

The four faceplate actions are `simulation.device.<id>.on`, `.off`, `.low`
and `.high` under the same prefix. Omit `faceplates` for display only.
Frequency is a local simulation value. The example generates no PLC speed
address or writable command. The two presets change immediately and do not
model ramps or motor dynamics. The CLI rejects frequency paths that collide
with station or device feedback.

## Agent contract

- `project catalog` returns the standard graphics metadata, palette names and `machine_schema`. Use [the example](../examples/authoring/assembly.json) for the exact input shape. Generated layouts use a subset of the catalog.
- Use schema version 1, a named palette such as OpenWebHMI or Fern and light or dark mode. Provide 1–6 stations with 1–12 devices each. Supported kinds are `motor`, `vfd`, `cylinder`, `camera`, `valve` and `sensor`. Keep IDs globally unique and match `[a-z][a-z0-9_]{0,18}`. Use trimmed labels of 1–48 characters without controls. Station labels must be unique ignoring case. Overview is reserved. With `"operator_pages": true`, also reserve Production, Alarms, I/O and Maintenance. Omit the option for the compact overview and stations layout.
- Set `"faceplates": true` alongside `"operator_pages": true` to generate expandable equipment cards. Omit faceplates to preserve earlier station layouts.
- For approved local branding, set `logo` to a `data:image/png;base64,` URL containing a PNG up to 48 KiB with dimensions up to 2048 pixels per side. The CLI checks the signature, dimensions and header and end markers. Confirm the image renders in Designer. Leave the field out for the default OpenWebHMI mark. External URLs and file paths are rejected.
- `init` requires a new destination. On a write failure inspect the partial folder and retry in a fresh directory. The CLI never overwrites an existing project. No scripts, Git hooks or package installations are invoked.
- Commit the entire generated directory to its own repository if desired. The editable source is `machine.spec.json`. Preserve IDs when changing labels. Use the [edit and review commands](agent-edits.md) to prepare a new revision in a sibling directory. Keep credentials and runtime state elsewhere.
- `validate`, `inspect` and `preview` check this scaffold against the installed generator. They reject additional files except the root Git directory, symlinks inside the source tree, and drift in generated files. They accept CRLF line endings. Validation is specific to generated projects. It cannot validate arbitrary Designer exports or preserve manual edits during regeneration. Use a trusted local directory without concurrent writers.
- All commands emit JSON on stdout with `schema_version: 1` and `ok`. Exit 0 means success. Exit 2 includes `code`, `file` and `message`. For `spec`, correct the source. For `drift` or `unexpected`, review the named file before regenerating. For `destination`, choose a fresh path. Input files and browser imports are limited to 1 MiB.

## What the project contains

The project loader reads `project.toml`, `views/machine.json`, `theme/theme.json` and a disabled Python example under `scripts/`. The offline preview only needs the exported snapshot. It never enables a driver or runs the Python file.

`mapping.json` proposes one BOOL feedback name per device. A motor or drive uses Running, a cylinder uses Extended, a camera uses Online, a valve uses Open and a sensor uses Detected. These are suggestions for engineering review. Station readiness, status, cycles, commands, permissives and fault state are local simulation values. `alarm-proposal.json` stays outside the active alarm configuration until a real tag exists. The preview computes its own fault count.

Live device control, arbitrary screens, round-trip Designer edits, automatic migration, live PLC configuration, deployment packages and authenticated publication remain future work. The [Rockwell demo guide](rockwell-cell.md) describes a separate example with a different tag contract. Do not apply that mapping directly to this project.

## Verify the rendered machine

Use this optional browser check for a generated machine project. For a pump project use the [pump workflow](pump-station.md). Build from a trusted OpenWebHMI checkout with the pinned Node and pnpm versions. Use Chrome or set `STATION_CHROME` to a Chromium executable. The checker uses a disposable browser profile and an ephemeral loopback listener for built Designer assets. It imports the CLI snapshot through **Preview project**. No gateway login, project scripts or controller access are needed.

```sh
cargo build --locked -p openwebhmi-cli
pnpm --filter @openwebhmi/designer... install --frozen-lockfile
pnpm --filter @openwebhmi/designer build
node scripts/check_machine.ts PROJECT NEW_OUTPUT --revision REVIEWED_ID
```

Replace `PROJECT` with the generated folder, `NEW_OUTPUT` with a fresh sibling and `REVIEWED_ID` with the full candidate revision from planning or review. For a migrated workspace select its `project/` subdirectory. Keep outputs private because labels and proposed signals can identify equipment.

The checker validates the project before and after rendering and compares the imported revision. It reads device badges after two automatic cycles, Stop, simulated fault and recovery. For drive faceplates it runs each drive at both presets, checks neighboring drive frequencies on that page and captures each high-speed state. It captures each page stopped and the overview in fault at 1366 × 768 and 1024 × 768. It checks selected regions for overflow and overlap, verifies Start is blocked during fault and checks device labels against their card backgrounds at a minimum contrast ratio of 4.5 to 1.

| Exit | Meaning | Agent action |
|---|---|---|
| 0 | Scripted checks passed | Inspect the PNGs and any scrollable or collapsed content relevant to the brief. |
| 1 | Visual issues found | Inspect `issues` by page and screenshot. Correct the source in a new candidate, review the diff and run again with its new ID. |
| 2 | Invalid input, revision mismatch, browser or simulation failure | Read the diagnostic. Keep prior evidence separate. |

The JSON report on stdout is also written to `evidence.json` once the output directory is created. It includes screenshot filenames and SHA-256 hashes for completed captures. This file is separate from [reported requirements observations](requirements.md#review-reported-simulation-results). Do not mark a requirement passed unless its expected behavior was observed. The checks cover specific regions and simulated states. They cannot establish general accessibility, physical operation or publication readiness.

Run `node scripts/test_machine_visuals.ts` after the builds to rehearse the correction. It generates a valid dark assembly with an oversized station label, expects a failing visual report, renames the station using a patch and verifies the corrected screenshots and simulated readings. It also rejects stale revisions, output reuse and modified generated views.

## Repeat the checks

Run `cargo test --locked -p openwebhmi-cli` and `pnpm --filter @openwebhmi/designer test ProjectExplorer`. Rust compares the generated snapshot with the checked-in fixture and loads the source using ProjectStore. Designer tests import the same fixture, exercise the controls and reject a remote image property. Repeat the browser steps for a new machine and report any skipped checks.
