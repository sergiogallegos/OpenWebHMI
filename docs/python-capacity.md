# Measure Python workload isolation on Linux

A tag handler kept receiving fresh samples while eight [application jobs](python-on-demand.md) and one [report](python-reports.md) competed for CPU. The busiest two-CPU trial reached a 52.51 ms gap between callbacks at a 50 ms poll interval. The calculations used nearly all available CPU on that configuration. Leave headroom for other gateway work before deploying.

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

- The project allows eight independently running application jobs and four pending runs per job. Reports have their own queue. Queued jobs consume gateway memory and journal space. They spawn a worker only when execution begins.
- On a CPU-constrained host, reduce the number of CPU-heavy job definitions available concurrently or move recurring calculations away from the busy period. The two-CPU trials exhausted the [planning target for CPU headroom](planning/engine-and-capacity.md). The gateway does not reserve CPU for handlers.
- Size memory with real imports, input sizes, other handlers and scheduled scripts. The [per-process limits](python-on-demand.md#limits-and-recovery) do not cap the combined working set. Repeat with production workloads and observe sustained CPU, sample gaps, timeouts and memory pressure before setting site limits.
- This profile covers one simulated tag and short CPU bursts. It excludes sustained multi-driver traffic, simultaneous scheduled jobs, database pressure, physical devices and Windows.
