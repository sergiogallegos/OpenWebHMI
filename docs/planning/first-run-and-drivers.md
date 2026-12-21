# From first simulation to controller feedback

Start with [Automated Cell 1](https://openwebhmi.com/play/). The first evaluation should let a user run a cycle, trigger an alarm, recover and compare inspection results without an account, engineering toolchain or controller. The current browser simulation and offline demo ZIP already cover this path. A packaged gateway remains planned.

## Integration sequence

Treat the order below as the order for demonstrating working gateway connections. The existing five driver crates have different levels of evidence. A simulator test for a driver alone cannot establish that a gateway project selects it.

| Order | Connection | Next evidence |
|---|---|---|
| 1 | Rockwell EtherNet/IP | Complete the [read-only hardware comparison](../rockwell-cell.md) with an authorized test controller. Keep simulated and physical results separate. |
| 2 | OPC UA | Route an existing project through the actual OPC UA driver. Browse, map a node, subscribe, display quality and timestamp, disconnect and recover. Test rejected identities and certificate trust. |
| 3 | Modbus TCP and RTU | Exercise address bases, byte order and timeouts through gateway projects. Record serial and TCP results separately. |
| 4 | MQTT and Sparkplug B | Validate reconnect, session state, retained values and stale data handling with a broker. |
| 5 | Beckhoff ADS | Verify route setup, symbolic mapping and subscription recovery. |
| 6 | Siemens S7 | Separate post-v1 native driver. Establish the tested CPU, firmware and access-mode matrix before listing support. |

**Work that can start without a PLC.** Resolve the driver connection-state contract (BJ) before gateway dispatch (BI). A single bad tag must leave healthy subscriptions intact. Select by driver type, reject unknown configurations and supervise reconnects. Close OPC UA session lifecycle, addressing and security gaps (BP). Keep Rockwell hardware validation first in the commissioning queue. Native S7 and a controller exposing OPC UA are distinct integrations.

## Product decisions

| Priority | Deliverable | Done when |
|---|---|---|
| P1 | Portable first run (EY) | Unpack, start locally, authenticate, open a sample and retain a project across restart without a development toolchain. Package the same build for containers after this path works. |
| P1 | Read-only live binding preview (EZ) | Authors can see value, quality, source and freshness on a draft. Preview credentials cannot issue writes or commands. Loss of connection is explicit. |
| P1 | Text-based agent workflow (DX, DY, DZ, DR, ED) | Preserve stable IDs and readable JSON and TOML. Review diffs in Git. Keep credentials and runtime state outside source. Verify revision, proposal and rollback before extending activation beyond screen text. |
| P1 | Reusable graphics (EU, EV, EF) | Share versioned examples with purpose, compatible bindings, access mode, theme behavior, license and tests. Use the catalog before adding a component. |
| P2 | Broader distribution | Measure package size and runtime cost before splitting driver builds. List compiled capabilities and configured connections separately. Avoid loading arbitrary native code. |

Keep SQLite as the default until workload measurements justify a historian adapter. Keep agent operations in the shared CLI and gateway contracts. A future MCP interface can delegate to these once authorization, review and failure handling have equivalent tests. Keep self-hosted operation free of per-server fees. Training, integration and commissioning assistance are possible services. This plan introduces no pricing or license change.

## Website capture procedure

Use the built /play/ simulation in a clean browser session. Capture Overview at 1440 × 900 for the panel, History at the same size for the laptop and Overview at 390 × 844 with device scale factor 2 for the phone. Save the phone PNG as `apps/website/public/screenshots/automated-cell-1-phone.png`. Keep the offline simulation indicator visible. Run `pnpm --filter @openwebhmi/website build` and check the homepage at widths 390, 768 and 1440. Verify each screen loads, the primary action opens /play/ and the device group stays within the viewport. The frames illustrate browser layouts. They provide no physical hardware qualification.
