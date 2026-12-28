# Machine profiles and the New Machine Wizard

OpenWebHMI is pre-alpha. Start with the browser simulation. The Rockwell example is a separate monitoring project. No hardware is required to follow the first three sections.

| Workflow | Data source | What it does |
| --- | --- | --- |
| Automated Cell 1 | Browser memory | Four-second cycles, fault recovery, sample records and a simulated camera |
| Designer · Disconnected | None | Renders the selected layout with missing data and disabled commands |
| Designer · Simulate | Local reducer | Starts a fresh sample shift. Advance one cycle manually |
| Rockwell monitoring | Rust gateway and EtherNet/IP driver | Reads configured tags from the explicit endpoint. The checked-in fixture targets loopback |

The wizard never connects to the endpoint. A stopped driver cannot switch the runtime into simulation. The standalone illustrated demo includes host code. Importing a widget alone cannot recreate its conveyor, camera or fault controls.

**Agent-first path for the full monitoring view** — use [the 18-tag Rockwell contract](rockwell-cell.md) for counters, operator text, result and line status. The wizard below is a smaller seven-BOOL configuration.

Use the [graphics catalog](graphics-catalog.md) to select components. Identity accepts a palette, mode and optional logo. For a themed runtime, download theme.json at Export and save it in the project’s theme directory. See [project branding](theme-editor.md#project-palettes-and-logos).

## Catalog starters

Choose a layout in the [project catalog](https://openwebhmi.com/#palettes) and download its starter. In the [interactive demo](https://openwebhmi.com/play/), select any light palette, then use **Designer starter** (the download icon on small screens). The offline ZIP offers the same download. A running cycle, inspection record or simulated fault is never saved in the profile.

1. Launch Designer as described in section 2. Open **New machine → Identity → Use a custom profile** and select the downloaded `.profile.json`.
2. Set a unique project ID, name and optional logo. The six-page Machine HMI starts offline at 1920 px with your palette and mode. Adjust equipment, pages and panel width before exporting.
3. Compare **Disconnected** and **Simulate**, then export the profile, view, theme and project. The offline project has no driver. Controller mapping is a separate engineering step.

Agents can fetch `https://openwebhmi.com/starters/<lowercase-theme>-light.profile.json`, for example `sky-light.profile.json`. Preserve the exact palette name inside the JSON. Keep the controller offline while adapting the project.

The profile reuses the machine frame, themed navigation and standard page widgets. To adapt the exact inspection graphics, start from [Cell](../apps/runtime-web/src/cell/Cell.tsx), [the overview panels](../apps/runtime-web/src/cell/InspectionOverview.tsx) and [the drawings](../apps/runtime-web/src/cell/CellDrawings.tsx). Run section 1 with `/automated-cell-1.html?theme=Sky`. Those panels use local simulation records and need project-specific bindings for real equipment.

## 1. Try the inspection line

Use Git, Node.js from [the version file](../.node-version) and pnpm from [package.json](../package.json). On a PC or laptop, open a terminal and run these commands. Skip cloning if you already have the checkout.

```sh
git clone https://github.com/sergiogallegos/OpenWebHMI.git
cd OpenWebHMI
pnpm install --frozen-lockfile
pnpm --dir apps/runtime-web demo:cell
```

The install requires network access. Open the local Vite address with `/automated-cell-1.html` appended. Stop the line, choose Manual and run Single cycle. Check the next part in History. Return to Auto, start and simulate a jam. Review Diagnostics and Alarms, clear the obstruction, reset and start again. Reload to reset the sample. Ctrl+C stops the server.

See the [complete walkthrough](../examples/projects/automated-cell-1/README.md), [gallery](../apps/website/public/screenshots/) and [shareable PDF](../apps/website/public/OpenWebHMI-brochure.pdf).

## 2. Generate a machine

In another terminal at the repository root, run `pnpm --dir apps/designer exec vite --host 127.0.0.1`. Select **New machine** before login, or append `/?machine` to the printed origin. The existing gateway editor still targets its configured demo project. Use the wizard exports for another project ID.

![Profile preview](../apps/website/public/screenshots/automated-cell-1-wizard.png)

1. **Identity** selects a project ID, title, starting template and panel width. Machine HMI, Production line, Process control and Monitoring dashboard are page presets built from the same inspection components. Blank starts with an empty Overview inside the machine shell. Load a version 1 profile JSON to reuse a custom configuration.
2. **Equipment** selects device cards, pages and the standard command group. The selected devices also determine the I/O rows. Auto mode, fault and start permission remain standard channels. The panel width controls the preview. The exported view adapts to the browser.
3. **Controller** defaults to Offline. Selecting Rockwell resets the page selection to monitoring, removes commands and returns to Disconnected. Review the endpoint and BOOL addresses. Selecting Offline again restores the template defaults. Explicit Simulate always uses the local sample, even on a Rockwell layout.
4. **Export** sets the view access rule. Restricted views include Administrator and the selected role. The rule controls opening this view. It does not restrict tag subscriptions or grant commands. Use a dedicated Viewer account for monitoring. Exporting downloads files and leaves running projects unchanged.

Select **Save revision** to keep a snapshot in this browser’s local storage. Change the ID to clone it. Select an earlier revision to restore its settings, then save again to retain a new revision. Changing the profile or preview mode resets the sample shift. Revisions contain endpoint and tag metadata. Use an approved workstation, keep private exports outside the public repository and download a profile before clearing browser data.

| File | Purpose |
| --- | --- |
| `<id>.profile.json` | Wizard input. Reopening regenerates the layout with the current template |
| `*.owhmi-widget` | Insert the component tree into a disposable Designer Container. Recheck bindings and view access in the destination |
| `machine.json` | Editable schema-v1 view, including the optional role list |
| `project.toml` | Gateway project metadata. Offline exports omit drivers. Rockwell exports include the selected mappings |

Keep these paths under a separate project root. The directory name must equal the ID. The driver ID must match each logical path prefix. Preserve the exported files in version control to reproduce an exact revision after template changes. The wizard does not deploy, merge manual edits or roll back a running gateway.

```text
projects/
  cell-01/
    project.toml
    views/
      machine.json
```

## 3. Exercise the Rockwell driver without hardware

The [exported profile](../examples/machine-profiles/cell-01.profile.json), [gateway project](../examples/machine-profiles/cell-01/) and [simulator file](../examples/machine-profiles/Sim.toml) form one fixture. Leave its host at 127.0.0.1. Use the [Rust prerequisites](contributing.md) and pinned toolchain. Run one command per terminal in the checkout. In the gateway terminal, provision a persistent [audit key](deployment/gateway-data.md#audit-key-and-session-secret) in `OPENWEBHMI_AUDIT_HMAC_KEY` before launch.

```sh
cargo run --locked -p sim-rockwell -- --bind 127.0.0.1 --port 44818 --config examples/machine-profiles/Sim.toml
```

```sh
cargo run --locked -p openwebhmi-gateway -- --dev-insecure --project examples/machine-profiles/cell-01/project.toml
```

```sh
pnpm --dir apps/runtime-web exec vite --host 127.0.0.1
```

The gateway listens on loopback port 8080. Use the development secret only for this local test. A fresh auth database logs a generated admin password once. Rotate it immediately. An existing database retains its accounts. Open the Vite origin with `/?project=cell-01&view=machine`, sign in and choose I/O. Use the port printed by Vite if another demo is already running. Stop the processes with Ctrl+C.

| Logical signal | Simulator BOOL | Expected |
| --- | --- | --- |
| infeed | InfeedReady | true |
| vision | VisionOnline | true |
| outfeedClear | OutfeedClear | true |
| running | Running | true |
| auto | AutoMode | true |
| fault | Fault | false |
| startAllowed | StartAllowed | false |

The simulator holds these values. A connected gateway alone does not prove good PLC data. Check the quality of every channel. If login succeeds but the view fails, verify project folder, view ID and roles. If the signals are missing, check the simulator config, address, driver prefix and gateway logs. Never substitute good synthetic readings for a failed connection.

## Physical Logix monitoring

**Unverified on hardware.** This checklist is for an authorized, isolated test system under the responsible controls engineer’s supervision. Keep machine control, interlocks and safety functions in the controller. No command policy is required to read these signals.

1. Create a private profile with a new ID. Confirm controller model, firmware, IP address, route, tag definitions and acceptable polling load with the site owner. Use existing approved controller-scoped BOOL tags with Read Only external access. See [Rockwell’s External Access reference](https://www.rockwellautomation.com/en-us/docs/studio-5000-logix-designer/37-01/contents-ditamap/about_external_access.html). Never change production tag permissions to make a demonstration work.
2. Select Rockwell, map the signals and review the generated files. The wizard accepts simple unique tag names and IPv4 endpoints. It cannot check controller data types or discover addresses. Verify the actual BOOL types and meanings independently. Skip incompatible channels or defer the test if the fixed signals cannot be mapped.
3. The [driver](../crates/driver-rockwell/src/eip_client.rs) defaults to port 44818. The export requests a 500 ms poll interval. Slot zero omits explicit routing. A positive slot adds a backplane hop. For a verified explicit backplane route, including slot zero, the adapter accepts `route = "1,0"` under `[drivers.config]`. Do not guess the route. Multi-hop paths are outside this example.
4. Review the network boundary, user database and credentials. Keep the browser and gateway on the same approved test host with the gateway bound to loopback. Supply distinct values for `OPENWEBHMI_JWT_SECRET` and `OPENWEBHMI_AUDIT_HMAC_KEY` through the site secret mechanism and provision a Viewer account. Use authenticated TLS and the appropriate `VITE_GATEWAY_URL` for a separately reviewed remote deployment. Never commit secrets or use the local development secret option for physical equipment.
5. After approval, with only the private project under the designated store, run `cargo run --locked -p openwebhmi-gateway -- --bind 127.0.0.1:8080 --project projects/<id>/project.toml` with the actual path substituted. Use the runtime command from section 3 and open `/?project=<id>&view=machine`. The example contains no writable controls. This is not a gateway-wide write prohibition. Keep the controller permissions and Viewer role in place.
6. Compare all values with the engineering workstation. Record quality, timestamp, route, mapping and expected state. On a discrepancy stop the test and close the gateway. Only exercise connection loss and recovery under a separately approved procedure. Do not issue writes, force values or run a machine for this walkthrough.

Any future named actions require a separate reviewed [command policy](machine-commands.md). The sample command test uses an isolated simulator with different request tags.

## Implementation and checks

[Profile generation](../apps/designer/src/lib/machineProfile.ts) clones the shared [view](../examples/projects/automated-cell-1/views/machine.json), scopes tag paths and selects pages. The [wizard](../apps/designer/src/modules/MachineWizard.tsx) and browser demo share the [renderer](../packages/component-library/src/ViewRenderer.tsx) and [simulation reducer](../examples/projects/automated-cell-1/simulation.ts). Records remain in memory. Revisions store configuration only. Durable history, automatic migrations and physical camera transport remain open.

```sh
pnpm -r typecheck
pnpm -r test
pnpm -r build
pnpm --dir apps/runtime-web build:cell
cargo build --locked -p sim-rockwell
OPENWEBHMI_SIM_RUNNING=1 cargo test --locked -p openwebhmi-gateway --features sim-tests --test phase1_e2e machine_profile_reads_loopback_rockwell_as_viewer
```

In PowerShell set `$env:OPENWEBHMI_SIM_RUNNING = "1"` before running the Cargo test command without the inline prefix. Without that variable the test skips. The test copies the fixture, substitutes an ephemeral loopback port, opens the machine view as Viewer and compares seven good Boolean readings without writing. The Designer tests compare regenerated files with the fixture. See [agent instructions](../examples/projects/automated-cell-1/AGENTS.md) for adapting the demo.
