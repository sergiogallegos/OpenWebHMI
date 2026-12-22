# Cell 1 / Station 01

**Machine HMI · Rockwell EtherNet/IP · 67 signals**

Follow one part through a six-step assembly station. The gateway project pairs with `Cell1_Station.ACD` and its editable source, `Cell1_Station.L5X`.

[Download the Cell 1 ZIP](https://openwebhmi.com/OpenWebHMI-demo.zip) · [Deployment guide](https://openwebhmi.com/demo/#cell) · [Source setup and agent prompt](AGENTS.md) · [Give feedback](https://github.com/sergiogallegos/OpenWebHMI/issues/new?template=cell-feedback.yml)

![Station 01 gateway overview showing step 04, assembled parts, device feedback and machine controls](https://openwebhmi.com/screenshots/station-compact.png)

**To see this screen**, follow `DEPLOY.md` at the root of the extracted ZIP and sign in as Viewer. The local simulator holds step 04, Tighten fastener. Open Production to compare the saved part with the last inspection.

**To try Manual tools without a gateway**, [open the browser simulation](https://openwebhmi.com/play/) or open the ZIP's top-level `index.html`. This separate four-stage inspection example lets you stop the cell, select Manual and close the simulated clamp.

## Check the connection locally

From the OpenWebHMI source root with Node 24 and the repository Rust toolchain, run

```sh
cargo build --locked -p openwebhmi-gateway -p sim-rockwell
node scripts/verify_rockwell_cell.ts --station
```

The verifier uses temporary loopback ports, subscribes to all 67 signals, stops the simulator and verifies lost quality and recovery after restart. The included Sim.toml holds step 04 in Auto. It cannot execute ladder or structured text. Device controls stay disabled in this snapshot.

The project ID is `cell1-station`, the view is `machine` and the connection defaults to loopback. Keep the supplied project, view and command policy together. The gateway must explicitly load commands.json with `--machine-commands` for Operator commands. Use Viewer to inspect values first.

## Production records

Follow AGENTS.md to install the recorder dependency and launch the local runtime. The **Production** screen adds a runtime page to the seven configured station pages. It shows live totals alongside saved parts. The launcher creates a separate SQLite recording for each session. Use the CSV and PDF controls to export it. A counter reset requires a new recording.

## Controller simulation

Find Cell1_Station.ACD and its L5X source here in the ZIP or under `examples/projects/cell1/controller/` in source. Both belong to this 67-signal variant. Keep the original 59-signal bench kit separate. Studio 5000 v37, target 5069-L330ERM. The isolated 5069-L330ERM/A v37.11 bench returned 67 good signals before and after a local client reconnect. With no field equipment attached, the gateway rejected clamp in Auto, confirmed Reset, Manual, robot, clamp, servo, vision, Single cycle, Auto, Start and Stop. The manual cycle advanced the count once. This check covered simulated devices only. It did not qualify field timing, network outages or machine safety.

The controller starts stopped in Auto. Start requests a repeating sequence. Follow Sequence through robot pick, fixture clamp, servo press, fastening, vision and sorting. Check the count and part ID after ejection.

Stop and select Manual. Open Manual tools. The robot, clamp and servo requests toggle simulated feedback. Vision shows a pass for two seconds. Single cycle runs one part. Auto, a fault or a single cycle clears manual device overrides. Cell_autoAllowed means stopped in Manual with no fault. The controller also rejects device requests during competing cycle or mode commands.

A jam (101) or low air (202) latches a fault. Clear the cause, Reset and issue a separate Start in Auto. Acknowledging a message alone does not restart the cycle.

These signals model devices in memory. Do not map them to physical outputs. A download replaces the controller project. Reserve any future hardware trial for an authorized, isolated, backed-up lab controller with no field equipment attached. Never download to a production machine.
