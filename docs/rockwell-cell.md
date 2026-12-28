# Connect Automated Cell 1 to Rockwell Logix

For a complete assembly station with a Studio 5000 project, use [Cell 1 Assembly](../examples/projects/cell1/README.md). Its [physical bench results](../examples/projects/cell1/README.md#physical-bench-results) cover 59 tags, six named commands and three Ethernet pulls. This guide covers the original 18-tag read-only monitor.

**Start here for agent-driven work.** Give an agent the task below, an approved folder and a controller tag inventory if available. The agent handles generation, comparison, testing and release preparation. A controls engineer owns signal meanings, PLC project changes and commissioning approval.

> Prepare Automated Cell 1 for Rockwell monitoring using docs/rockwell-cell.md. Work in a private directory. Read the 18-signal contract, inventory the existing controller tags, propose exact mappings and identify missing or incompatible signals. Generate the profile, run offline validation and the loopback test, then stage a new release. Return a mapping diff, test evidence, launch command and rollback target. Leave disputed signals unresolved. Do not write to a PLC, modify controller logic, use production credentials, start a site gateway or deploy externally without explicit site authorization.

![Generated machine view using the Rockwell simulator](../apps/website/public/screenshots/automated-cell-1-gateway.png)

The agent generator uses the demo’s MachineLayout, KPI cards, line status, last result, equipment, operator messages and I/O monitor. The **gateway runtime** reads actual tags. The browser-only `automated-cell-1.html` always simulates. The [Designer wizard](machine-profiles.md) offers a smaller seven-BOOL monitoring preset. Its profile format differs from this agent mapping.

## Configuration tab

1. From a checkout with dependencies installed, run `pnpm --dir apps/runtime-web demo:cell`. Open **Configuration** on localhost. The public website and extracted ZIP provide instructions only.
2. For a first test keep `ac1`, `127.0.0.1`, slot 0 and the default 18 tags. For an authorized mapping, enter the project ID, controller IPv4 address and backplane slot and expand **Map 18 controller tags**. Check each name against the inventory. The Rust gateway uses the MIT-licensed [rust-ethernet-ip 1.2.1](https://github.com/sergiogallegos/rust-ethernet-ip) library.
3. Select **Download profile**. Move the JSON to a private folder and give your agent its path with **Copy agent instructions**. Use this file in place of the `init` output below. Run the loopback rehearsal separately with simulator defaults before staging any site mapping. Keep a copy because navigation discards unsaved edits.
4. After staging and starting the reviewed gateway, verify its project ID, endpoint and tag mapping independently. The monitor opens the project by ID. It cannot compare the running mapping with your draft. The runtime defaults to `ws://localhost:8080`. Set `VITE_GATEWAY_URL` before starting Vite if your authorized gateway differs.
5. Confirm the deployed target and select **Open gateway monitor**. Sign in as Viewer and check signal quality. **Return to simulation** opens a fresh simulation and leaves the gateway running. The browser never applies IP changes to a driver. The monitor omits machine commands. Enforce read-only access at the gateway and controller as well.

![Local configuration with simulator defaults](../apps/website/public/screenshots/automated-cell-1-configuration.png)

## Signal contract

Use [rockwell-tags.csv](../examples/projects/automated-cell-1/rockwell-tags.csv) as the machine-readable source of truth. It is a mapping contract, not a Studio 5000 import file. Each key becomes `<profile-id>/<signal>` in the HMI. The right-hand address can change without editing the view.

| Signal | Suggested controller tag | Logix type | Source and meaning |
| --- | --- | --- | --- |
| infeed | InfeedReady | BOOL | True when the infeed is ready |
| vision | VisionOnline | BOOL | Inspection head online |
| outfeedClear | OutfeedClear | BOOL | True means clear. A jam bit has opposite polarity |
| running | Running | BOOL | Drive running feedback, independent of the start request |
| auto | AutoMode | BOOL | Actual automatic mode |
| fault | Fault | BOOL | Latched fault state, including after obstruction removal |
| startAllowed | StartAllowed | BOOL | Controller-calculated start permissive |
| state | HMI_State | STRING | Running, Stopped or Faulted |
| message | HMI_Message | STRING | Current normal operator instruction |
| faultMessage | HMI_FaultMessage | STRING | Priority instruction during a fault. Empty string when clear |
| alarms | HMI_AlarmCount | DINT | Nonnegative count of active alarms |
| clock | HMI_Clock | STRING | Controller display time, HH:MM:SS |
| total | HMI_Inspected | DINT | Completed inspections this shift |
| passed | HMI_Accepted | DINT | Accepted count for the same shift |
| failed | HMI_Rejected | DINT | Rejected count for the same shift |
| yield | HMI_YieldPct | REAL | First-pass yield in percent, 0–100 |
| part | HMI_PartID | STRING | Last completed part ID |
| result | HMI_Result | STRING | Pass, Reject, Fail or Pending for that same part |

### New controller project

1. Have the agent prepare a tag review sheet using the loopback stage below. Compare the requested names with the offline Logix project before creating anything. The contract assumes simple controller-scoped scalar names.
2. In an authorized offline copy of Studio 5000 Logix Designer, use **Controller Tags → Edit Tags**. For each missing interface tag create a controller-scoped base tag with the exact name and data type above. Use standard STRING for text. Set **External Access** to **Read Only**. See [Rockwell’s access settings](https://www.rockwellautomation.com/en-us/docs/studio-5000-logix-designer/37-01/contents-ditamap/about_external_access.html).
3. The controls engineer must populate each tag from the real process. Creating empty tags alone does not create an interface. Keep the result and part ID synchronized, define shift resets and zero-production handling, and agree on fault text and signal polarity. Separate reads are not an atomic snapshot. Do not rely on this display for traceability or safety decisions.
4. Verify the controller project offline. Have the site owner review and separately authorize any change to installed PLC software. Export the actual tag metadata for comparison after commissioning. Never load the CSV example values into production.

### Existing controller project

**Optional inventory tool.** An external agent can use [logix-project-mcp](https://github.com/sergiogallegos/logix-project-mcp) locally to inspect an approved saved project with `get_inventory` and `list_tags`. A full L5X export works without Studio. Native ACD and L5K access requires the separate licensed Windows SDK setup documented upstream. Keep project data private. Verify External Access against the approved export whenever the inventory lacks that field. Saved tags cannot confirm live controller state. [Run the offline comparison](logix-inventory.md) to review tags and prepare a CSV from an approved source. Native ACD testing is pending.

Match by meaning, type, units and polarity. A site tag named `ConveyorRunFeedback` can replace `Running` if it is the approved BOOL actual. Set `addresses.running` to `ConveyorRunFeedback`. Do not map a request coil, invert a jam bit implicitly, interpret 0–1 as percent or assign a DINT result code to a STRING field.

An agent should normalize the approved Studio 5000 export into a private CSV with the following exact header and one row per controller-scoped tag. This excerpt shows two rows. The full inventory must cover all 18. Extra unrelated rows are allowed if each name is unique. Reject ambiguous scopes and preserve the actual External Access setting.

```csv
address,type,external_access
ConveyorRunFeedback,BOOL,Read Only
ShiftPartCount,DINT,Read Only
```

The checker accepts simple names starting with a letter, up to 40 characters, with letters, digits and single internal underscores. Cases are compared without regard to capitalization. For program tags, arrays, UDT members, different types, opposite polarity or incompatible access, request a reviewed controller interface instead of blindly changing existing tags. The generated review sheet is desired state. It cannot serve as evidence of the current controller configuration.

## Agent execution sequence

Run from the repository root with Python 3.11+, Node 24+ and the pinned Rust toolchain. On Windows use the available Python launcher and set `OPENWEBHMI_PYTHON` to the Python executable for the Node verifier if `python3` is absent. Store real profiles and inventory outside the source tree.

### 1. Create a clean baseline

```sh
python3 scripts/rockwell_cell.py init ac1.json
python3 scripts/rockwell_cell.py check ac1.json
python3 scripts/rockwell_cell.py stage ac1.json --out ac1-r1
python3 scripts/test_rockwell_cell.py
cargo build --locked -p sim-rockwell -p openwebhmi-gateway
node scripts/verify_rockwell_cell.ts ac1.json
```

The last command starts temporary simulator and gateway processes on ephemeral loopback ports. It forces a local target in its temporary copy, signs in with a disposable account, opens the machine view and checks all 18 good values and wire types without sending a write. It does not validate the physical route or data source. Passing a private mapping tests its tag names locally. Running without an argument uses the default contract.

The generated `ac1-r1/tag-review.csv` gives the human reviewer the desired names, types, access, paths and meanings. The project folder contains only project TOML and view JSON. A loopback stage also produces `Sim.toml`. Both init and stage refuse to overwrite existing output.

### 2. Inspect the loopback gateway in a browser

Use three terminals after installing workspace dependencies with `pnpm install --frozen-lockfile`. In the gateway terminal, provision a persistent [audit key](deployment/gateway-data.md#audit-key-and-session-secret) in `OPENWEBHMI_AUDIT_HMAC_KEY` before launch.

```sh
cargo run --locked -p sim-rockwell -- --bind 127.0.0.1 --port 44818 --config ac1-r1/Sim.toml
cargo run --locked -p openwebhmi-gateway -- --dev-insecure --project ac1-r1/projects/ac1/project.toml
pnpm --dir apps/runtime-web exec vite --host 127.0.0.1
```

Open the printed runtime origin with `/?project=ac1&view=machine` appended. A fresh local gateway logs the initial admin password once. Use an existing local account if already configured. Verify **Gateway connected**, 1284 inspected, 1260 accepted, 24 rejected, 98.1% displayed yield, AC-1284 and Pass. Check I/O for seven good Boolean readings. The fixture is static. A green gateway indicator alone does not confirm a fresh PLC connection.

![Seven signals observed through the simulator](../apps/website/public/screenshots/automated-cell-1-signals.png)

### 3. Map, validate and stage a private revision

Copy the baseline JSON outside the repository. Preserve `schema: 1`. Set `id` to a unique lowercase machine slug, update `title`, and use the approved IPv4 address and slot. Edit only the values of `addresses`. Obtain the actual route from the site owner. The generated project uses 500 ms polling and the driver's default EtherNet/IP port 44818. Slot zero omits an explicit route. See [route and deployment constraints](machine-profiles.md#physical-logix-monitoring) before staging a chassis requiring explicit slot zero or a routed connection.

```sh
python3 scripts/rockwell_cell.py check ../private/line1.json --inventory ../private/controller.csv
node scripts/verify_rockwell_cell.ts ../private/line1.json
python3 scripts/rockwell_cell.py stage ../private/line1.json --inventory ../private/controller.csv --out ../private/line1-r2
```

The checks reject duplicate names, missing signals, invalid endpoints and inventory mismatches. A non-loopback stage requires an inventory. Review the new `tag-review.csv`, `project.toml` and `views/machine.json` against the last approved revision. Treat the inventory as a point-in-time assertion. The program cannot prove the export is current or determine physical signal meaning. Stop on discrepancies and report the offending rows.

### 4. Deploy and roll back under site control

An agent with explicit authorization for a specific target and release can install the staged project using that site's deployment procedure. Preserve the previous immutable release and its service configuration. Keep secrets, audit data and the authentication database outside the revision. Keep the gateway on loopback for a local browser. Use site-managed credentials, a Viewer account and a protected gateway connection. Do not use `--dev-insecure` on a physical system.

For a reviewed test host with the current directory set to the release root, existing auth provisioning in a [dedicated data directory](deployment/gateway-data.md) and distinct `OPENWEBHMI_JWT_SECRET` and `OPENWEBHMI_AUDIT_HMAC_KEY` values supplied by the site, use this gateway command for a profile named `line1`.

```sh
openwebhmi-gateway --bind 127.0.0.1:8080 --data-dir /var/lib/openwebhmi/line1 --project projects/line1/project.toml
```

The installed binary must be on PATH. Use the approved runtime origin with `/?project=line1&view=machine`. Stop the simulator first. Compare all 18 readings and quality with an independent engineering display. Record the release, endpoint, unit, signal source, observed value and timestamp. If any check fails, stop the new gateway, restore the previous approved release and service settings, and recheck. Never substitute simulated values. Report staged, deployed and verified states separately.

## Bench evidence

On 2026-12-21 a physical 5069-L330ERM/A running 37.11 executed simulated cell logic without field I/O. The authenticated gateway monitor received all 18 signals with good quality through Running → Faulted → Stopped → Running, including Pass and Reject. The demo clock measured elapsed time. Values arrive separately, so counts may briefly disagree during a refresh.

The original mixed read returned CIP status `0x1E` for the group. The generated profile now sets `max_operations_per_packet = 4` under `[drivers.config]` to limit response size with six standard STRING tags. Regenerate older profiles or add that setting and restart the gateway. Other projects retain the upstream default. The library also logged a routed-send retry using direct CIP on this bench.

For an authorized isolated bench with the exact contract, set `OPENWEBHMI_CELL_BENCH_HOST` to the controller address and run the read-only regression separately.

```sh
cargo test --locked -p openwebhmi-driver-rockwell --all-features --test integration automated_cell_mixed_reads -- --ignored
```

This check covers initial subscription quality. The separate assembly bench exercised commands and cable removal. Controller restart and endurance remain unverified.

## Boundaries

Monitoring never requires a new command tag. The project contains no command policy, write controls, simulated history or camera transport. Overview shows four shift metrics, three equipment states and the last inspection. The PLC contract has no inspection history, so the rolling quality panel is specific to simulation. If the job includes motion requests, use a separate reviewed [named command design](machine-commands.md) with dedicated request bits, controller-owned permissives and independent feedback. The local command example uses `startRequest`, `startAllowed`, `running` and `stopRequest`, `stopAllowed`, `stopped`. That fixture is for testing. No PLC code, machine sequencing, physical connection or deployment is performed by the mapping tool.
