# Luma Batch • Cell 08

**TRAINING • SYNTHETIC RECORD • NO PRODUCT RELEASE**

Open `index.html` from the extracted ZIP to run the offline preview. No server or software installation is needed. Append `#investigate` to the file URL to pause B11 at tick 165.

The example tracks virtual credits and empty training cartons only. There are no physical process operations, signatures or product releases. No regulatory qualification or conformity is implied.

![B11 desk](screenshots/luma-overview.png)

## One-minute investigation

1. Choose **Investigate B11** as Training operator. The batch has finished at tick 165. The MES inbox holds 24 events and 94 acknowledgments remain outstanding. Review is pending. The **Record** contains only the received prefix.
2. Open **MES**. Step to 180 with **+1 s**. The receiver commits event 25 while the sender still sees 24 acknowledged. At 181 a retry is counted once. Click **Drain to 188 s**. The outbox is empty and all 118 events have arrived. Review remains pending.
3. In **Genealogy**, filter the four rejected empty cartons. Search by serial, case or virtual lot. Compare the 96 accepted and four rejected cartons to the totals under **Balance**. Export the received EBR under **Record**. This is synthetic evidence, including when incomplete.
4. **Diagnostics** selects B00–B11 and playback speed. Time is batch-relative. Logical procedure time stops through a hold. Tick 210 is the end of the replay. Reload starts a fresh offline preview. Observer, Training operator and Reviewer are local preview roles only. Marking evidence seen changes no state in the fixture.

## Optional loopback Runtime

Use a trusted, extracted ZIP with the matching local OpenWebHMI checkout. Follow SOURCE.md for source layout. Use the pinned Rust toolchain, Node 24.22.1 and a separate Python 3.12 virtual environment. In PowerShell from the checkout root, set KIT to the extracted directory and run

    $kit = (Resolve-Path 'KIT').Path
    python -m venv target/luma-env
    $env:OPENWEBHMI_PYTHON = (Resolve-Path target/luma-env/Scripts/python.exe).Path
    & $env:OPENWEBHMI_PYTHON -m pip install -r "$kit/requirements.txt"
    & $env:OPENWEBHMI_PYTHON "$kit/luma_sim.py" --check
    & $env:OPENWEBHMI_PYTHON "$kit/luma_sim.py" --check-opc
    cargo build --locked -p openwebhmi-gateway
    node "$kit/gateway.ts" --check
    node "$kit/gateway.ts"

On Linux or macOS use the absolute path of the virtual environment's bin/python for OPENWEBHMI_PYTHON. The optional Python dependency belongs to the simulator. The offline page runs without it.

Use the printed http loopback URL and temporary **viewer** password. The launcher starts B11 at 1×. Clients join the same run. The accelerated check exits automatically. Ctrl+C ends the interactive run and removes its temporary SQLite, project and gateway data. Save evidence first. The launcher needs the ZIP's runtime/ for interactive use. Never expose the anonymous NoSecurity training service outside loopback.

The project uses schema 1. The launcher stages project.toml, views/overview.json and alarms/alarms.json in a fresh directory. The endpoint port and namespace zero in project.toml are placeholders. At startup the fixture registers urn:openwebhmi:training:luma:8. The launcher uses the resulting namespace index and actual loopback port for numeric nodes 8001–8064. Do not use this template for hardware. The native tabs and bindings are editable in Designer with a separately authorized project session. The temporary Viewer cannot edit them. The extra investigation, replay and record panels live in Runtime source under apps/runtime-web/src/luma.

## Data ownership and recovery

| Boundary | Training behavior |
| --- | --- |
| OPC UA | The Rust driver subscribes to 64 read-only equipment and mirror nodes. The alarm table watches Batch.Held and native history covers the gateway session. Individual notifications can arrive separately. An even matching sequence and tick guard the overview, without providing an atomic cross-node snapshot. |
| MES | The supplied Python service owns the order, outbox, inbox, genealogy and EBR. One local process owns both SQLite sides. B11 interrupts simulated event delivery only. OPC UA and REST can remain available throughout. |
| Viewer | The local host exposes only GET /mes/record for same-origin record reads. It fetches a bounded training response from the fixed loopback /v1/ebr route. Failed reads remove the current record. A conflicting sequence or duplicate serial invalidates evidence. The fixture's REST service itself is unauthenticated. Use a trusted local machine. |
| Offline | The generator records 211 frames per scenario and one event array. Each visible frame exposes only its received prefix. Preview history and reviewer marks are local and ephemeral. |

For a separate restart exercise, run the supplied REST fixture from the extracted directory with a fresh database path. In another terminal run the second command. Stop the fixture during the backlog and restart it with the same path. The file retains the selected order and outstanding events. Rerun the client with an unused output name if necessary. The client accepts only the built-in loopback endpoint. Stop these separate processes before other default-port fixture checks.

    python luma_sim.py --rest --manual --speed 2 --db training_B11.sqlite
    python mes_client.py B11 --out review_B11.json

The reference machine is a **proposed, isolated Siemens SIMATIC S7-1500 training bench**. points.csv provides candidate symbols and fixture types. Sim, Order and MES fields have no proposed PLC binding. Keep review and disposition under MES ownership. Engineering review must verify the CPU, firmware, TIA Portal version, licensing, access, exported data types, security and the bench's own namespace and identifiers. No bench configuration, PLC programming or hardware test is included.

## Reproduction

Run from the matching checkout root. Regeneration replaces generated project files. Preserve manual edits separately.

    python examples/projects/luma-batch/generate.py
    node --test examples/projects/luma-batch/test_bridge.ts
    pnpm --dir apps/runtime-web exec vitest run src/luma
    pnpm --dir apps/website run demo
    node scripts/check_station_preview.ts luma KIT/index.html
    node scripts/check_kit_viewer.ts KIT "Luma Batch"

Check STATUS.md for scope, SHA256SUMS for the packaged files, and legal/ for the license and notices.

Diagnostics compares the selected replay to normal B00 at the same elapsed second. Order includes a local demonstration of repeat and conflicting requests. Quality keeps training acknowledgments separate from receipt records and review. Acknowledgments are in memory and reset when a new run starts.
