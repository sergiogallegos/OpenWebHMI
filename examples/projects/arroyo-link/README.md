# Arroyo Link — Pipeline control center

**TRAINING • SYNTHETIC DATA** · Pipeline SCADA training demo informed by API RP 1165 display guidance. The teaching examples have no certification or regulatory standing. No equipment commands or operational procedures.

## First investigation

Extract the ZIP. Open index.html in Chrome. Choose Shift → Investigate frozen receipt, or open index.html#investigate. The exercise pauses at second 25. Compare Juniper, Cinder and Lantern. Open Receipt and check sequence, age and meter total. Open Trends and inspect the gap. On Shift step forward with +10 s and +1 s or resume playback. Alarms records escalation and recovery separately. Acknowledge as preview Operator, enter a shift note and export the evidence before resetting. Reload creates a fresh run. The preview role selector is local training only.

![Investigation](screenshots/arroyo-overview.png)

Use S02 and S03 to compare meter drift and a temporary inventory change at 60 s. Δorigin − Δreceipt − Δinventory is a signed teaching residual in barrels. A discrepancy alone cannot identify a cause. Require 60 consecutive eligible seconds. A duplicate sequence invalidates the result immediately. The first two missed samples show awaiting update, followed by STALE at age 3, BAD at 10 and one recovering frame before GOOD. The session can remain connected throughout.

S05 requests the second pump at 15 s. Transfer falls to 60% until proof at 20 s and duty returns at 45 s. S06 travels two seconds before the unknown indication. S07 masks tank quantity while preserving meter evidence. S08 records a note at 25 s. S09 interrupts visibility for 15 s. S10 ends injection at 1,200 bbl. The estimated front is only one third along a 3,600 bbl volume coordinate. S11 keeps both contradictory proof bits in exported history. Pressure is illustrative. No hydraulic solver, custody measurement, safety function or leak detection.

## Gateway Viewer

Build the matching checkout with the pinned Rust toolchain and Node 24.22.1. From the checkout root substitute the absolute extracted directory for KIT.

    cargo build --locked -p sim-rockwell -p openwebhmi-gateway
    node KIT/gateway.ts --check
    node KIT/gateway.ts

Sign in with the printed temporary Viewer credentials. Ctrl+C ends the loopback demonstration and removes temporary history. The real Rust Rockwell driver reads 153 symbols from sim-rockwell. S01 repeats at 121 frames independently of browser count. The gateway supplies native history and two validity alarm definitions. Normal Runtime renders the selected project tab, with a station frame for navigation and evidence. Designer edits the twelve native tab trees in views/overview.json. Keep their IDs intact. Advanced investigation tools and schematic rendering are TypeScript extensions. The 29 local values are offline calculations. The connected display calculates sequence age independently and leaves unsupported analytics unavailable. No simulated fallback. Polling jitter and separate reads preclude atomic scan claims. Use Trends for native history.

## Isolated controller handoff

Studio 5000 v37 imported, compiled and downloaded ArroyoLink.L5X to an isolated 5069-L330ERM/A 37.11 on 29 December 2026. This complete controller project contains the one-second synthetic S01 replay, 153 read-only tags and a private ReplaySecond counter. Only the CPU is configured. The other scenarios are offline exercises. The Rust gateway received every mapped symbol and observed the freeze and resumption of RCV while upstream sequences advanced. See bench-s01.json for selected client observations.

The launcher remains simulator-only. Downloading a project replaces the existing program. Separate bench use requires a verified backup, an isolated compatible CPU without field devices and an independently reviewed route and read-only mapping. The editable declarations and Structured Text are also included.

## Reproduce

Overlay source/ on the matching checkout and use examples/projects/arroyo-link as the kit source directory. Node generation replaces generated artifacts. The supplied Python oracle is used only for tests.

    python examples/projects/arroyo-link/arroyo_replay.py --check
    node scripts/check_arroyo.ts
    node examples/projects/arroyo-link/generate.ts
    pnpm --dir apps/runtime-web exec vitest run src/arroyo
    pnpm --dir apps/website run demo
    node scripts/check_station_preview.ts arroyo KIT/index.html
    node scripts/check_kit_viewer.ts KIT "Arroyo Link"

## Alert philosophy

| ID and priority | Trigger and return | Consequence and evidence question |
| --- | --- | --- |
| SESSION P1 | Disconnect until all sources fresh | Visibility lost. Which sequences resumed? |
| STATION_AGE P2 | Age 3 s, same incident escalates at 10 s, two fresh to return | Balance suspended. Which station stopped updating? |
| RESIDUAL P3 | Absolute residual above 2 for three valid frames, below 1 for three to return | Volume discrepancy. Do epochs and inventory agree? |
| TRAVEL_UNKNOWN P2 | Neither proof for three nontravel frames or both immediately, two exclusive frames clear | Position uncertain. Which switches are asserted? |
| TANK_QUALITY P3 | Invalid level until two valid frames | Inventory uncertain. Does the independent meter remain fresh? |

ORG is origin, BST booster, RCV receipt. TK is a tank, P a pump and XV an indicated valve. Hatched readings are uncertain. ▲ flags an exception. Pressure uses psig for gauge values and psi for differences. Sequence time is simulated seconds offline. Reports contain raw frames and incident indices within one run. No sub-second accuracy is implied.
