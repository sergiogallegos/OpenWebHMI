# From first simulation to controller feedback

Start with [Automated Cell 1](https://openwebhmi.com/play/). The first evaluation should let a user run a cycle, trigger an alarm, recover and compare inspection results without an account, engineering toolchain or controller. The current browser simulation and offline demo ZIP already cover this path. A packaged gateway remains planned.

## Integration sequence

Treat the order below as the order for demonstrating working gateway connections. The existing five driver crates have different levels of evidence. A simulator test for a driver alone cannot establish that a gateway project selects it.

| Order | Connection | Next evidence |
|---|---|---|
| 1 | Rockwell EtherNet/IP | [Functional bench demo passed](../../examples/projects/cell1/README.md#physical-bench-results) on a 5069-L330ERM/A, firmware 37.11. Power cycle, interruption during a command and 24-hour endurance are deferred. |
| 2 | OPC UA | Local simulator routing, restart recovery and signed, encrypted reads tested. Physical [Cell 1](../../examples/projects/cell1-opcua/README.md) passed 53 read-only signals, six Viewer pages and two simulated fault recoveries. Physical cable recovery passed. Verify authenticated identities, certificate renewal on hardware and endurance. |
| 3 | Modbus TCP and RTU | [Cell 1 TCP](../../examples/projects/cell1-modbus/README.md) passed 53 read-only signals and both word orders on loopback and a 5069-L330ERM/A with server AOI v2.04. The revised bench project passed three physical cable tests. Serial RTU, hardware writes and endurance remain untested. |
| 4 | MQTT and Sparkplug B | Validate reconnect, session state, retained values and stale data handling with a broker. |
| 5 | Beckhoff ADS | Verify route setup, symbolic mapping and subscription recovery. |
| 6 | Siemens S7 | Separate post-v1 native driver. Establish the tested CPU, firmware and access-mode matrix before listing support. |

**Work that can start without a PLC.** [Driver health and routing](../gateway-drivers.md) are submitted for review (BJ, BI). OPC UA trust and subscription tests cover a local server (BP). The hardware demo used the controller's native server with anonymous PLC identity and an encrypted channel. Gateway timestamps use local time. After clock correction, PLC source times were about 1.15 seconds behind laptop UTC. Keep the EtherNet/IP release gates open. Native S7 and a controller exposing OPC UA are distinct integrations.

## Product decisions

| Priority | Deliverable | Done when |
|---|---|---|
| P1 | Portable first run (EY) | Unpack, start locally, authenticate, open a sample and retain a project across restart without a development toolchain. Package the same build for containers after this path works. |
| P1 | Read-only live binding preview (EZ) | Authors can see value, quality, source and freshness on a draft. Preview credentials cannot issue writes or commands. Loss of connection is explicit. |
| P0 | Source and CLI (DX, DY, DZ) | Preserve stable IDs and readable JSON and TOML. Reproduce an agent edit in a code editor, validate offline and retain both conflicting revisions. |
| P1 | Deployment and maintenance (DR, ED, CJ, FA) | Verify target, revision, proposal and rollback before extending activation beyond screen text. Reproduce a fault from read-only diagnostics. |
| P0 | Reusable graphics (EU, EV, EF) | Share versioned examples with purpose, compatible bindings, access mode, theme behavior, license and tests. Use the catalog before adding a component. |
| P2 | Broader distribution | Measure package size and runtime cost before splitting driver builds. List compiled capabilities and configured connections separately. Avoid loading arbitrary native code. |

Keep SQLite as the default until workload measurements justify a historian adapter. Keep agent operations in the shared CLI and gateway contracts. A future MCP interface can delegate to these once authorization, review and failure handling have equivalent tests. Keep self-hosted operation free of per-server fees. Training, integration and commissioning assistance are possible services. This plan introduces no pricing or license change.

## Website capture procedure

Use the built /play/ simulation in a clean browser session. Capture Overview at 1440 × 900 for the panel, History at the same size for the laptop and Overview at 390 × 844 with device scale factor 2 for the phone. Save the phone PNG as `apps/website/public/screenshots/automated-cell-1-phone.png`. Keep the offline simulation indicator visible. Run `pnpm --filter @openwebhmi/website build` and check the homepage at widths 390, 768 and 1440. Verify each screen loads, the primary action opens /play/ and the device group stays within the viewport. The frames illustrate browser layouts. They provide no physical hardware qualification.
