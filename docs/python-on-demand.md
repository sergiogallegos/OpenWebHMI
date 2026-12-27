# Run a Python application job on demand

An authorized operator or agent can start a reviewed calculation from Runtime, browser Designer or the CLI. Each invocation gets a new process and a private text result. Use [scheduled jobs](python-jobs.md) for recurring work and [reports](python-reports.md) for PDF and CSV downloads.

## Reproduce the Linux test

From the repository root with the pinned toolchains, workspace dependencies, CPython 3.11+ and Chromium installed, run

```sh
cargo build --locked -p openwebhmi-gateway -p sim-modbus
OWHMI_TEST_GATEWAY=1 STATION_CHROME=chromium python3 scripts/test_python_env.py EnvironmentTests.test_job_parameters EnvironmentTests.test_live_reports EnvironmentTests.test_pinned_catalog
```

The test creates temporary accounts, a loopback gateway and a Modbus simulator. Both browser clients and the CLI calculate 74,040 L/h from a reading of 1,234 L/min. The test also holds an invocation at 42% to exercise cancellation and rollback, then restarts the gateway with an unfinished run to check recovery. Omit `STATION_CHROME` for CLI checks alone.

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

## Configure a job catalog

Keep `[application_job]` for the existing flow check. Its ID is `default`. Copy [flow_quality.py](../crates/scripting/examples/flow_quality.py) into `scripts/` and add a second calculation to `project.toml`.

```toml
[application_jobs.quality]
schema_version = 1
name = "Check quality"
path = "scripts/flow_quality.py"
tags = ["mb/flow"]
roles = ["Administrator"]
timeout_seconds = 5
```

An Administrator can choose either calculation. An Operator sees only Check flow. Each definition needs a separate script file, distinct from handlers and reports. You can declare up to eight jobs in total and omit the legacy table entirely. Choose stable IDs matching `[a-z][a-z0-9_]{0,31}` and reserve `default` for the legacy table. Reusing an ID connects the calculation to earlier history under that ID.

## Declare typed job parameters

For a volume estimate, copy [batch.py](../crates/scripting/examples/batch.py) to `scripts/batch.py`. The example assumes the current flow in litres per minute stays constant for the requested duration. Add these tables to `project.toml` before preparing the release.

```toml
[application_jobs.batch]
schema_version = 1
name = "Estimate batch"
path = "scripts/batch.py"
tags = ["mb/flow"]
roles = ["Administrator"]
timeout_seconds = 5

[application_jobs.batch.parameters]
minutes = { type = "number", min = 1, max = 60 }
batch_id = { type = "text", max_length = 16 }
unit = { type = "choice", options = ["L", "m3"] }
include_quality = { type = "boolean" }
```

Define 1–12 required fields with keys matching `[a-z][a-z0-9_]{0,31}`. The legacy job uses `[application_job.parameters]`. With a parameters table, implement `run(samples, progress, parameters)`. The third argument is a dictionary keyed by field name. Omit the table to keep `run(samples, progress)`.

| Type | Accepted value |
| --- | --- |
| `number` | A finite JSON number from `min` through `max`, including decimals. Bounds must be within ±9,007,199,254,740,991. |
| `text` | Nonblank text without control characters. Set `max_length` to 1–256 Unicode code points. |
| `choice` | An exact match from 2–16 distinct printable strings of up to 48 characters each. |
| `boolean` | JSON `true` or `false`. An unchecked box sends `false`. |

Runtime and browser Designer generate controls from the selected catalog entry. The gateway verifies the active revision, role, field names and values before queueing. Each invocation keeps its own inputs. Tag readings are collected when the worker starts. The combined worker input must fit in 64 KiB.

Keep secrets out of these fields. Command lines can appear in shell history and process listings. The gateway omits the parameter dictionary from run records, but anything a script echoes in its result, log or error can persist in history.

## Test offline

Prepare a release and set `release` to the verified directory. Save the mock input as `samples.json` outside the project.

```json
{"mb/flow":{"path":"mb/flow","quality":"good","ts_ms":0,"value":{"type":"real","value":12.5}}}
```

```sh
python3 -I scripts/python_env.py application "$release" --samples samples.json
python3 -I scripts/python_env.py application "$release" --job quality --samples samples.json
```

The default flow check returns `Hourly equivalent 750 L/h`, progress `[10, 75, 100]` and a log. The second command requires the catalog example and returns `Flow quality good`. Replace the snapshot with `null` to test how each calculation handles missing readings.

### Exercise the batch job

Use the sample above with a release that includes the batch definition.

```sh
inputs='{"batch_id":"A1","minutes":2.5,"unit":"L","include_quality":true}'
python3 -I scripts/python_env.py application "$release" --job batch --samples samples.json --parameters "$inputs"
```

Expect `A1: 31.25 L (good)`. Change `minutes` to 61 to verify rejection before execution.

## Start, monitor and cancel

Start the verified release. In Runtime or Designer, open **Jobs**, choose an **Application job** if several are available, check the displayed release and select **Run job**. While a visible run is queued or running, the open Jobs dialog checks the gateway every second. Updates stop when the runs finish, you switch to history or you close the dialog. Use **Refresh** to discover a job started elsewhere. **Run log** shows completed diagnostics. Select **Cancel** to interrupt queued or running work and check the final state. Opening the dialog only lists runs.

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

For a named calculation, inspect `job-list` first. The response includes a role-filtered `catalog` of IDs and names. The `job_id` identifies the displayed queue. Without a selector, listing chooses the first accessible job, starting with the legacy job and then named jobs in ID order. Start, cancel and history commands without a selector always target `default` and fail if it is absent or inaccessible.

```sh
node scripts/reports.ts station job-start "$revision" --job quality
node scripts/reports.ts station job-list --job quality
node scripts/reports.ts station job-history "Flow quality" --job quality
```

For a parameterized job, read the definition from the role-filtered catalog and pass the JSON object before the final job selector. With the `inputs` variable above, run

```sh
node scripts/reports.ts station job-list --job batch
node scripts/reports.ts station job-start "$revision" --parameters "$inputs" --job batch
node scripts/reports.ts station job-list --job batch
```

To cancel a pending quality check, use its own run ID with `node scripts/reports.ts station job-cancel "$id" --job quality`.

A stale release fails on start. Refreshes can skip intermediate percentages. After a disconnect, list runs before retrying. The client never automatically replays a start.

## Search private job history

In Runtime or Designer, choose **Jobs → History**. Enter a run ID, release revision, job title, state or text from a result, error or log and choose **Search**. Clear the query to show recent runs. Choose **Current jobs** to return to the active queue.

The CLI returns the same records. An agent can look up a specific run after reconnecting or search for a diagnostic across deployments.

```sh
node scripts/reports.ts station job-history
node scripts/reports.ts station job-history "$id"
node scripts/reports.ts station job-history "flow unavailable"
node scripts/reports.ts station job-history interrupted
```

Search is a case-insensitive literal substring of up to 128 UTF-8 bytes. The response includes the newest 50 matching terminal records in submission order, newest first. Each entry carries its own `origin.name`, `origin.revision` and `origin.finished_at` in Unix seconds. The top-level revision identifies the active release. Use `job-list` for pending work. The CLI returns one snapshot per request.

The gateway scopes each search to the project, job ID and initiating user ID. The current release must include that job and its role list must still authorize the caller. An administrator cannot use this interface to inspect someone else's runs. Changing a role grant can remove access to earlier records.

### Storage and interrupted runs

The gateway keeps the latest 500 accepted on-demand runs per project across all users and job IDs. New runs evict the oldest finished records. History survives publication, rollback and restart in the same managed store. Scheduled workers and report files use separate lifecycles.

The gateway records acceptance before queueing. A confirmed cancellation of a queued job survives restart. When the gateway reopens the journal, it marks unfinished entries as failed with an interruption diagnostic and records the recovery time. It never resumes or replays those jobs. Intermediate percentages are transient. Check actual effects before retrying an interrupted job.

The private SQLite file is `<store>/<project-id>/job-history/runs.sqlite3`. The gateway manages it independently of the optional script database feature and project snapshots. Only one gateway can hold its directory lock. Preserve this directory and its permissions separately when moving a stopped project. Logs and results can contain sensitive information. Keep the gateway account and backups protected. If storage fails during completion, check the gateway logs and verify the outcome before resubmitting.

### Upgrade an existing gateway

**Stop the gateway and back up the entire job-history directory before upgrading.** The first time the new gateway opens an older journal, it assigns all existing runs to `default` and changes the SQLite application ID. This also happens for single-job projects. You can roll back project releases on the new gateway. Older gateway binaries refuse the upgraded journal. To downgrade, preserve the newer journal separately and restore the original backup while stopped. Runs since the backup will be absent from the restored history.

## Limits and recovery

- Review the [Linux capacity measurements](python-capacity.md) before enabling several CPU-heavy jobs.
- Each job has one active worker and four waiting slots by default. Set [project calculation limits](python-capacity.md#configure-calculation-limits) to reduce concurrency, queue depth and process budgets. Different jobs can run concurrently. Budget for up to eight application workers in addition to reports and scheduled work. A full queue rejects new starts. Reports have a separate queue.
- The gateway keeps up to 21 entries per queue in memory. Finished runs expire after 15 minutes and can be evicted sooner. Finish or cancel outstanding work before live publication or rollback. A release switch or restart clears the in-memory list. Use History to find retained on-demand results.
- Input and total worker output are capped at 64 KiB each. Logs hold 512 characters. By default Linux limits the process to 256 MiB of virtual address space, 10 CPU seconds and 64 KiB per regular file. Core dumps are disabled.
- The worker receives declared snapshots via stdin. It has no gateway RPC for tag writes, scheduled worker invocation or database access.
- **Run only trusted code.** The process retains OS access to files and networks. Use a restricted account. Live readiness checks execute module initialization. Cancelling a process cannot reverse external effects.
