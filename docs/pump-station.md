# Generate and verify a transfer station

[Clearwater](../examples/authoring/pump.json) is a simulation of three pumps transferring water between two tanks. The project CLI, browser, Python report and local package checks run on Linux without Designer, a gateway, a PLC or an AI account. This example uses a fixed process template. It cannot control machinery.

## Build a candidate

Run from the repository root with the pinned Rust and Node toolchains, pnpm, Python 3.11+ and Chrome or Chromium. Install dependencies once with `pnpm install --frozen-lockfile`. Building may fetch dependencies. Set `STATION_CHROME` to the browser executable if it is outside PATH.

```sh
cargo build --locked -p openwebhmi-cli
pnpm --dir apps/runtime-web build:pump
work=$(mktemp -d)
echo "$work"
python3 scripts/pump_station.py examples/authoring/pump.json "$work/base"
```

Use a new destination for each run. Open `base/index.html` locally. Keep the adjacent legal notices with the file. The page contains the validated snapshot, renderer and styles. Its content security policy disables network connections. Advance the clock with **+1 min**, **+15 min** or **+60 min**. Resetting the simulation clears its in-memory history.

| File in the output | Purpose |
|---|---|
| `project/pump.spec.json` | Editable inputs. Regenerate from a copy for the next revision. |
| `project/mapping.json`, `project/views/diagnostics.json` | Ten simulation signals and a generated I/O monitor using the shared runtime renderer. |
| `preview.json`, `index.html` | Source revision and self-contained application. |
| `overview.png`, `alarm.png`, `stale.png` | Chromium captures at desktop, phone and tablet widths. Inspect these for readability. |
| `day.json`, `daily.csv` | A separate automatic run with 1,440 one-minute intervals and its Python summary. |
| `candidate.owhmi` | Reproducible simulation source package. The matching runtime build supplies the template. |
| `evidence.json`, `SHA256SUMS` | Completed observations and checksums of the top-level artifacts. |

Stop on a nonzero exit. Partial files can remain after a failure. Review the revision, measurements and images before accepting a candidate. Checksums detect file changes but do not grant deployment privileges.

## Edit by hand or with an agent

> Use docs/pump-station.md. Copy examples/authoring/pump.json and change speed_pct from 80 to 90. Preserve names and bindings. Run the baseline and revised simulation, compare the CLI diff, screenshots and daily reports, and list any failed or unperformed checks. Keep this exercise local and stop before installation.

The Rust CLI can operate separately from Node, Python and Chromium. Use the `pump_schema` entry in `project catalog`. The order of tanks and pumps defines signal IDs. Use distinct trimmed names of up to 32 characters within each list. Set speed from 40 to 100% and the high-pressure limit from 350 to 500 kPa, both in whole units. The only supported pressure binding is `header/pressure`. Try `tank/level` in a scratch copy to see the binding diagnostic and exit code 2. Correct the input before generation.

```sh
cli=target/debug/owhmi
"$cli" project catalog > "$work/catalog.json"
cp examples/authoring/pump.json "$work/revised.json"
# Edit the copy before proceeding.
"$cli" project plan --pump "$work/revised.json"
"$cli" project init "$work/draft" --pump "$work/revised.json"
"$cli" project validate "$work/draft"
"$cli" project diff "$work/base/project" "$work/draft"
python3 scripts/pump_station.py "$work/revised.json" "$work/revised"
```

Keep this template separate from assembly projects. The assembly patch format, requirements review and Designer snapshot importer are specific to the assembly workflow. Use the pump runner for rendered verification.

## Check behavior and assumptions

- Two 1,000 L vessels share 1,000 L, initially split 70/30. Demand returns up to 15 L/min to the intake. One running pump transfers speed percentage divided by four in L/min. Below 60% the model cannot sustain demand. Examine alarm minutes even when the browser checks pass.
- Automatic filling starts at or below 35% and stops at 75%. The available pump with the least run time takes duty. Trip that pump to verify failover. Manual mode starts stopped, permits a single available pump and cuts off transfer at 90% or higher.
- Pressure is synthetic. The normal running value is 100 plus twice the speed percentage in kPa. **High pressure** injects a reading 40 kPa above the configured threshold. The chart keeps the last hour. The journal retains 40 transitions.
- **Lose signal** makes readings unavailable, suspends transfer and demand, and marks all ten diagnostics stale. Restore the signal to resume automatic demand. These rules exercise display behavior only.
- The browser check deliberately clips a heading, detects the defect and removes it before capturing evidence. It exercises failover, manual controls, pressure alarm and recovery, then checks stale and restored bindings. After reset it compares the rendered duty and total volume with the same model running in Node at every simulated hour. This checks agreement, without independently validating hydraulics.
- Python checks complete ordered intervals for the same revision before writing CSV. For the default case expect 21,780 L transferred, 260 kPa peak and zero alarm minutes. The separate [typed pressure handler](../crates/scripting/examples/pressure.py) exercises a CPython worker using the [scripting test](../crates/scripting/README.md#typed-handlers). The browser never executes project scripts. Scheduled gateway reporting remains planned.

## Rehearse installation and rollback

Create a fresh local simulation target. Inspect the plan and supply its exact review ID only after verifying the target, generation and revision. The following commands use the same shell variables as above.

```sh
"$cli" target init "$work/bench" --name "Transfer rehearsal" --capacity-bytes 4000000
"$cli" target preflight "$work/bench" "$work/base/candidate.owhmi"
"$cli" target install "$work/bench" "$work/base/candidate.owhmi" --reviewed BASE_REVIEW_ID
python3 scripts/pump_station.py --target "$work/bench" "$work/installed"
"$cli" target preflight "$work/bench" "$work/revised/candidate.owhmi"
"$cli" target install "$work/bench" "$work/revised/candidate.owhmi" --reviewed NEXT_REVIEW_ID
python3 scripts/pump_station.py --target "$work/bench" "$work/updated"
"$cli" target preflight "$work/bench" --rollback
"$cli" target rollback "$work/bench" --reviewed ROLLBACK_REVIEW_ID
python3 scripts/pump_station.py --target "$work/bench" "$work/restored"
```

Compare the restored revision with the original and check the generation increased to 3. The target runner reads the selected package and verifies identity, generation and revision after the checks. Selection changes only a local directory. Publishing a full project to a running gateway, field commissioning and physical endurance remain separate work.

## Verify a selection on a local gateway

Run this Linux check after each reviewed install or rollback above. Use the revision from the candidate you reviewed. For rollback, use the original revision. The check reads the target without changing it. It starts a new gateway and simulator on loopback, builds the standard web Runtime and signs a Viewer into Chromium. No existing gateway address, PLC, Windows host or external account is required.

```sh
cargo build --locked -p openwebhmi-cli -p openwebhmi-gateway -p sim-modbus
# Choose base for the original or restored package, revised for the edit.
candidate="$work/base"
revision=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["revision"])' "$candidate/preview.json")
STATION_CHROME=chromium node scripts/pump_gateway.ts "$work/bench" --revision "$revision"
```

The [runner](../scripts/pump_gateway.ts) maps the generated diagnostics to a temporary, read-only Modbus TCP project. Unit 1 exposes four big-endian floats in input registers 0–7 for intake level, service level, pressure and flow. Discrete inputs 0–5 carry running and fault pairs in pump order. The simulator receives snapshots from the same model as the offline station. Each step waits for matching gateway values and rendered rows. The simulated first pump trips and the second takes over. A pressure excursion must activate and clear the alarm and appear in raw gateway history.

| Selected package | Flow (L/min) | Recorded pressure (kPa) |
|---|---:|---|
| Original at 80% | 20 | 260 → 460 → 260 |
| Edit at 90% | 22.5 | 280 → 460 → 280 |
| Restored at 80% | 20 | 260 → 460 → 260 |

The runner also stages a diagnostics title change. It checks that a Viewer and an administrator with stale counters cannot publish. The administrator then publishes the reviewed title and rolls it back. Both changes must appear in the open browser and in the reloaded project. These [screen revisions](screen-revisions.md) belong to the temporary gateway. Each run starts fresh, so screen versions 1 and 2 are independent of target generations 1, 2 and 3.

The [application deployment CLI](application-deployment.md) then uses the same running gateway. The test rejects a holding-register address during preflight, a wrong review ID, a reused plan and an unauthorized publish. It stages a title change, flow recording and a 310 kPa alarm limit. The [read-only Modbus monitor](application-deployment.md#deploy-read-only-modbus-mappings) also exchanges the two synthetic tank addresses and changes the configured polling interval from 100 to 200 ms. Chromium must show 70/30 before activation, 30/70 after publication and 70/30 after rollback with all ten inputs good. This deliberate reversal tests the simulator only. Rollback restores 100 ms. The test reads the configured interval without measuring polling cadence. Version 3 must display the new title, record flow and trigger and clear the alarm at a test peak of 340 kPa. Version 4 must restore the original application and title. The runner checks the restored configuration, without replaying the pressure excursion after rollback.

Require exit code zero, `ok: true`, the expected target identity, generation and revision, ten good tags and the expected readings. The runner verifies the selection again before reporting. Save stdout for evidence. The temporary store and credentials are disposable. The simulation package stays offline. Full project deployment to an existing gateway and hardware qualification remain open.
