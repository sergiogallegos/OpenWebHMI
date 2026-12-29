# Mesa Compute — Data Center Operations

**SIMULATION • MC01** is a fictional training system. All timings, priorities, loads and limits are illustrative. No protection, field I/O or operating instructions are provided.

## Offline walkthrough

Extract the entire ZIP and open index.html in Chrome. No server, credentials or network access are required. Every preview is a new local run. The clock is simulated elapsed time. Pausing and stepping affect training only. Reload resets history and notes. Export first.

1. Check both 800 kW feeds and the two halls. Choose **Pump failover** to jump to the first trip at 10 seconds. Choose Pause and +1 s twice. In Cooling open P03. Request is present without proof. At 15 seconds proof arrives and speed ramps.
2. In Events inspect P01 and acknowledge the trip as preview Operator. Viewer disables acknowledgment. In Trends choose Pump incident. By 25 seconds flow is back with zero spare. The simulated trip clears at 40 seconds and eligibility returns at 45. The original lead stays on standby.
3. Export the synthetic timeline CSV. Add notes and export the JSON shift summary under System. Select S10. Between 10 and 29 seconds the CDU stream stops. Inspect H01 CDU. The retained value ages, degrades and leaves a gap in the trace. Other sources continue. Two fresh scans restore quality.
4. System offers S01–S12 and S08b (loss of output). Selecting a scenario resets the run. Use the equipment tree or point search for any of 353 IDs. The preview role selector is a training aid only.

![Facility](screenshots/mesa-overview.png)

## Local read-only Viewer

Build from this matching OpenWebHMI checkout with Node 24.22.1, pnpm 12.14.0 and the pinned Rust toolchain. From the checkout root run these commands, substituting the absolute extracted directory for KIT.

    cargo build --locked -p openwebhmi-gateway -p sim-rockwell
    node KIT/gateway.ts --check
    node KIT/gateway.ts

Use the printed loopback URL and temporary viewer password. Ctrl+C removes the temporary database. Close the browser. The launcher uses ephemeral ports and a real Viewer account. No commands are configured. Both the simulator and native Runtime are separate from the offline preview. A disconnected Viewer never substitutes preview data. The launcher is exclusively for loopback. Use trusted, unmodified kits.

The native schema 1 project uses project.toml, views/overview.json and alarms/alarms.json. Open the project through the local gateway in Designer. Edit the native tabbed monitor separately from the offline teaching UI. Events provides the native pump trip alarm table and pressure/flow Trend. Gateway history gates analog writes at five seconds and admits discrete updates on receipt. Native timestamps and quality come from the gateway. Other event rules, diagnostics, incident investigation, notes and training controls are local browser features. Site counters in the connected view describe the recorded scenario. Native alarm state is separate.

## Engineering source and reproduction

Overlay source/ on the matching checkout. The project directory in the checkout is examples/projects/mesa-compute. The ZIP includes the input JSON, generated sources and runtime notices. Review edits before regenerating because the adapter replaces generated files.

    node examples/projects/mesa-compute/generate.ts
    pnpm --dir apps/runtime-web exec vitest run src/mesa
    pnpm --dir apps/website run demo
    node scripts/check_mesa.ts KIT/index.html

points.csv translates each path to a symbolic controller name and wire type. DINT enums use zero-based positions in bindings.json. REAL values lose some browser precision. Sim.toml and MesaCompute.L5X replay the same 60 samples of S01 from the model, including the reset at wrap. Polls are asynchronous and can miss transitions. Multiple viewers share the simulator clock. Only the browser runs all scenarios interactively.

**Physical bench · 29 December 2026.** Studio 5000 v37 imported, built and downloaded MesaCompute.L5X to an isolated CompactLogix 5069-L330ERM/A 37.11. The one-second memory replay disables output updates. A gateway Viewer received 353 Good paths and observed S01 trip, standby response, flow recovery without a spare and reserve restoration. See bench-s01.json for selected client observations. Other incidents remain browser exercises.

The ZIP includes editable L5X. The launcher remains simulator-only. A download replaces the current program. Separate bench use requires a verified backup, an isolated compatible CPU without field devices and an independently reviewed read-only mapping. BACnet/IP remains a future option.

## Training model and alarm schedule

FWS means facility water. TCS is the separate technology coolant circuit. A CDU exchanges heat between them. A UPS supplies a power distribution unit (PDU). Electrical IT totals sum dual-fed racks. Cooling plus other loads and losses are counted once. Pump and fan power follow cubic speed. Water heat uses 4.18 kJ/kg/K at 1 kg/L. The baseline 1,680 kW includes 80 kW of auxiliary heat. The approximately 67 L/s header includes both primary branches, air coils and auxiliary heat. The loop uses a lumped 42,000 kJ/K mass, a weather-dependent capacity and lagged temperatures. Flow is speed-limited and pressure scales with squared flow. Trips remove proof immediately. This is an illustrative approximation without site sizing or annual climate claims.

PUE is facility energy divided by IT energy. WUE is consumed liters per IT kWh. Dry-mode makeup is zero. Interval estimates require complete windows. Circulation does not count as consumption. Meter resets invalidate crossing windows. Trend history retains 30 minutes plus a boundary sample and up to 5,000 timeline events. Analog acquisition is one second, history five seconds plus quality edges, discrete history on change. Times are elapsed seconds with synthetic receipt latency of 20 ms.

| Condition | Activation / return | Consequence and inspection |
| --- | --- | --- |
| P2 trip or fewer than three eligible pumps | Immediate / input clears or eligibility returns | Check proof and exclusions |
| P2 request without proof | 6 s / proof or withdrawal | Compare request and feedback |
| P1 flow below 75% | 10 s / above 90% for 5 s | Cooling delivery risk, inspect pressure |
| P2 CDU mismatch above 15 points | 10 s / below 5 for 5 s | Compare valve signals |
| P2 inlet above 29 °C | 30 s / below 27 for 30 s | Compare fan and adjacent racks |
| P1 rack leak input | Immediate / input clears | Inspect source in rack faceplate |
| P2 low aisle pressure, branch restriction, utility or output interruption | Immediate / normal indication | Compare delivery, branch rise or feed loading |
| P2 stale CDU | Age over 3 s, Bad over 10 s / two fresh scans | Inspect heartbeat |
| P3 suspect inlet or infeasible dry target | Evidence present / absent | Compare adjacent inlets or weather |

Process timers require Good quality. Bad telemetry cannot return a process alarm. Acknowledgment changes only the local acknowledgment record and count. Events identify observation order, without attributing cause. The model cannot validate physical safety or infer failure with certainty.

Open **Designer instruments** below Overview, Cooling, Halls, Power or System to compare the selected native schema-1 instruments with the same simulated sample stream. Edit the JSON in views/overview.json and rebuild to update the preview. The schematic, local scenarios and incident tools live in the Runtime source.
