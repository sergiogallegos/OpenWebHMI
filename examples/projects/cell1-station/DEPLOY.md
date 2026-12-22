# Run Cell 1 / Station 01 from the extracted kit

This walkthrough starts the 67-signal Station 01 example on one computer. A local EtherNet/IP simulator feeds the gateway. The included web server serves the built UI and authorized reports. A Python recorder saves observed parts to SQLite. The simulator holds step 04 in Auto. It cannot execute controller logic.

For a cycling browser simulation, open the archive's top-level `index.html`. It runs a separate inspection example. For the gateway station, use the URL printed by the launcher below.

## Prepare once

1. Extract the whole ZIP into a private folder. Verify the origin and supplied checksums against a trusted copy. Keep the original paths, including `rockwell/start.ts`, `cell1-station/`, `apps/runtime-web/` and `scripts/station_production.py`.
2. Use Node 24 and Python 3.11 or later. The launcher invokes `python` on Windows and `python3` on macOS or Linux. Install the recorder dependency in an activated virtual environment with `python -m pip install websocket-client==1.8.0`. Use `python3` if that is the interpreter available in the environment.
3. Locate the matching native `openwebhmi-gateway` and `sim-rockwell` executables, with `.exe` on Windows. Keep both in one folder. If you need to build them, run the following command from **a trusted matching source checkout** with its pinned Rust toolchain.

```sh
cargo build --locked -p openwebhmi-gateway -p sim-rockwell
```

The default binary folder is `target/debug` under that checkout. With these binaries and the bundled runtime, the extracted kit runs without Vite, pnpm or a frontend build.

## Optional real controller session

First complete the verification below. Only use an approved isolated controller with no field equipment. Downloading replaces its running program. Verify the model, firmware, route, authorization, backup and restore procedure with the responsible engineer. Use the Station 01 controller files under `cell1-station/` and review that folder's README. An engineer must verify the offline project and confirm the intended Station 01 project in Run before launching the HMI. The launcher does not download logic.

To observe a bench already running Cell1_Station.ACD, replace both placeholders and run this from the extracted folder.

```sh
node rockwell/start.ts --station --standalone --bin-dir "/path/to/target/debug" --controller BENCH_IP --isolated
```

Sign in as Viewer first. Verify all 67 measurements, counts, mode and quality against Studio. Only after separate permission for simulated commands, stop this launcher and repeat with `--operator` to provision an Operator account. Check permissives, command feedback, one cycle and stop. Verify part records, CSV and PDF. Stop with Ctrl+C. Closing the HMI does not stop the controller. Restore the lab configuration as agreed with the owner.

## Verify before launching

Open a terminal in the **extracted ZIP root** containing `rockwell` and `apps`. Replace the quoted folder with the absolute binary folder. Keep the terminal in this directory throughout the check.

```sh
node rockwell/start.ts --station --standalone --bin-dir "C:\OpenWebHMI\target\debug" --check
```

On macOS or Linux use a path such as `"/home/operator/OpenWebHMI/target/debug"`. A successful check observes 67 good signals as Viewer, verifies the recorded part `AC-000010`, reads JSON and alarm history, checks CSV and PDF exports and checks the built page, gateway address and assets. It exits and removes the temporary session. No machine command is sent.

## Open the station

```sh
node rockwell/start.ts --station --standalone --bin-dir "C:\OpenWebHMI\target\debug"
```

- Open the complete printed loopback URL in a current browser. The server supplies the current gateway address to the built page. The ports change on each launch.
- Open the printed `sign-in.txt` path privately on this machine. Use `viewer` and the password from that file. Do not share credentials, session tokens or private reports.
- Check Overview, Sequence, Alarms and I/O. Machine controls remain disabled for Viewer. Open Production, compare its latest saved serial with the snapshot and try the CSV and PDF downloads. If the recorder is still starting, refresh the report.
- Log out and press **Ctrl+C** in the launcher terminal. This stops the local services and removes the temporary credentials, user database and alarm journal. Each regular launch creates a separate production database under `.openwebhmi/production` in your home directory. Preserve or remove it according to site policy.

## Troubleshooting and scope

| Symptom | Check |
| --- | --- |
| Missing executable or module | Confirm the binary folder, native platform, Node version and complete archive. Verify the active Python interpreter can import `websocket`. |
| Runtime page missing or blank | Check `apps/runtime-web/dist/index.html` and its `assets` folder. Open the printed HTTP URL. Re-extract the kit if assets are missing. |
| Login rejected | Use the private file and browser URL from the same running process. Previous sessions expire. |
| Recording unavailable | Check the recorder process and write access to the home directory. Missing observations may leave gaps. Preserve the SQLite file for diagnosis. |
| Startup times out | Check the matching simulator, project revision and local loopback access. Keep the supplied project host unchanged. |

This is a local evaluation setup. Do not expose these services to other machines. Hardware access, controller downloads and Operator testing require separate authorization and a verified isolated lab bench. Follow the station README and engineering handoff for those activities. Never use these checks to commission production equipment.
