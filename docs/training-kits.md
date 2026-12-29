# Local deployment kits · 29 December 2026

These exercises use fictional training data. The initial Windows build and simulator acceptance runs were offline or loopback only. A separate read-only hardware check is recorded below.

| Kit and editable source | Browser points | Read-only loopback | First observation |
| --- | ---: | --- | --- |
| [05 Mesa Compute](../examples/projects/mesa-compute/README.md) | 353 | 353 EtherNet/IP symbols | S01 recovers flow by 25 s with zero spare until 45 s |
| [06 Arroyo Link](../examples/projects/arroyo-link/README.md) | 182 | 153 EtherNet/IP symbols | S01 holds the receiving sequence at 19 while upstream advances |
| [07 Rio Claro](../examples/projects/rio-claro/README.md) | 162 | 139 Modbus TCP holding registers | W11 compares stale 45 L/s to current 77 L/s |
| [08 Luma Batch](../examples/projects/luma-batch/README.md) | 64 | 64 OPC UA nodes and a separate MES REST adapter | B11 completes with 94 acknowledgments pending. Review remains open after the queue drains |

The browser includes 29 additional calculated points for Arroyo and 23 for Rio. The connected Runtime computes supported values from monitored samples and leaves unavailable calculations blank. The separate REST receipt ledger owns Luma serials, lots and reports. Luma uses empty cartons and virtual credits only. **TRAINING • SYNTHETIC RECORD • NO PRODUCT RELEASE**.

## CompactLogix bench results

The isolated 5069-L330ERM/A reported revision 37.11 and REMOTE PROG. The loaded program was a different project. Its controller-scope declarations matched zero of 353 Mesa symbols and zero of 153 Arroyo symbols. Three targeted Rust reads per kit returned CIP errors. The same six typed reads passed against the respective loopback fixtures. This first preflight involved only reads.

After authorization, a fresh upload of the original program was backed up, reopened and built. The two training L5X projects imported without warnings or errors. Each compiled project was exported and compared against its replay logic and tag types before download. Only the local CPU was configured. Each replay ran on the same isolated CompactLogix, one at a time. Monitoring used the existing Rust driver and a gateway Viewer. The shipped browser and loopback launchers remain isolated from hardware.

| Controller replay | Direct typed reads | Gateway evidence |
| --- | --- | --- |
| [Mesa S01](../examples/projects/mesa-compute/bench-s01.json) | REAL and two BOOLs | 353 Good paths. Trip, request, proof, full flow without reserve, alarm return and reserve recovery |
| [Arroyo S01](../examples/projects/arroyo-link/bench-s01.json) | Three DINTs | 153 Good paths. RCV held at 19 while ORG and BST reached 29, then all three reached 40 |

Neither Viewer recorded a non-Good update during the sampled window. The timestamps are relative client observations. There was no physical process or field I/O. The tests did not verify every sample, hardware disconnect recovery, all browser scenarios on the controller or endurance. The original backup was downloaded again, confirmed online in Studio 5000 and independently identified in its initial Remote Program mode. The private backup, routes and Studio logs are excluded from downloads.

For a separately verified isolated training controller with the selected project already loaded, set OPENWEBHMI_KIT_BENCH_HOST to the approved bench host and OPENWEBHMI_KIT_BENCH_PROJECT to mesa-compute or arroyo-link. Run the sample from the repository root.

    cargo test --locked -p openwebhmi-driver-rockwell --features sim-tests --test integration training_kit_read_only_sample -- --ignored --exact --nocapture

This command checks three addresses and their types per project. The full gateway observations above were separate from this sample.

## Preview and source

Build with the pinned Node, pnpm and Rust versions. The website build needs Python 3 available as python3. Use the Python environment described in the [Luma guide](../examples/projects/luma-batch/README.md) for the optional OPC UA test.

    pnpm -r build
    pnpm --dir apps/website preview

The catalog is at /demo/ on the printed local URL. The downloadable files are under apps/website/public/downloads. Cell 1 is at apps/website/public/OpenWebHMI-demo.zip. Extract an entire archive, read DEPLOY.md and open index.html. The last three kits support an initial paused incident by appending #investigate to the URL. In Mesa choose Pump failover. The silver [Orbit 03 console](../examples/projects/cnc-opcua/README.md) retains the original motion model. Its earlier CODESYS bench photo documents the previous theme.

Each new project has project.toml, views/overview.json, alarms/alarms.json, points.csv, bindings.json, generator, simulator sources and STATUS.md. Preserve tab IDs when editing. The Designer PropertyPanel suite verified a label edit and round trip, binding coverage, missing mapping warnings and widget transfer across 45 native tabs and 709 tag paths. Importing a widget assigns fresh IDs. Keep the original view for full navigation. No live Designer save was tested.

Native views and the extended station are different editing surfaces. Designer edits the schema-1 components. Edit special schematics, training controls, record tools and simulation behavior in apps/runtime-web/src/{mesa,arroyo,rio,luma,kits}. Mesa's connected monitor is a separate instrument and gateway history view. Its offline detail panels reuse native project instruments. Browser training history is local and resets on reload. The loopback launcher creates a temporary Viewer, gateway project and storage. Connected data is never supplemented by the browser replay.

The shared launcher is scripts/kit_gateway.ts. The existing Rust Rockwell simulator accepts typed correlated traces in examples/sim-rockwell/src/tag_config.rs. The ZIP builder is scripts/package_cell.py. The catalog uses apps/website/src/training.ts. No new industrial driver or MES dependency was added to the core.

## Verification

From the checkout root with a compatible Python interpreter selected, these checks cover the code and simulator fixtures.

    cargo fmt --check
    cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
    cargo build --workspace --all-features --locked
    cargo test --workspace --all-features --locked --quiet
    cargo doc --workspace --locked --no-deps --quiet
    pnpm -r typecheck
    pnpm -r test
    python scripts/test_mesa.py
    python scripts/test_rio.py
    node scripts/check_arroyo.ts
    python examples/projects/rio-claro/rio_claro_sim.py --check
    python examples/projects/luma-batch/luma_sim.py --check
    target/luma-env/Scripts/python.exe examples/projects/luma-batch/luma_sim.py --check-opc
    node --test examples/projects/luma-batch/test_bridge.ts
    node scripts/check_kit_catalog.ts

The Rust run reported 439 passing and three ignored. The final TypeScript run reported 467 passing. The local site built 16 pages. Chrome 159 opened eight catalog demos, checked download and guide targets and tested six website pages at two widths. All eight archives passed CRC, duplicate-path and SHA256SUMS checks. The new offline kits ran at 1920×1080, 1366×768, 768×1024 and 390×844 with network requests blocked. Orbit passed six widths. The packaged Mesa incident preserved 11 events and averaged 32.4 ms across two steps including two animation frames per step. Its sampled JS heap was 3,493,108 bytes. This small sample cannot predict long-run latency or memory use.

Run the following PowerShell commands with the matching checkout, local debug binaries and Chrome. Use a new extraction directory for a repeat run.

    $env:OPENWEBHMI_PYTHON = (Resolve-Path target/luma-env/Scripts/python.exe).Path
    $kits = 'target/kits-final'
    foreach ($id in 'mesa-compute','arroyo-link','rio-claro','luma-batch','cnc-opcua') {
      python -m zipfile -e "apps/website/public/downloads/$id.zip" "$kits/$id"
      if ($id -ne 'cnc-opcua') { node "$kits/$id/gateway.ts" --check }
    }
    node scripts/check_mesa.ts "$kits/mesa-compute/index.html"
    node scripts/check_station_preview.ts arroyo "$kits/arroyo-link/index.html"
    node scripts/check_station_preview.ts rio "$kits/rio-claro/index.html"
    node scripts/check_station_preview.ts luma "$kits/luma-batch/index.html"
    node scripts/check_orbit_light.ts "$kits/cnc-opcua/index.html"
    node scripts/check_kit_viewer.ts "$kits/mesa-compute" MC01
    node scripts/check_kit_viewer.ts "$kits/arroyo-link" "Arroyo Link"
    node scripts/check_kit_viewer.ts "$kits/rio-claro" "Rio Claro"
    node scripts/check_kit_viewer.ts "$kits/luma-batch" "Luma Batch"

Gateway checks used the real Rust drivers with loopback simulators. Arroyo and Rio each recovered after source interruption on two clients. Luma tested an interrupted REST read while OPC UA stayed current, and dropped browser equipment updates with REST intact. Both Viewers recovered and observed the completed batch with 118 received, zero pending and review outstanding. The exported example matched 100 distinct serials, 96 accepted and four rejected. The Python fixture separately tested SQLite restarts and a refused OPC UA write.

Broader hardware acceptance, atomic cross-node snapshots, production authorization, an actual Luma OPC UA transport restart, extended performance and operator studies remain open. The M580 and S7-1500 mappings are proposals. BACnet/IP is unavailable. No standards compliance, release authority or site operating procedure is implied.
