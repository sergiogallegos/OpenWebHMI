# Measure Python workload isolation on Linux

A tag handler kept receiving fresh samples while eight [application jobs](python-on-demand.md) and one [report](python-reports.md) competed for CPU. The busiest two-CPU trial reached a 52.51 ms gap between callbacks at a 50 ms poll interval. The calculations used nearly all available CPU on that configuration. Leave headroom for other gateway work before deploying.

## Configure calculation limits

Add this optional top-level table to `project.toml` in a managed Linux project with at least one job or report. The following example serializes calculations and allows two pending runs per definition.

```toml
[calculation_limits]
max_workers = 1
queue_depth = 2
memory_mib = 128
cpu_seconds = 3
```

Each setting is an integer. Include only the settings you want to change. Omitting the table keeps the original concurrency and worker limits.

| Setting | Range | Default | Scope |
| --- | --- | --- | --- |
| `max_workers` | 1–17 | One slot per configured calculation | Up to eight scheduled jobs, eight on-demand jobs and one report, including report timer ticks |
| `queue_depth` | 1–4 | 4 | Pending runs per on-demand job ID or report, including requests waiting for a shared slot |
| `memory_mib` | 64–256 | 256 | Virtual address space per CPython calculation process |
| `cpu_seconds` | 1–10 | 10 | CPU time per calculation process or scheduled invocation |

Each definition runs at most one request at a time. Its oldest queued request competes for a shared slot. The gateway grants slots in the order that workers request them. After a run, a busy definition must wait behind other definitions already requesting a slot. The execution timeout starts when a run gets its slot. A waiting request stays queued and cancellable. A full queue rejects a new start or skips a scheduled report tick.

Linux applies the memory and CPU limits before loading the project module. Offline calculation tests and live readiness checks apply the same process limits. Test imports and representative calculations at the proposed limits. A module may need substantially more virtual memory than its resident data suggests. CPU seconds bound accumulated process time, so one busy process can still use an entire core. A [scheduled application job](python-jobs.md#budget-scheduled-work) takes a slot when due. It can wait once and its interpreter remains resident between runs. Tag handlers, deployment checks and the gateway itself need separate capacity.

Upgrade the gateway and release tools together. Older gateways can ignore this table. Confirm the running policy through the administrator view before relying on it.

Review the effective settings in the `calculation_limits` field of the [release plan](python-environments.md). Use the existing preparation and publication commands. A change to this table alone is compatible with live publication. Finish or cancel outstanding work first. A rollback restores the previous policy.

### Monitor a running project

Sign in as an Administrator with access to the selected calculation. In Runtime or browser Designer, open **Jobs** or **Reports** and read **Project capacity**. Choose **Refresh** for a new snapshot. The [authenticated CLI](python-on-demand.md#start-monitor-and-cancel) returns the same information.

```sh
node scripts/reports.ts station job-list
node scripts/reports.ts station list
```

The optional `resources` object contains the effective `limits`, `active` slots, `queued` requests across all definitions including due scheduled jobs awaiting a slot and `rejected` starts due to full queues since activation. This last counter includes skipped report ticks. Restarting or changing releases resets the counters. Counts can change while a snapshot is collected. Other roles retain their existing private run views and receive no project totals.

To exercise the one-slot policy, build the gateway and simulator as shown below, then run

```sh
OWHMI_TEST_GATEWAY=1 python3 scripts/test_python_env.py EnvironmentTests.test_calculation_limits EnvironmentTests.test_shared_worker_limit
```

The integration test publishes a single-slot configuration, queues a second job and a report behind a running job, checks rejection and cancellation, then verifies report completion and rollback. The full capacity profile below uses the original defaults.

## Run the profile

Use Linux with readable `/proc`, CPython 3.11+, Node with TypeScript support and the Rust workspace toolchain. Run from the repository root on an isolated test host. The profile can occupy nine logical CPUs for a short burst. It starts a loopback gateway and Modbus simulator with temporary accounts, scripts and storage. No controller or browser is required.

```sh
cargo build --workspace --all-features --locked
export OWHMI_TEST_GATEWAY=1
python3 scripts/test_python_env.py EnvironmentTests.test_python_capacity
```

For a constrained trial, first check the permitted CPU list with `taskset -pc $$`. If CPUs 0 and 1 are available, run

```sh
taskset -c 0,1 python3 scripts/test_python_env.py EnvironmentTests.test_python_capacity
```

The affinity applies to the entire fixture, including the simulator and test clients. It does not emulate the processor, storage or thermals of an edge computer. The final JSON line identifies the profile as `python-capacity-v1`. Archive it with the commit, build features, host description and CPU selection. Repeat at least three times under comparable conditions.

## Workload and checks

1. Poll one simulated Modbus register every 50 ms. The tag-change handler reports its process ID, the reading, the source timestamp and the callback time over a local socket. Record 30 fresh callbacks before starting calculations.
2. Start eight separate calculations and one report. Each worker confirms readiness over a private socket. Fill four waiting slots per job. Check all 32 queued IDs and reject the fifth waiting request per job both before and during CPU load.
3. Start CPU work in all nine processes. Collect 30 further callbacks from the original handler. Every reading must be 1,234 with a strictly increasing sample timestamp. Every calculation must accumulate CPU time. A stalled or replaced handler fails the test.
4. Cancel a queued run and its active predecessor during the load. Force a different process to exit with code 17. Check all 40 application outcomes by run ID, including the original input for each surviving run. Expect 37 successes, two cancellations and one failure. Check the completed report and its CSV value.
5. Start another run in the previously crashed queue. Shut down the gateway while that script is waiting inside its entry point. Require a clean gateway exit and the worker socket to close.

Keep gateway logs flowing. During development an unread stdout pipe filled with lifecycle messages and stalled the test. A log collector that stops reading can block gateway tasks. The fixture drains output through shutdown.

## Recorded trials

Measured on 2026-12-26 with gateway code at `dcb5aa6`, debug all-features build, AMD Ryzen 9 7900X, Linux x86-64, CPython 3.14.10 and Node 26.13.1. All three trials per CPU selection passed. The first three used CPUs 0–23 and the last three used CPUs 0–1.

| Logical CPUs | Trial | Idle max gap (ms) | Loaded p95 gap (ms) | Loaded max gap (ms) | Max loaded sample age (ms) | Calculation CPU cores | Loaded RSS (MiB) |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 24 | 1 | 50.96 | 50.42 | 50.43 | 1 | 8.96 | 182.6 |
| 24 | 2 | 51.04 | 50.32 | 50.38 | 0 | 8.96 | 182.7 |
| 24 | 3 | 50.9 | 50.37 | 50.66 | 1 | 8.96 | 182.3 |
| 2 | 1 | 51.18 | 51.51 | 52.37 | 4 | 1.99 | 181.4 |
| 2 | 2 | 50.69 | 52.46 | 52.51 | 3 | 2.0 | 181.4 |
| 2 | 3 | 51.04 | 51.31 | 51.39 | 4 | 1.98 | 181.5 |

Each timing window covers 29 monotonic callback intervals. The p95 uses the nearest rank. Sample age uses the callback wall clock minus the gateway sample timestamp, with millisecond resolution. These observations describe one short run of a minimal handler. They cannot establish a hard latency bound or detect every missed driver poll.

CPU cores equal the sum of user and system CPU seconds consumed by the nine calculation workers divided by elapsed time during the loaded callbacks. The gateway and handler together used roughly 49–50 MiB RSS before the calculations. Under load, the gateway used about 33–34 MiB, the handler 17–18 MiB, the report 15 MiB and the application workers 117 MiB combined. The sum of process RSS can count shared pages multiple times. The measurement is a snapshot and excludes the simulator, clients and operating system.

## Deployment decisions

- By default the project allows eight independently running application jobs and four pending runs per job. Reports have their own queue. Queued jobs consume gateway memory and journal space. They spawn a worker only when execution begins.
- On a CPU-constrained host, lower `max_workers` to limit concurrent calculations or move recurring calculations away from the busy period. The two-CPU trials exhausted the [planning target for CPU headroom](planning/engine-and-capacity.md). The gateway does not reserve CPU for handlers.
- Size memory with real imports, input sizes, other handlers and scheduled scripts. The [per-process limits](python-on-demand.md#limits-and-recovery) do not cap the combined working set. Repeat with production workloads and observe sustained CPU, sample gaps, timeouts and memory pressure before setting site limits.
- This profile covers one simulated tag and short CPU bursts. It excludes sustained multi-driver traffic, simultaneous scheduled jobs, database pressure, physical devices and Windows.
