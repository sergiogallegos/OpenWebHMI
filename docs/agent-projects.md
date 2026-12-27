# From a machine description to a local HMI

This experimental workflow creates a simulation for a station-based machine. Write the JSON specification [in your editor](engineering.md) or ask an external coding agent to translate the prompt. The Rust CLI builds the project deterministically. Designer renders the resulting view with the shared HMI components. No AI account, model or controller is required once you have the specification.

Already have a generated HMI? [Edit a candidate, compare revisions and simulate the changes](agent-edits.md). [Transfer a package and rehearse rollback](offline-packages.md).

For your own project, start with the [requirements template and acceptance examples](requirements.md). Ask the agent to translate supported requirements into the JSON specification and list gaps separately.

## Choose the input

- **Requirements first.** Use [the versioned brief](requirements.md#generate-from-a-structured-brief) when you need operator goals, proposed controller addresses, missing mappings and acceptance checks. Run `project plan --requirements FILE` before `project init DEST --requirements FILE`. The catalog exposes `requirements_schema`.
- **Existing machine specification.** Use `project init DEST --spec FILE` below for the lower-level machine layout. Both paths produce the same offline project format. Keep the brief and its reports outside the generated directory.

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

## Check a device faceplate

1. Stop the simulation, select **Manual** and open **Loading**. Expand **Feed motor** with a click or the Enter key. Check the proposed feedback name against `mapping.json`.
2. Press **Run motor**. The motor reports Running and the header identifies the active tag. Verify that the index motor and **Single cycle** are blocked. Only one simulated output can be active.
3. Collapse the card and open **I/O**. The simulated output stays active across navigation. Press the fixed **Stop** button and check that feedback returns to false.
4. Return to **Loading** and extend the clamp cylinder. Simulate a fault, clear it and verify that the clamp stays retracted. Repeat with **Auto** instead of a fault. A mode change releases the output.
5. Verify the inspection camera has feedback only. If the machine includes a valve, test Open valve and Close valve. Sensors also have feedback only.

These actions change local simulation state. No command addresses are generated. Keep `mapping.json` limited to read-only feedback. For offline Logix review compare proposed names, types and scope against an approved inventory, following the [offline Logix comparison guide](logix-inventory.md). Do not use the separate 18-tag demo profile as a substitute for a generated machine inventory.

## Agent contract

- `project catalog` returns the standard graphics metadata, palette names and `machine_schema`. Use [the example](../examples/authoring/assembly.json) for the exact input shape. Generated layouts use a subset of the catalog.
- Use schema version 1, a named palette such as OpenWebHMI or Fern and light or dark mode. Provide 1–6 stations with 1–12 devices each. Supported kinds are `motor`, `cylinder`, `camera`, `valve` and `sensor`. Keep IDs globally unique and match `[a-z][a-z0-9_]{0,18}`. Use trimmed labels of 1–48 characters without controls. Station labels must be unique ignoring case. Overview is reserved. With `"operator_pages": true`, also reserve Production, Alarms, I/O and Maintenance. Omit the option for the compact overview and stations layout.
- Set `"faceplates": true` alongside `"operator_pages": true` to generate expandable equipment cards. Omit faceplates to preserve earlier station layouts.
- For approved local branding, set `logo` to a `data:image/png;base64,` URL containing a PNG up to 48 KiB with dimensions up to 2048 pixels per side. The CLI checks the signature, dimensions and header and end markers. Confirm the image renders in Designer. Leave the field out for the default OpenWebHMI mark. External URLs and file paths are rejected.
- `init` requires a new destination. On a write failure inspect the partial folder and retry in a fresh directory. The CLI never overwrites an existing project. No scripts, Git hooks or package installations are invoked.
- Commit the entire generated directory to its own repository if desired. The editable source is `machine.spec.json`. Preserve IDs when changing labels. Use the [edit and review commands](agent-edits.md) to prepare a new revision in a sibling directory. Keep credentials and runtime state elsewhere.
- `validate`, `inspect` and `preview` check this scaffold against the installed generator. They reject additional files except the root Git directory, symlinks inside the source tree, and drift in generated files. They accept CRLF line endings. Validation is specific to generated projects. It cannot validate arbitrary Designer exports or preserve manual edits during regeneration. Use a trusted local directory without concurrent writers.
- All commands emit JSON on stdout with `schema_version: 1` and `ok`. Exit 0 means success. Exit 2 includes `code`, `file` and `message`. For `spec`, correct the source. For `drift` or `unexpected`, review the named file before regenerating. For `destination`, choose a fresh path. Input files and browser imports are limited to 1 MiB.

## What the project contains

The project loader reads `project.toml`, `views/machine.json`, `theme/theme.json` and a disabled Python example under `scripts/`. The offline preview only needs the exported snapshot. It never enables a driver or runs the Python file.

`mapping.json` proposes one BOOL feedback name per device. A motor uses Running, a cylinder uses Extended, a camera uses Online, a valve uses Open and a sensor uses Detected. These are suggestions for engineering review. Station readiness, status, cycles, commands, permissives and fault state are local simulation values. `alarm-proposal.json` stays outside the active alarm configuration until a real tag exists. The preview computes its own fault count.

Live device control, arbitrary screens, round-trip Designer edits, automatic migration, live PLC configuration, deployment packages and authenticated publication remain future work. The [Rockwell demo guide](rockwell-cell.md) describes a separate example with a different tag contract. Do not apply that mapping directly to this project.

## Repeat the checks

Run `cargo test --locked -p openwebhmi-cli` and `pnpm --filter @openwebhmi/designer test ProjectExplorer`. Rust compares the generated snapshot with the checked-in fixture and loads the source using ProjectStore. Designer tests import the same fixture, exercise the controls and reject a remote image property. Repeat the browser steps for a new machine and report any skipped checks.
