# Schedule a Python application job on Linux

Use a scheduled job to read selected tags, calculate a metric, log diagnostics or append records to a [project SQLite database](python-databases.md). For operator requests, use an [on-demand job](python-on-demand.md) for a private text result or a [report](python-reports.md) for CSV and PDF downloads.

## Try the simulator

Run these commands at the repository root with the pinned toolchain, CPython 3.11+ and the workspace dependencies installed.

```sh
cargo build --locked -p openwebhmi-gateway -p sim-modbus --features project-db
OWHMI_TEST_GATEWAY=1 OWHMI_TEST_DATABASE=1 python3 scripts/test_python_env.py EnvironmentTests.test_scheduled_job EnvironmentTests.test_schedule_recovery
```

The temporary project converts a simulated 1,234 L/min into 74,040 L/h. The test checks two readings in SQLite, denied tag access, invalid live candidates, cancellation and timeout recovery. The example measures a rate. Total production would require integration over time. Omit the project database feature and `OWHMI_TEST_DATABASE` to skip the rate inserts. The scheduler still journals attempts. The second test verifies retry, shared worker limits and restart recovery.

## Register a job

Start with a [managed Linux project](python-environments.md). Copy [flow_job.py](../crates/scripting/examples/flow_job.py) into `scripts/`. Add the following object to the array in `scripts/scripts.json`. Review the file and permissions before enabling it.

```json
{
  "id": "flow",
  "path": "scripts/flow_job.py",
  "enabled": true,
  "handler_timeout_ms": 5000,
  "triggers": [{
    "kind": "scheduled_job",
    "schema_version": 1,
    "identity": "line_metrics",
    "every_seconds": 30,
    "reads": ["mb/flow"]
  }]
}
```

Use a dedicated registration with one trigger. Define a synchronous `job()` function that returns `None`. Check quality and handle missing values. The module loads once per worker and can retain memory across runs. Startup and live preparation execute module initialization, so keep effects inside the function.

| Field | Contract |
|---|---|
| `identity` | A service name of 1–64 ASCII letters, digits, underscores or hyphens for gateway logs. The registration's `id` controls database grants. |
| `reads` | Up to 32 unique declared tag paths. Use `[]` for no reads. The gateway rejects undeclared reads and all job tag writes. |
| `every_seconds` | 1–86,400 seconds before the first invocation and between normal runs, measured from completion. |
| `missed` | Optional. Use `skip` (default) or `run_once` for overdue work after restart. |
| `retry` | Optional. Set both `max_retries` (1–3 additional attempts) and `delay_seconds` (1–300). Omit to disable retries. |
| `handler_timeout_ms` | Required deadline of 100–60,000 ms per invocation. |

The scheduler accepts up to eight job registrations per release. Each enabled job has a dedicated interpreter and at most one due or running invocation. Additional periods never form a backlog. Legacy `on_timer` registrations stay inactive.

## Choose a recovery policy

For an idempotent metric calculation, the following trigger allows up to three total attempts. It coalesces any number of missed periods into one invocation on restart.

```json
{
  "kind": "scheduled_job",
  "schema_version": 1,
  "identity": "line_metrics",
  "every_seconds": 30,
  "reads": ["mb/flow"],
  "missed": "run_once",
  "retry": { "max_retries": 2, "delay_seconds": 5 }
}
```

- Each completion sets the next due time. A worker failure or timeout consumes an attempt. If retries remain, the next attempt becomes eligible after the configured delay. Worker startup, backoff and slot contention can delay execution further. Success, exhausted retries or cancellation resets the next attempt to 1 after the normal interval.
- Restarting the same release preserves a future due time and attempt number. If a due time has already passed, `skip` starts a new interval and `run_once` makes that single pending attempt eligible immediately. Reliable host time matters because recovery uses Unix timestamps.
- The gateway commits a running record before calling Python. Recovery marks unfinished records `interrupted` and starts a fresh interval even with `run_once`. A release change or rollback also starts a fresh interval. The previous attempts remain searchable.
- A failed or interrupted call may have already changed external state. Enable retries only when duplicate effects are safe. Keep retries disabled for non-idempotent operations and reconcile uncertain outcomes before rerunning them.

## Budget scheduled work

Scheduled invocations share [calculation slots](python-capacity.md#configure-calculation-limits) with on-demand jobs and reports. A due job waits for a free slot before its invocation deadline starts. It contributes one waiter to the project total while blocked. The per-definition queue depth applies to reports and on-demand jobs. A persistent scheduled interpreter stays resident between invocations even if the project has only one execution slot.

On Linux, `memory_mib` bounds the process address space and `cpu_seconds` sets a profiling timer for module initialization and each invocation separately. The defaults are 256 MiB and 10 CPU seconds. Review existing jobs before upgrading, especially scripts with large imports or a wall timeout above 10 seconds. Tag-change handlers run independently of these budgets.

**Use trusted code.** Each process retains its OS account's file and network access. The tag and database grants apply to gateway calls. Use a restricted service account. Avoid using a periodic job for safety functions or deterministic control.

## Exercise the entry point offline

Prepare a release, set `release` to its directory and create a mock samples file outside the source tree, for example `flow-samples.json`.

```json
{"mb/flow":{"path":"mb/flow","quality":"good","ts_ms":10,"value":{"type":"real","value":125.5}}}
```

```sh
python3 -I scripts/python_env.py job "$release" flow --samples flow-samples.json
```

This explicitly executes the trusted function once, even for a disabled registration. Expect `Flow rate 7530 L/h` in the JSON logs. Supply exactly the declared keys with mock snapshots or `null`. The fixture accepts up to 64 KiB of input. It sets gateway time to zero, captures up to 32 log entries of 1,024 bytes each and denies database and tag write calls. Its process deadline includes five extra seconds for startup. Use the disposable gateway test for database behavior.

## Inspect schedule history

As the local release-store owner, set `base` to the project directory under the managed store, for example `base="$store/station"`. Both pinned and live projects support read-only inspection.

```sh
python3 -I scripts/python_env.py schedules "$base"
python3 -I scripts/python_env.py schedules "$base" --job flow --limit 50
```

The JSON response includes `schedules` with the last activated definitions, revision, next attempt and due time, and `runs` with the newest attempts first. Filter by registration ID. The command returns 25 attempts by default and accepts 1–100. The journal keeps the latest 500 terminal attempts across the project plus active attempts. Times ending in `_ms` are Unix milliseconds for timestamps or milliseconds for durations.

An attempt can be `running`, `complete`, `failed`, `timeout`, `cancelled` or `interrupted`. A null schedule due time means the invocation started and the next deadline has yet to be armed. A stopped gateway can leave a running record until recovery. Check gateway logs for the actual error. The journal omits exception text, script output and tag samples.

The gateway holds an exclusive scheduler lock. Keep `<store>/<project-id>/schedule-history/` private to the gateway account. The SQLite journal is independent of optional project databases, release snapshots and private operator job history. Back up the complete directory with the gateway stopped. Restoring an older copy can make previously processed work eligible again. Verify external effects before restart.

## Operate and cancel

Start the release in pinned or live mode. Designer displays the configured service name, delay, timeout, recovery policy and read grants when the script is selected. Follow the gateway logs at INFO for starts, completions and cancellations. A failed or timed-out invocation restarts its worker with backoff. An activation or shutdown interrupts the old workers.

In [live mode](python-environments.md#publish-and-roll-back-live-on-linux), the project owner can interrupt a running job. Set `base` to the project store directory containing `live.sock`. Read status and use the returned `active` and `generation` values.

```sh
python3 -I scripts/python_env.py live "$base" status
python3 -I scripts/python_env.py live "$base" cancel-job --active "$active" --generation "$generation" --job flow
```

Cancellation targets the invocation running when the gateway handles the request. An idle job, unknown ID or stale selection fails. The worker restarts and waits a full interval. Publish a revision with `enabled` set to `false` to stop future runs. Cancellation cannot undo accepted inserts or external effects. Use stable business keys to detect duplicate records after interruption.
