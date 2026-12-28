# Run a Python report on Linux

A [managed CPython release](python-environments.md) can declare one read-only calculation. A run takes current tag values, [saved SQLite records](python-databases.md) or both and produces a CSV and a one-page PDF. An agent or a human can use the same files, mock inputs and CLI. Opening a view or checking a project never starts a calculation.

For measurements with a report running alongside eight application jobs and a tag handler, see the [Linux capacity profile](python-capacity.md).

## Try it without equipment

From the repository root with the pinned toolchains, installed workspace packages, CPython 3.11+ and Chromium, run the controlled test.

```sh
cargo build --locked -p openwebhmi-gateway -p sim-modbus
OWHMI_TEST_GATEWAY=1 STATION_CHROME=chromium python3 scripts/test_python_env.py EnvironmentTests.test_live_reports
```

The test creates a temporary project, loopback Modbus simulator, gateway and local accounts. It requests reports through the CLI, Runtime and browser Designer. All three downloads should agree. A rate of 1,234 L/min gives 74,040 L/h. This extrapolation assumes constant flow. It does not measure historical volume. Omit `STATION_CHROME` for the CLI check alone.

## Author the calculation

Copy [flow_report.py](../crates/scripting/examples/flow_report.py) into your project's `scripts/` directory. Use an existing numeric tag or update both references to `mb/flow`. Keep `scripts/scripts.json` as an array of event handlers. Use `[]` for a report-only release. Add this table alongside the [Python lock](python-environments.md#declare-a-target-and-local-wheels) in `project.toml`.

```toml
[report]
schema_version = 1
name = "Flow summary"
path = "scripts/flow_report.py"
tags = ["mb/flow"]
roles = ["Operator", "Designer", "Administrator"]
timeout_seconds = 5

# Optional. Remove this table for manual runs only.
[report.schedule]
identity = "flow-scheduler"
every_seconds = 3600
```

Schema 1 fixes the entry point, input shape and available capabilities. Declare 1–32 unique project tags, an ASCII title up to 42 characters, and a timeout of 1–60 seconds. With a records selection, tags may be empty. Use a distinct Python file directly under `scripts/`. Review source and dependencies before preparation.

| Invocation | Input and authority | Result |
|---|---|---|
| Manual report | Authenticated session with a listed role. Viewer cannot run reports. | Only the caller can list, cancel or download that manual run. |
| Scheduled report | Gateway service name from the release, 5–86,400 seconds between ticks. The first tick follows a full interval. | Listed roles can read shared results. Only a listed Administrator can cancel a scheduled run. |
| Tag change | Separate [event worker](../crates/scripting/README.md) and registration | Existing handler API, including its write path |
| [On-demand job](python-on-demand.md) | Current account with a listed role and the selected revision | Private text result, progress and diagnostics |
| [Scheduled job](python-jobs.md) | Separate service with declared tag reads | Logs and optional granted database operations |
| Alarm, view open or general timer callback | Unsupported by this report interface | No invocation |

The service name identifies the trigger in gateway logs. It confers no OS credentials or user privileges. Each report worker receives only the declared samples through its input pipe. It has no gateway RPC, write sink, database or HTTP helper. The project release controls disclosure of the selected tags to the listed roles independently of which views are open.

Implement `report(samples)` with a dictionary keyed by tag path. The optional `$records` key holds a list of rows. Each tag value is a [TagSnapshot](../crates/scripting/python/system/_types.py) or `None`. Values are read individually when work starts. `ts_ms` is gateway publication time. Optional `driver_ts_ms` is the observation time and can stay unchanged when quality changes. Check quality and type before computing. Return a list of 1–24 triples of measurement, value and unit. Each cell accepts finite numbers or printable ASCII, with widths of 39, 27 and 14 characters respectively. Text with a leading spreadsheet formula marker is rejected. Both formats use the same rows and only the standard library. Keep sensitive details out of printed output and exceptions.

## Check a release offline

Follow [plan and prepare](python-environments.md) and set `release` to the verified release directory. Save this fixture as `samples.json` using the exact declared keys.

```json
{"mb/flow":{"path":"mb/flow","quality":"good","ts_ms":0,"value":{"type":"int","value":1234}}}
```

```sh
python3 -I scripts/python_env.py report "$release" --samples samples.json --out flow-check
```

This explicitly executes trusted code and creates a new directory with `report.csv` and `report.pdf`. Repeat with a stale or null sample in a separate directory. The example should reject either with a file-level diagnostic.

## Operate the gateway

Start the [verified release](python-environments.md) with `--python-release`. In [live mode](python-environments.md#publish-and-roll-back-live-on-linux), finish or cancel outstanding jobs and download results before publishing. A successful switch clears the report list. Set `OWHMI_GATEWAY` to WSS or numeric loopback WS and supply `OWHMI_USER` and `OWHMI_PASSWORD` privately to the process. Replace `station` with the active project ID.

```sh
node scripts/reports.ts station start
node scripts/reports.ts station list
# Set job to the ID returned by start. Download only after completion.
node scripts/reports.ts station download "$job" csv flow.csv
node scripts/reports.ts station download "$job" pdf flow.pdf
# For a queued or running invocation instead
node scripts/reports.ts station cancel "$job"
```

The gateway accepts job IDs and format names. Only the local CLI takes a destination path and it refuses overwrites. In the standard Runtime header or connected Designer choose **Reports**, **Run report**, then **Refresh**. Inspect status, run log and any error. Choose **CSV** or **PDF** after completion. After a disconnect, list or refresh before submitting again. Commands are never replayed automatically.

## Limits and recovery

- One report worker runs at a time with four FIFO waiting slots by default. Manual and scheduled reports share [project calculation limits](python-capacity.md#configure-calculation-limits) with on-demand jobs. A full queue rejects manual starts and logs skipped scheduled ticks. Missed periods do not generate a backlog.
- Inputs and worker responses each have a 64 KiB limit. Printed diagnostics are capped at 512 characters. Jobs, logs and files share a 21-entry memory store. Finished entries expire after 15 minutes and may be evicted earlier under load. Restart clears everything.
- A crash or deadline fails the individual run. Cancellation and gateway shutdown drop the child process. By default Linux limits the worker to 256 MiB of virtual address space, 10 CPU seconds and 64 KiB per regular file. Core dumps are disabled. Other OS targets are unverified and release planning rejects reports there.
- **Run only trusted code.** The subprocess is not a sandbox. Python can still access host files and networks or create descendants under the gateway account. Use a restricted OS account and separate network controls. There is no durable scheduling, automatic retry, arbitrary user code submission or general-purpose job API.
