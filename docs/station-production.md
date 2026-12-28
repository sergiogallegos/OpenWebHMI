# Cell 1 Station production records

Use the 67-tag EtherNet/IP sample to collect completed parts in SQLite. The offline browser demo runs independently. The recorder reads a local authenticated gateway. It sends no tag writes or machine commands.

## Open the Production screen

After installing the prerequisites below, run `node examples/projects/cell1/start.ts --station --check` from the matching checkout. It validates all 67 signals, saves part AC-000010 and requests CSV and PDF with a Viewer session in a temporary workspace. Run without `--check` to keep the local HMI open. Sign in using the private file shown by the launcher. In **Production**, compare PLC assembled with Saved parts. The static fixture stays on one part.

The Station 01 launcher starts a Viewer recorder on the same gateway and prints its SQLite path under `~/.openwebhmi/production`. Each launch creates a separate database. Closing the browser leaves the recorder running. Ctrl+C ends the launcher and keeps the database. Select **Refresh** to reread the archive, **Download CSV** for the full recording, or **Download PDF** for the summary and latest 12 parts. The table displays the newest 100. For an earlier file use the report command below with `--run station-01` and its printed path.

In **Alarms**, check the live latch before consulting **Alarm history**. The table reads the newest 100 jam (101) and low-air (202) transitions from the gateway journal. It shows local time, the event, user and note where recorded. It refreshes on entry, on fault code changes, every ten seconds while open and on **Refresh history**. Acknowledgment records who saw an alarm. The PLC latch can still require reset. Reading history never acknowledges or resets anything.

If a good reading has already returned to normal, acknowledging a latched alarm immediately clears it. Look for your name and note on the clear entry. If the fault is still present or the signal is stale, the alarm stays acknowledged until a good normal reading arrives. Repeating an acknowledgment on the same acknowledged alarm adds no entry. If the same fault trips again, select the intended **Trip** in the live table. **Normal · needs ack** identifies the earlier occurrence. Its acknowledgment leaves the new fault active. A second operator attempting to acknowledge the same trip receives a stale request error. If the gateway reports a journal error, verify the trip and retry after storage recovers.

Sign in as Operator, Designer or Administrator to acknowledge. Viewer sessions are read-only. Update both gateway and Runtime for [occurrence IDs and journal migration](architecture.md#alarm-journal-migration-and-recovery). A legacy event without a trip ID cannot be acknowledged from the updated table.

The static launcher starts with an empty journal and deletes its temporary gateway workspace on shutdown. An unavailable journal shows an error. The recorder database survives separately. Reports contain observed PLC results and can include gaps. Do not interpret earlier aggregate PLC counts as a complete serial history.

## Serve a built Station 01 runtime locally

Use a trusted, dedicated loopback gateway serving only the Station 01 demo. Use a private, persistent [gateway data directory](deployment/gateway-data.md) such as `--data-dir /private/gateway` to retain alarm history between sessions. If using `--alarm-db`, pass that path to the recorder as `--journal`. Identify its actual WebSocket port, its `openwebhmi-alarms.sqlite` file and the separate recorder database. Start the recorder as described under **Collect from an existing gateway**. The reporting service reads existing files and never starts a recorder or a gateway.

With the checkout dependencies installed and Node from `.node-version`, run these commands from the checkout root in PowerShell. Replace `PORT` and the two file paths. The run name must match the recorder. In a POSIX shell use `export VITE_GATEWAY_URL="ws://127.0.0.1:PORT"` for the first line.

```powershell
$env:VITE_GATEWAY_URL="ws://127.0.0.1:PORT"
pnpm --filter @openwebhmi/runtime-web build
node apps/runtime-web/serveStation.ts --db "/private/station.sqlite" --run shift-a --journal "/private/gateway/openwebhmi-alarms.sqlite"
```

Open the printed URL and sign in. Stop the service with Ctrl+C. The server binds an available loopback port. It serves the built files and uses the same gateway session and Station 01 view permission checks as the development launcher. A Viewer with view access can read both reports and alarm notes. The alarm journal spans all recordings in that gateway workspace. Only part records are filtered by run.

Rebuild if the gateway address changes. Keep the generated `dist/station-gateway.txt` with its matching JavaScript bundle. To run without the Vite development server or installed packages, retain `apps/runtime-web/{dist,serveStation.ts,stationReports.ts}`, `scripts/station_production.py` in the same relative layout, Node and Python. Keep databases and credentials outside `dist`. Use trusted local files only. This demo uses plain loopback HTTP and WebSocket. Do not expose it through port forwarding or a network proxy.

## Run a complete example

Use Python 3.11 or newer with the optional [websocket-client](https://pypi.org/project/websocket-client/1.8.0/) package. Build the two debug binaries in an OpenWebHMI source checkout. From the checkout root run

```sh
python -m pip install websocket-client==1.8.0
cargo build --locked -p openwebhmi-gateway -p sim-rockwell
python scripts/station_production.py demo --out station-example
```

In an extracted ZIP, open the `cell1-station` folder. Supply the path to the same locally built binaries.

```sh
python station_production.py demo --bin-dir "/path/to/OpenWebHMI/target/debug" --out station-example
```

Choose a fresh output folder. The script stages three static snapshots using temporary loopback ports, a real simulator, an authenticated gateway and a temporary Viewer account. It reconnects at part 10 to check duplicate handling. Each snapshot uses an isolated temporary project and credentials. This exercises the data path without executing the ACD or contacting a controller.

Open `station-example/production.pdf`. Expect three observations, two passes, one reject, 66.7% observed yield and zero missing between observations. The last PLC count is 11. Parts 1 through 8 predate the sample. Compare `cycles.csv` with the `cycles` table in `station.sqlite`. The run ID is `demo`.

## Collect from an existing gateway

Use a trusted localhost gateway serving the supplied `cell1-station` project and `machine` view. Supply its actual plain WebSocket port and a Viewer username. For unattended use supply the password through `OPENWEBHMI_STATION_PASSWORD` in the process environment. Otherwise the script prompts privately. Keep the database and reports in a restricted folder.

```sh
python scripts/station_production.py collect --port PORT --user USER --db station.sqlite --run shift-a
python scripts/station_production.py report --db station.sqlite --run shift-a --out shift-a-report
```

Replace `PORT` and `USER`. Run the second command in another terminal or stop collection with Ctrl+C first. In the ZIP omit `scripts/`. Add `--once` to collect one stable snapshot and exit, even if already recorded. Continuous collection retries lost connections. Login errors stop collection. Reuse the same run ID on restart. Choose a fresh ID when the controller counters reset or the project changes. Use letters, digits, dots, underscores and hyphens, beginning with a letter or digit.

The report command uses Python's standard library and opens the database read-only. It replaces `cycles.csv` and `production.pdf` in the selected output folder. The CSV includes every observation for the selected run. The PDF lists the latest 12 and summarizes the full run.

## What each row means

- The key is `(run, cycle)`. The first stable completed part counts. Duplicate reconnect snapshots add no row. Observed UTC comes from the recorder clock.
- Two complete good-quality readings must agree on `cell/total`, `cell/passed`, `cell/failed`, `cell/part` and `cell/result`. Counters must balance, the part must match the six-digit Cell 1 serial and the result counter must have advanced. A detected counter decrease stops collection.
- Polling can miss parts during outages or rapid changes. The PDF flags gaps between recorded counter values. It cannot detect missing parts before the first or after the last observation. Yield is observed passes divided by observed parts. No missing records are reconstructed.
- The live torque and elapsed phase timer can already describe the next part. Capturing final torque and completed cycle duration reliably requires the controller to retain those values alongside the completed part. For lossless traceability use a durable controller event history with replay.

## Verification

From source, run `python scripts/test_station_production.py`. Set `OPENWEBHMI_TEST_STATION=1` to include the authenticated loopback test with the two debug binaries and WebSocket client installed.

For the alarm check, use Node 24 and the debug binaries from the repository root.

```sh
cargo build --locked --bin sim-rockwell --bin openwebhmi-gateway
node scripts/verify_station_alarms.ts
```

The test uses disposable loopback gateways and a simulated controller. It checks the injected fault code and the station's own reading separately. After restart, two operators race to acknowledge the earlier jam. Two observers must agree on the winning acknowledgment, the recurring jam and the independent low-air fault. The gateway rejects Viewer and legacy acknowledgment attempts.

The test restores a project backup into a separate temporary gateway and compares all eight transitions and three occurrence records, including timestamps, actors and notes. The standalone report check uses sample static content and a temporary production record. It rejects invalid tokens and cross-site report requests.

For a browser check, also build Runtime and run the same test with `--browser` on a machine with Chrome. Set `STATION_CHROME` to the browser executable if needed.

```sh
pnpm --filter @openwebhmi/runtime-web build
node scripts/verify_station_alarms.ts --browser
```

The temporary AlarmTable has room for one completed row. Both outstanding jams must still appear. Only the Operator can enter a note. Chrome freezes the Viewer page while two authenticated WebSocket clients race the acknowledgment. The live Operator must see only the recurrence before the Viewer resumes. Both screens must then agree through acknowledgment and clearing of the recurring jam and low-air fault.

In the **All** filter, the retention interval for a completed row starts when the browser receives the clear. Activity on another trip cannot extend it. Unpinning a completed row starts a new interval. The active filter hides completed trips immediately. Display retention does not delete journal history.
