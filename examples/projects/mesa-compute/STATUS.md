# Mesa Compute delivery record

## Checkout audit

| Capability | Implementation boundary |
| --- | --- |
| Native | Schema 1 projects, Designer JSON views, shared Runtime, KpiCard, ValueDisplay, Trend, AlarmTable, gateway Viewer and SQLite history |
| Native | Rockwell symbolic reads and loopback sim-rockwell. Cell 1 demonstrates this transport. North Loop, Orbit and PackML separate offline training from connected monitoring. |
| Extension | Time-indexed simulator replay for correlated signals. Existing sine and toggle behaviors cannot coordinate a trip. |
| Simulated | MC01 dynamics, local alarm rules, incident investigation, preview roles and evidence. Browser history never represents a gateway journal. |
| Unavailable | BACnet/IP (post-v1 candidate), controller commissioning, protection, field writes and certified limits |

The packaging baseline is scripts/package_cell.py with single-file Vite builds, CSP, source notices and checksums. Connected monitoring uses the standard runtime. The offline exercise uses the Compact station layout. All acceptance evidence below concerns synthetic data.

## 2026-12-29 local evidence

1. Baseline and failover passed. A ten-minute steady run reached 300 facility kWh. P03 requested at 12 s, proved at 15 s, with no spare at 25 s and one spare at 45 s.
2. Nine Vitest cases covered S01 through S12 including both S08 variants. Two Python tests checked XML structure, bindings, trace timing and rejection of malformed contracts.
3. Chrome 159 checked seven sections at 1920×1080, 1366×768, 768×1024 and 390×844, file URL with network schemes blocked. The paused S01 timeline retained 11 events across navigation. Two manual ticks averaged 33.5 ms including two paint frames per tick. One post-navigation JS heap sample was 3.92 MB. This is a smoke measurement. No endurance or wall-clock delivery guarantee.
4. Local Rust sim-rockwell and gateway received 353 Good Viewer updates, P03 proof and native P01 alarm activation and clearance. The extracted runtime rendered native readings in Chrome. Screenshots are in the ZIP. Run python scripts/test_mesa.py and node scripts/check_kit_viewer.ts KIT MC01 in addition to DEPLOY.md.
5. Pending manual Designer round trip, multi-hour retention, fault injection beyond the scenarios, and independent engineering review. The CLI project validator expects machine.spec.json and does not validate this gateway-format project. Offline training screens are React source. The native editable monitor covers the data and gateway services separately. Preview zoom uses preset durations with automatic per-pen scales. Reload starts a fresh run.

## Designer verification

The automated PropertyPanel test checked the 353 bindings, schema, unique component IDs, a label edit and JSON round trip, widget import and a missing mapping. The test preserves the full view for deployment. Importing individual widgets generates new IDs. Station-specific tools are edited in Runtime source. Live Designer saves remain untested.

Offline Designer instruments use the native ViewRenderer and current simulated samples. Chrome opened the FWS panel and checked live cards.

## CompactLogix S01 evidence

The Studio 5000 v37 import had zero errors and warnings. The compiled ACD was reopened and exported for comparison. Only the local CPU was configured. The Rust typed sample read 1,600 kW and two BOOL statuses. The gateway Viewer received all 353 Good paths and zero non-Good updates. Seconds from the Viewer check were trip 5.214, request 7.529, proof 10.980, flow 66.986 L/s at 19.041 with reserve code 1, trip return 35.144 and spare code 0 at 40.890. The native alarm activated and cleared. In bench-s01.json normal means flow recovered with no spare and healthy means the spare returned. Polling missed intermediate ramp points. This short synthetic hardware test is separate from browser tests.
