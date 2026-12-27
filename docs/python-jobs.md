# Schedule a Python application job on Linux

Use a scheduled job to read selected tags, calculate a metric, log diagnostics or append records to a [project SQLite database](python-databases.md). For operator requests, use an [on-demand job](python-on-demand.md) for a private text result or a [report](python-reports.md) for CSV and PDF downloads.

## Try the simulator

Run these commands at the repository root with the pinned toolchain, CPython 3.11+ and the workspace dependencies installed.

```sh
cargo build --locked -p openwebhmi-gateway -p sim-modbus --features project-db
OWHMI_TEST_GATEWAY=1 OWHMI_TEST_DATABASE=1 python3 scripts/test_python_env.py EnvironmentTests.test_scheduled_job
```

The temporary project converts a simulated 1,234 L/min into 74,040 L/h. The test checks two readings in SQLite, denied tag access, invalid live candidates, cancellation and timeout recovery. The example measures a rate. Total production would require integration over time. Omit the database feature and `OWHMI_TEST_DATABASE` to run without storage.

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
| `every_seconds` | 1–86,400 seconds before the first invocation and after each completion. |
| `handler_timeout_ms` | Required deadline of 100–60,000 ms per invocation. |

The scheduler accepts up to eight job registrations per release. Each enabled job has a separate worker. It runs once at a time with no queue or replay of missed periods. Different jobs can run concurrently. Legacy `on_timer` registrations stay inactive.

**Use trusted code.** Each process retains its OS account's file and network access. The tag and database grants apply to gateway calls. The application worker has no enforced memory or CPU quota. Use a restricted service account. Avoid using a periodic job for safety functions or deterministic control.

## Exercise the entry point offline

Prepare a release, set `release` to its directory and create a mock samples file outside the source tree, for example `flow-samples.json`.

```json
{"mb/flow":{"path":"mb/flow","quality":"good","ts_ms":10,"value":{"type":"real","value":125.5}}}
```

```sh
python3 -I scripts/python_env.py job "$release" flow --samples flow-samples.json
```

This explicitly executes the trusted function once, even for a disabled registration. Expect `Flow rate 7530 L/h` in the JSON logs. Supply exactly the declared keys with mock snapshots or `null`. The fixture accepts up to 64 KiB of input. It sets gateway time to zero, captures up to 32 log entries of 1,024 bytes each and denies database and tag write calls. Its process deadline includes five extra seconds for startup. Use the disposable gateway test for database behavior.

## Operate and cancel

Start the release in pinned or live mode. Designer displays the configured service name, delay, timeout and read grants when the script is selected. Follow the gateway logs at INFO for starts, completions and cancellations. A failed or timed-out invocation restarts its worker with backoff. An activation or shutdown interrupts the old workers. There is no durable job history.

In [live mode](python-environments.md#publish-and-roll-back-live-on-linux), the project owner can interrupt a running job. Set `base` to the project store directory containing `live.sock`. Read status and use the returned `active` and `generation` values.

```sh
python3 -I scripts/python_env.py live "$base" status
python3 -I scripts/python_env.py live "$base" cancel-job --active "$active" --generation "$generation" --job flow
```

Cancellation targets the invocation running when the gateway handles the request. An idle job, unknown ID or stale selection fails. The worker restarts and waits a full interval. Publish a revision with `enabled` set to `false` to stop future runs. Cancellation cannot undo accepted inserts or external effects. Use stable business keys to detect duplicate records after interruption.
