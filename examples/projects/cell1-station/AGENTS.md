# OpenWebHMI demo deployment and acceptance

## One prompt

> Read cell1-station/AGENTS.md and README.md. Use a matching local OpenWebHMI source checkout. Verify files, build the loopback demo, test role restrictions and alarm history, then generate and reconcile SQLite, CSV and PDF results in a fresh folder. Launch the Viewer. Give me the local URL, path to the private sign-in file, report paths, observed counts, failures and shutdown steps. Stay on loopback. Never connect to a controller, deploy logic, publish data or submit issues.

## 1. Try the browser demo

Extract the full ZIP into a writable folder and open the top-level index.html in a modern browser. Keep legal/ beside it. This page needs no server or account. A source checkout can instead run `pnpm --dir apps/runtime-web demo:cell` after installing dependencies. Use the local URL it prints.

1. Allow one automatic part to complete. Note the inspected count and latest part ID. Select Stop, Manual, Manual tools. Move the robot, close the clamp, index the servo and trigger an inspection. Verify the readings and two-second vision result. Select Single cycle and check that both count and part ID advance once.
2. Open Performance. Confirm both automatic and manual rows. Download CSV and choose Print / Save PDF. Check that the newest part agrees with History. Session KPIs exclude seeded samples and manual cycles. Availability includes time stopped. Speed uses a four-second ideal cycle. Quality is accepted automatic parts divided by automatic parts. OEE multiplies all three.
3. Select Auto, Start and Simulate jam. Verify the fault icon and blocked Start. In Alarms select Acknowledge, Clear jam, then Reset. The history should retain activation, acknowledgment, cause clearing and reset with the part ID. Restart separately.
4. Select Log out and Sign in as Viewer. Verify that machine commands, device controls and alarm acknowledgment are blocked. Switch back to Operator. Browser roles demonstrate permissions without passwords. Browser data and up to 100 alarm events last until reload. The gateway checks below exercise real accounts.

## 2. Prepare a local engineering copy

Use a trusted source revision matching the ZIP, including the new station folder and test scripts. Open a terminal at its root. In a ZIP compare the station files against SHA256SUMS and a trusted copy before running scripts. A bundled checksum alone cannot establish authenticity. Keep passwords, database files and reports outside version control.

Install Git, Node 24.22.1, pnpm 12.14.0, Python 3.11+, Rust via rustup with the pinned toolchain, and your OS build tools. On Windows use a developer terminal with MSVC C++ build tools. The first build needs internet access. Use a Python virtual environment for the optional recorder dependency. Run each line separately and stop on failure.

```sh
pnpm install --frozen-lockfile
cargo build --locked -p openwebhmi-gateway -p sim-rockwell
python -m pip install websocket-client==1.8.0
pnpm --dir apps/runtime-web test
python scripts/test_rockwell_cell.py
node scripts/verify_rockwell_cell.ts --station
node scripts/verify_station_alarms.ts
python scripts/test_station_production.py
python scripts/station_production.py demo --out station-example
node examples/projects/cell1/start.ts --station --check
node examples/projects/cell1/start.ts --station
```

The first station check must observe all 67 signals go good, unavailable and good again. The alarm test injects only into a disposable simulator. Verify Viewer and Operator permissions and six SQLite journal entries for jam and low air. The report demo must record three parts, two passes and one reject, with no duplicate at reconnect. Open station-example/production.pdf and cycles.csv. In station.sqlite run `SELECT cycle, part, result FROM cycles WHERE run='demo' ORDER BY cycle;` and compare cycles 9, 10 and 11. See station-production.md in the ZIP or docs/station-production.md in source for continuous capture and its limits.

The last command stays running. Open the printed URL. Read sign-in.txt locally and use Viewer. Never paste credentials into chat. Check Overview, OEE, Alarms and I/O. Open Production and compare the latest saved serial with the PLC. Try both downloads. The station launcher keeps the SQLite database at the path printed in your terminal. Each new launch starts a fresh recording. The fixture holds step 04 in Auto. A static snapshot cannot execute commands or advance the PLC program. The live Station 01 view shows current faults. The gateway journal check reads SQLite directly. Historical browsing in the offline simulation is a separate feature.

Press Ctrl+C in the launcher terminal to stop the runtime, gateway and simulator. This deletes the temporary login file, user database and journal. The separate report output remains. To rerun choose a new output directory. To rebuild the offline archive from source run `pnpm --dir apps/runtime-web build:cell` then `python scripts/package_cell.py`. Find OpenWebHMI-demo.zip in apps/website/public.

## 3. Troubleshoot and hand off

- If a command is missing, check tool versions and the working directory. With Corepack available use `corepack pnpm` in place of `pnpm`. If Vite is missing, verify that installation completed with the frozen lockfile.
- If sign-in fails, use the URL and file from the same running launcher. Old passwords expire with the workspace. If a value is unavailable, check the project ID, simulator log, tag count and quality. Do not substitute a real IP address.
- If the PDF is empty, verify the selected run, completed part count and CSV. A lost connection can create gaps. Preserve the original database for diagnosis.
- A controller download is outside automated setup. See README.md for the isolated lab handoff. This pre-alpha package is for local evaluation. Keep all services off public networks.

## 4. Report a bug or propose an idea

Use **Give feedback** in the demo or the [public issue form](https://github.com/sergiogallegos/OpenWebHMI/issues/new?template=cell-feedback.yml). Check [existing reports](https://github.com/sergiogallegos/OpenWebHMI/issues) first. For bugs give the build or commit, demo path, browser, OS, display size, user role, exact steps, expected and actual results, and frequency. For an idea describe the operator task, current friction, proposed change and one acceptance check. Agents should draft a report for review and leave submission to the user.

Remove credentials, addresses, plant identifiers, proprietary tags and customer screenshots. Never attach a raw database or controller file. For security concerns use a private maintainer channel. Do not put vulnerability details in a public issue.
