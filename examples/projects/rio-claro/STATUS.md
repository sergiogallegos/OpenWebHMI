# Rio Claro • local acceptance

| Capability | Boundary |
| --- | --- |
| Native | Schema 1 project, registered Tabs, Label, KpiCard, ValueDisplay, AlarmTable, Trend, standard Viewer and gateway historian. Zero-based FC03 u16 reads using existing Rust Modbus driver. |
| Shared | Operator station frame, group age and history lanes, loopback deployment launcher and offline CSP packaging |
| Simulation | Python source, offline traces, local calculations, instructor controls, quality and incident exercise |
| Pending | M580 register worksheet verification in Control Expert, controller compatibility and all physical validation |

The canonical input has 162 points. All supplied CSV fields matched before generation. Simulator self-check passed 12 × 181 frames and FC03/04, hole and refusal tests.

Two Python tests compared all 2,172 offline observations with the simulator, encoded words and all 139 bindings. Five Vitest cases covered W00–W11, alarm timing, quality, incomplete intervals, invalid words, wrap and session interruption. Chrome 159 passed twelve pages on four viewport sizes with networking blocked. Two concurrent Chrome Viewer sessions displayed W11 through the real Rust gateway. The server observed FC03 ranges (0,43), (100,28), (200,26), (300,42). Two WebSocket viewers received 139 good, bad and restored updates after a simulator restart. Manual Designer round trip and hardware tests remain pending.

## Designer verification

The automated PropertyPanel test checked the 139 bindings, schema, unique component IDs, a label edit and JSON round trip, widget import and a missing mapping. The test preserves the full view for deployment. Importing individual widgets generates new IDs. Station-specific tools are edited in Runtime source. Live Designer saves remain untested.
