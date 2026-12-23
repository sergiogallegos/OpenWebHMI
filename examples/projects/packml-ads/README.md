# PackML carton cell · TwinCAT ADS

Track one virtual carton through five stations. Watch the PackML state, station stroke and seal inspection, then compare accepted and rejected totals. The Viewer reads PLC status through the Windows TwinCAT router. No command word, motion output or control button is exposed by the gateway project.

![Carton bench and device feedback](https://openwebhmi.com/screenshots/packml-overview.png)

## Local verification · 2026-12-22

A dedicated TwinCAT Usermode Runtime ran the supplied simulation. XAE built CartonPLC and activated CartonCell on TwinCAT OS (x64) with no field devices. The gateway verified signature 51003, 21 good ADS signals, a changing heartbeat and bench mode. The Viewer displayed four accepted cartons and one reject after five cycles, for an 80% first-pass yield. No physical PLC or production equipment was tested.

![Read-only Viewer connected to the TwinCAT simulation](https://openwebhmi.com/screenshots/packml-bench.png)

The virtual PLC starts in Aborted on this SPT version. Its local sequence issues Clear once after initialization only if no request has been sent, air and stock are healthy and the bench is selected. Later aborts do not trigger this startup clear. The Viewer never sends commands.

## Choose your setup

**Offline browser demo.** Open the extracted ZIP's `index.html` for a single-carton simulation without TwinCAT or a PLC. Its controls affect only the browser model.

**Already running the Carton Cell PLC on an isolated laptop?** Keep that project running. Confirm the simulator's six-part AMS Net ID and port 851. Check that the heartbeat changes. Use the existing console to select the single-carton bench before connecting if needed. Skip the PLC build and go straight to the Viewer instructions. The original project's console retains control, including Reset and Start.

**Starting with the supplied TwinCAT source?** This is a separate educational simulation project. Its PLC sequence automatically resets and starts virtual cartons and selects a missing seal for every fifth carton. The sequence runs independently of the browser. Never connect it to equipment or run another command writer alongside it. Review the setup steps below before activation.

**Just checking the files?** From the extracted kit, use Node 24 to run `node packml_ads.ts --check`. This checks the mapping and source contract offline. It does not compile TwinCAT code or open an ADS session.

## Connect the Viewer

Use a Windows computer with the TwinCAT ADS router and 64-bit TcAdsDll.dll available. Build the matching gateway from an OpenWebHMI checkout with the pinned Rust toolchain. The driver must support indexed DINT notifications.

```powershell
cargo build --locked -p openwebhmi-gateway
```

Keep the entire extracted kit together. From that folder in PowerShell, substitute the actual build directory and enter the **verified local simulation** AMS Net ID. A local router can also reach remote routes. A loopback web URL does not establish PLC isolation.

```powershell
$bin = "C:\path\to\OpenWebHMI\target\debug"
$net = Read-Host "Verified local simulation AMS Net ID"
node packml_ads.ts --bin-dir $bin --ams-net-id $net --isolated --verify
node packml_ads.ts --bin-dir $bin --ams-net-id $net --isolated
```

1. The verification command requires good status values, a supported signature and a changing heartbeat. The interactive command repeats this check and starts the built Viewer. All web listeners bind to disposable loopback ports.
2. Open the printed URL on that computer. Use the temporary **viewer** account and password from the private sign-in file named in the terminal. Do not share the file. Confirm a changing heartbeat, then check the station, stroke and inspection against the PLC watch.
3. Sign out and press Ctrl+C in the launcher terminal. The temporary gateway, user, login file and local journal are removed. This leaves the TwinCAT simulation running. A browser refresh or sign-out has no effect on the PLC.

In a source checkout, after `pnpm install --frozen-lockfile`, invoke `node examples/projects/packml-ads/packml_ads.ts` with the same options from the repository root. The launcher uses Vite there. To host only the extracted browser files against a separately managed local gateway with this project and a Viewer account, run `node serve.ts --port PORT --simulation` using its actual WebSocket port.

![PackML state and carton progress](https://openwebhmi.com/screenshots/packml-sequence.png)

## Prepare the supplied TwinCAT project

The project pins Tc3_PackML_V2 **3.4.2.0** and includes the four persistent SPT event classes required for code generation. The isolated Usermode Runtime accepted both the PLC build and configuration on **TwinCAT OS (x64)**. Verify that the target has its own valid runtime license and the PLC has reached Run before starting the Viewer.

1. On a Windows engineering workstation, install TwinCAT 3 XAE with PLC engineering, the x64 runtime and a valid TC1200 license or trial. Use a dedicated local simulation instance. The source targets the 4026 family and a 10 ms task. Work from a private copy of `TwinCAT`.
2. Obtain [SPT-Libraries at f598024](https://github.com/Beckhoff-USA-Community/SPT-Libraries/tree/f598024bfe1cbbbca808f36958914b8497119191) separately. In XAE, add its **Library Repository** under PLC → Library Repository → Edit Locations. Confirm resolution of SPT Base Types 3.9.0, SPT Event Logger 3.9.0, Tc3_PackML_V2, Tc3_EventLogger and the standard system libraries. These libraries and the TwinCAT runtime are separately installed under their respective licenses.
3. Open `TwinCAT/CartonCell.sln` and match the solution platform to the verified target. The tested Usermode Runtime requires **TwinCAT OS (x64)**. Selecting TwinCAT RT (x64) instead compiled the PLC but failed the configuration check. Resolve every build error before continuing. Review the PLC task, confirm no field devices or I/O mappings, and verify the exact local Usermode Runtime identity independently. The main Windows runtime and a local Usermode Runtime can have different AMS Net IDs.
4. An authorized engineer must first preserve the existing project and restorable boot configuration. Activation replaces the selected runtime configuration and can displace an existing PLC on port 851. Stop if the target, isolation, backup or rollback is uncertain. On the approved local simulator only, activate the configuration and start CartonPLC. Verify `GVL_HMI.Status[0] = 51003`, `Status[20] = 0` and a changing `Status[9]` before launching the Viewer.
5. After testing, stop only the dedicated simulation or have the engineer restore the previous configuration, boot project and operating mode. The Viewer never installs a PLC program, changes a route or controls runtime state.

## Wire contract and attribution

The supplied PLC source adapts Sergio Gallegos's [Carton Cell at 172b616](https://github.com/sergiogallegos/demo-twincat/tree/172b6162049782aee5b095740450cd06c40729bf/plc) under the included [MIT license](TwinCAT/LICENSE). This revision includes the 51003 protocol and initialization fix. The local changes select the single-carton profile and add the automatic demonstration sequence in MAIN. The upstream [ADS contract](https://github.com/sergiogallegos/demo-twincat/blob/172b6162049782aee5b095740450cd06c40729bf/docs/ads.md) also describes a separate continuous production line. This Viewer covers only the bench.

The gateway reads `851:GVL_HMI.Status[n]` as signed DINT values through project `packml-ads`, view `overview`. The older [51002 revision](https://github.com/sergiogallegos/demo-twincat/tree/9e013a764b8052fd188a4779093e48c283ced32e) uses the same first 20 bench words. Its absent word 20 is ignored. The 51003 array has 106 words and additionally requires word 20 to be zero. Individual subscriptions can correspond to adjacent scans. Do not use this display for timing or safety decisions.

| Words | Meaning |
| --- | --- |
| 0–4 | Signature, PackML state, operating profile, station, stroke phase |
| 5–10 | Accepted cartons, air fault, low stock, consumed request, heartbeat, acceptance flag |
| 11–14 | Feed, track, sorter X and signed Y positions in millimetres |
| 15–19 | Inspection result, rejects, missing seal fixture, indexing, bright samples |
| 20 | Continuous line selected on 51003 |

For unavailable readings, check the TwinCAT router, local Net ID, PLC Run state, port, protocol and bench profile. Verify the gateway was built from the matching checkout. Never test connectivity by writing to the request word.

[Give feedback](https://github.com/sergiogallegos/OpenWebHMI/issues/new?template=cell-feedback.yml)
