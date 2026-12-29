# Luma Batch • local evidence

TRAINING • SYNTHETIC RECORD • NO PRODUCT RELEASE

| Area | Scope |
| --- | --- |
| Native | Schema 1 registered components, editable tabs, Rust OPC UA subscriptions, Viewer, digital alarm and numeric history |
| Extension | Same-origin read-only MES bridge, cursor validation and genealogy inspector. The industrial driver and core tag engine never own business records. |
| Simulated | Credit ledger, empty cartons, preset orders, local SQLite sender and receiver in the supplied fixture |
| Pending | Physical Siemens mapping, external services, independent regulatory qualification and real release workflows |

The supplied self-check passed 12 × 211 frames, 64 types, SQLite replay, two restart cases and REST. An isolated Python 3.12 environment with asyncua 1.1.8 passed namespace resolution, 64 values at three frames and refusal of a client write.

The local B11 check with the actual Rust gateway observed 64 Good Viewer values, a backlog of 94 and execution complete. The separate REST EBR matched the supplied example exactly. Final status had one duplicate receipt, zero outstanding, 118 unique events, 100 serials, 96 accepted, four rejected and pending review. This check uses a temporary SQLite database at 5×. It verifies the combined training path without involving a PLC.

The bridge test rejected unauthorized origins, POST, arbitrary paths, missing and invalid training responses and oversized payloads. After a simulated REST failure a valid response was read again. Vitest checked all 2,532 prefixes and exercised duplicate, conflict, sequence and regression detection.

Independent Chrome 159 offline checks covered 12 pages at four viewport sizes with networking blocked. They exercised the 24 received / 94 pending transition to 118 received / zero pending with review outstanding, rejected serials, lot drilldown, observer restrictions, reload reset and exported EBR equality.

Two simultaneous Chrome Viewer sessions each observed Good OPC UA data, completion, 118 received, zero pending and review outstanding. Blocking the MES record route in one browser removed record availability while OPC UA remained Good. Restoring access recovered the record.

The gateway uses subscription notifications. An atomic equipment snapshot, simultaneous independent OPC UA and REST restart, manual Designer round trip, human factors review and hardware remain unverified. The fixture's SQLite checks are separate from gateway crash recovery. The bridge is a loopback training tool with no production identity boundary.

## Designer verification

The automated PropertyPanel test checked the 64 bindings, schema, unique component IDs, a label edit and JSON round trip, widget import and a missing mapping. The test preserves the full view for deployment. Importing individual widgets generates new IDs. Station-specific tools are edited in Runtime source. Live Designer saves remain untested.

Chrome also verified the 200/409 dispatch preview and hold acknowledgment through navigation and return. Suppressing browser tag updates made native cards lose Good quality while the REST record remained available. This exercises a browser interruption, not an OPC UA transport outage.
