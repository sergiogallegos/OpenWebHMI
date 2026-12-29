# Arroyo Link • design review 1

The Kit 05 audit applies to this checkout. Cell 1, North Loop, PackML, Orbit and Mesa ship separately. The design reference is the supplied brief. No licensed clauses reviewed and no claim of compliance.

| Capability | Boundary |
| --- | --- |
| Native | Schema 1 tabs and cards, shared ViewRenderer, Designer source, Viewer roles, Rockwell driver, SQLite history and gateway alarms |
| Reused | Typed sim-rockwell trace, packaged Viewer host, local launch and ZIP mechanisms from Mesa |
| Preview | One-second process model, group quality, interval calculations, alarm timers, shift notes and exports |
| Pending | Time synchronization, field accuracy, independent human factors review |

No field control paths. Review evidence follows the test run.

| Review | Local result |
| --- | --- |
| Overview, navigation and keyboard | Chrome 159 checked 12 sections at 1920×1080, 1366×768, 768×1024 and 390×844 with network blocked and keyboard focus visible |
| Coding and hierarchy | Overview and receipt captures show station labels, age, exception text and hatching. Independent grayscale and contrast review pending |
| Units and timing | 605 Python reference frames matched the TypeScript observations, numeric tolerance below 0.005. Generated dictionary separates pressure and differential units |
| Alarm context | S05–S11 tests cover proof delay, tank quality, valve ambiguity, handover, session interruption, completion and conflict |
| Roles and lifecycle | Two real Viewer connections each observed 153 Good, Bad and restored symbols during simulator restart. RCV sequence held at 19 while ORG advanced. No write test or persistence claim |
| Pending | Manual Designer editing, independent operator study, coherent connected interval analytics, measured jitter budget, licensed standard review and extended physical testing |

## Designer verification

The automated PropertyPanel test checked the 153 bindings, schema, unique component IDs, a label edit and JSON round trip, widget import and a missing mapping. The test preserves the full view for deployment. Importing individual widgets generates new IDs. Station-specific tools are edited in Runtime source. Live Designer saves remain untested.

## CompactLogix S01 evidence

Import had zero warnings or errors. The compiled ACD was reopened and exported for comparison. Three DINT reads passed through the Rust driver. A gateway Viewer received 153 unique Good paths with zero non-Good updates. RCV stayed at sequence 19 while ORG and BST reached 29. RCV then reached 40 with both upstream stations. See bench-s01.json. The replay holds synthetic values while the physical connection remains healthy. This short test did not interrupt the cable or establish hydraulic accuracy.
