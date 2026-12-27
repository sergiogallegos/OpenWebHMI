# Run a Python application job on demand

An authorized operator or agent can start a reviewed calculation from Runtime, browser Designer or the CLI. Each invocation gets a new process and a private text result. Use [scheduled jobs](python-jobs.md) for recurring work and [reports](python-reports.md) for PDF and CSV downloads.

## Reproduce the Linux test

From the repository root with the pinned toolchains, workspace dependencies, CPython 3.11+ and Chromium installed, run

```sh
cargo build --locked -p openwebhmi-gateway -p sim-modbus
OWHMI_TEST_GATEWAY=1 STATION_CHROME=chromium python3 scripts/test_python_env.py EnvironmentTests.test_live_reports
```

The test creates temporary accounts, a loopback gateway and a Modbus simulator. Both browser clients and the CLI calculate 74,040 L/h from a reading of 1,234 L/min. The test also holds an invocation at 42% to exercise cancellation and rollback. Omit `STATION_CHROME` for CLI checks alone.

## Declare the calculation

In a [managed Linux project](python-environments.md), copy [flow_check.py](../crates/scripting/examples/flow_check.py) to `scripts/flow_check.py`. Keep the file separate from handlers and reports. Use `[]` in `scripts/scripts.json` if there are no event handlers or scheduled jobs. Add one table alongside the Python lock in `project.toml`.

```toml
[application_job]
schema_version = 1
name = "Check flow"
path = "scripts/flow_check.py"
tags = ["mb/flow"]
roles = ["Administrator", "Operator"]
timeout_seconds = 30
```

Declare up to 32 unique project tags, a printable ASCII name up to 42 characters and a deadline of 1–60 seconds. Tags are sampled individually when work starts. A missing reading is `None`. Check quality and type before using a reading. Use `tags = []` to calculate without live inputs.

Implement a synchronous `run(samples, progress)`. Call `progress(percent)` with strictly increasing integers from 1 through 99. Return nonblank text of up to 2,048 UTF-8 bytes. Only successful completion sets progress to 100. Use `print()` for brief diagnostics. Keep sensitive information out of logs, exceptions and results.

List one or more of `Administrator`, `Designer` and `Operator`. Review what the declared snapshots disclose independently of view permissions. The gateway checks the current account, project and roles on every command. Only the initiating user can inspect or cancel a run, including when another user has administrator privileges.

## Test offline

Prepare a release and set `release` to the verified directory. Save the mock input as `samples.json` outside the project.

```json
{"mb/flow":{"path":"mb/flow","quality":"good","ts_ms":0,"value":{"type":"real","value":12.5}}}
```

```sh
python3 -I scripts/python_env.py application "$release" --samples samples.json
```

This executes the trusted function with mock readings. Expect `Hourly equivalent 750 L/h`, progress `[10, 75, 100]` and a log. Replace the snapshot with `null` to exercise the example's error handling.

## Start, monitor and cancel

Start the verified release. In Runtime or Designer, open **Jobs**, check the displayed release and select **Run job**. **Refresh** retrieves progress, state and results. **Run log** shows completed diagnostics. Select **Cancel** to interrupt queued or running work, then refresh to confirm the final state. Opening the dialog only lists runs.

For CLI access set `OWHMI_GATEWAY` to WSS or numeric loopback WS. Supply `OWHMI_USER` and `OWHMI_PASSWORD` privately. Replace `station` with the project ID. Review the first response and set `revision` to its full revision string.

```sh
node scripts/reports.ts station job-list
node scripts/reports.ts station job-start "$revision"
node scripts/reports.ts station job-list
```

The start response identifies the run in `jobs[0].id`. Set `id` to that value to cancel outstanding work.

```sh
node scripts/reports.ts station job-cancel "$id"
```

A stale release fails on start. Refreshes can skip intermediate percentages. After a disconnect, list runs before retrying. The client never automatically replays a start.

## Limits and recovery

- One job definition per release has one active worker and four waiting slots. A full queue rejects new starts. Reports have a separate queue.
- The gateway keeps up to 21 entries per queue in memory. Finished runs expire after 15 minutes and can be evicted sooner. Finish or cancel outstanding work before live publication or rollback. A release switch or restart clears history.
- Input and total worker output are capped at 64 KiB each. Logs hold 512 characters. Linux limits the process to 256 MiB of virtual address space, 10 CPU seconds and 64 KiB per regular file. Core dumps are disabled.
- The worker receives declared snapshots via stdin. It has no gateway RPC for tag writes, scheduled worker invocation or database access.
- **Run only trusted code.** The process retains OS access to files and networks. Use a restricted account. Live readiness checks execute module initialization. Cancelling a process cannot reverse external effects.
