# North Loop cooling plant

**Process SCADA · OPC UA · 13 read-only measurements**

Follow chilled water through a plate heat exchanger to the server racks of a fictional data center. Select a reading to inspect its five-minute trend. The Viewer has no actuator commands.

[Open the browser simulation](https://openwebhmi.com/cooling/) · [Download the North Loop ZIP](https://openwebhmi.com/downloads/cooling-plant.zip) · [Deployment guide](https://openwebhmi.com/demo/#cooling) · [Give feedback](https://github.com/sergiogallegos/OpenWebHMI/issues/new?template=cell-feedback.yml)

| Cooling circuits | Supply temperature |
| --- | --- |
| [![Chiller, heat exchanger, rack loop and pumps](https://openwebhmi.com/screenshots/cooling-plant-overview.png)](https://openwebhmi.com/screenshots/cooling-plant-overview.png) | [![Five-minute TT-201 trend with a dashed high limit at 22 °C](https://openwebhmi.com/screenshots/cooling-plant-trends.png)](https://openwebhmi.com/screenshots/cooling-plant-trends.png) |

**Browser exercise.** Open the simulation above or the ZIP's `index.html`. Select **Simulate high supply**, open **TT-201** in Trends and watch the reading cross 22 °C. Select **Restore cooling** and compare the two transitions in Events.

**Gateway exercise.** The launcher below runs a local OPC UA server that cycles through the incident automatically. The optional `NorthLoop.ACD` and `NorthLoop.L5X` simulate cooling in controller memory. Hardware mode requires an existing, compatible OPC UA server and authorization from the site engineer. **Bench verified.** The downloaded NorthLoop.ACD ran in Remote Run on a CompactLogix 5069-L330ERM/A v37.11 with simulated equipment. The packaged Viewer received 13 good REAL measurements over OPC UA using Basic256Sha256 and SignAndEncrypt. The server reported read-only access for all 13 nodes. The browser and gateway journal both recorded a supply excursion above 22 °C and its recovery.

The browser preview starts with a simulated five-minute history. The connected Viewer collects samples after sign-in. Events lists changes observed in the current browser session. Reloading starts fresh. The gateway journal is separate and the temporary launcher removes it on exit. Export trend data before signing out.

## Run the downloaded kit

Extract the entire archive to a private local directory. Keep the matching `runtime`, `views` and `alarms` folders together with the scripts. Use Node 24 and the gateway and simulator binaries built from the matching OpenWebHMI checkout. The browser bundle is already built. To build the binaries in a checkout with the repository's Rust toolchain, run

```sh
cargo build --locked -p openwebhmi-gateway -p sim-opcua
```

In the extracted directory, replace the example directory with the absolute path to that build's `target/debug`. The first command performs an unattended loopback verification and exits. The second starts an interactive session.

```sh
node cooling_plant.ts --bin-dir "/path/to/target/debug" --check
node cooling_plant.ts --bin-dir "/path/to/target/debug"
```

1. Open the printed local URL in a browser on the same computer. Sign in with the temporary **viewer** credentials from the private file named by the launcher. Never share that file.
2. Confirm **13 / 13 measurements available**. Select an instrument to see its trend. Compare the supply and return temperatures, flow, pump speeds and thermal load.
3. Each simulator minute begins near 18 °C supply. From seconds 18–24 the chilled water warms and the valve opens further. Supply exceeds 22 °C around second 22, stays near 24 °C through second 32 and returns to 18 °C by second 38. The gateway's `plant-supply-high` alarm clears automatically when supply returns to 22 °C or below. Browser observations start when you connect.
4. Sign out and press Ctrl+C in the launcher terminal. This stops its child processes and removes the temporary users, sign-in file and journal. A closed browser alone leaves the session running.

The simulator uses anonymous unencrypted OPC UA on an ephemeral IPv4 loopback port. The template's port zero is a placeholder. The launcher resolves the actual port and namespace before starting the gateway. The Viewer uses local HTTP and WebSocket. Keep these services on loopback.

## Verify source loss and recovery

Run from the repository root with Node 24, Chrome, the workspace dependencies
and the debug gateway and simulator. Set `STATION_CHROME` if Chromium is
installed elsewhere.

```sh
cargo build --locked -p openwebhmi-gateway -p sim-opcua
pnpm --filter @openwebhmi/runtime-web build:cooling
node scripts/cooling_plant.ts --quality
```

The check signs a Viewer into the built dashboard, stops only the loopback
OPC UA simulator and starts it again on the same port. The gateway stays up.
All 13 measurements should become unavailable, including the standby pump.
Its normal **0 rpm** becomes **— rpm** until a fresh reading arrives.
**Events** records supply loss and restoration. The trend leaves a gap
even when the same temperature returns. The Viewer withdraws lost readings
immediately and shows recovered values on the next one-second sample.

The simulator project records `plant/supply` and `plant/pumpB`. The check
compares raw history against live Bad and recovered Good samples and verifies
that a Viewer joining during the interruption receives Bad quality. A Bad
sample retains the most recent live number and source timestamp. Check its
quality before using that number. The 1,000 ms history setting limits the
rate for unchanged quality. Quality changes bypass this limit. The browser
builds its five-minute trend from its own observations and does not backfill
it from the historian.

The launcher removes the temporary database on exit. This check runs only
from the source checkout and cannot be combined with hardware monitoring.
The hardware preparation script still generates its original read-only mapping.

## Optional CompactLogix bench project

**NorthLoop.ACD** targets a 5069-L330ERM v37.11 with a 100 ms periodic task. NorthLoop.L5X is its editable source. Studio 5000 imported and built the source, saved the ACD, then reopened and built the ACD offline. The only configured module is the local controller. Its thirteen REAL measurements use the prefix `NL_` with read-only external and OPC UA access. The simulated supply temperature rises from 18 to 24 °C and returns once per minute. The rack loop has a 6 °C temperature rise, one duty pump and one stopped standby pump. The tank level, power and heat balance are illustrative.

1. Use an authorized, isolated lab controller without field equipment. Verify the exact target and firmware, upload and reopen a backup of the existing project, and record server and port settings separately. A download replaces the current program, including Cell 1. Stop any other bench gateways before a changeover.
2. Compare the project with a trusted source and verify the ACD in Studio 5000 v37. Only the responsible controls engineer should download and put the lab controller in Run. Check that the project is NorthLoop_UA and observe `NL_supply` and `NL_flow` changing in Studio before connecting a client.
3. Configure the OPC UA server separately on the approved interface. The test bench used Dual-IP port A1. The controller also advertised an unsecured endpoint, so keep it on an isolated network even when the Viewer uses encryption. The source leaves server ports unselected. See the [controller configuration manual](https://literature.rockwellautomation.com/idc/groups/literature/documents/um/1756-um023_-en-p.pdf). Confirm the actual endpoint, security policy and certificate identity. Browse the server and confirm all thirteen NodeIds, access levels and types. Keep the controller isolated.
4. Use the preparation and connection commands below with the actual IP, port and namespace. For this project use `--prefix NL_` when the browsed IDs are strings such as `NL_supply`. Compare all values with Studio, confirm a high excursion and return in Events, then stop the launcher. Closing the browser does not stop the PLC. Restore the approved original project and port settings after the trial.

![Connected OPC UA Viewer with 13 available measurements and a high supply reading of 22.2 °C](https://openwebhmi.com/screenshots/cooling-plant-bench.png)

The connected screen shows **OPC UA · Viewer** and **13 / 13 measurements available**. In this bench capture the amber supply indication appears on both the summary and the rack circuit. Open Events to verify the return to range. The simulation creates the incident in the controller, so the Viewer has no fault injection button.

## Match an existing controller

Use Python 3.11+ for offline preparation. The supported hardware profile is one approved private IPv4 endpoint of the form `opc.tcp://ADDRESS:PORT`, a single namespace index and string NodeIds. It requires **Basic256Sha256**, **SignAndEncrypt**, a verified server certificate and anonymous OPC UA session access limited to reading the approved measurements. Gateway Viewer authentication is separate. Confirm that the server grants no write access to the session. The launcher requests a 500 ms sampling interval. Other endpoint paths, numeric NodeIds, mixed namespaces, credentials and different tag conventions need engineering work.

Browse the approved server with the site engineer and verify both AccessLevel and UserAccessLevel, identity, data types, units and scaling. Expose scalar OPC UA Float or Double values in engineering units. Each gateway path is `plant/` plus the exact case-sensitive suffix below. String NodeIds use `ns=N;s=PREFIXsuffix`. The prefix is empty unless specified. For example, namespace 6 and prefix `NorthLoop.` yield `ns=6;s=NorthLoop.supply`.

| Suffix | Instrument | Measurement | Unit | Simulation start |
| --- | --- | --- | --- | ---: |
| supply | TT-201 | Supply temperature | °C | 18 |
| returnTemp | TT-202 | Return temperature | °C | 24 |
| primaryIn | TT-101 | Chilled water inlet | °C | 13 |
| primaryOut | TT-102 | Chilled water outlet | °C | 19 |
| flow | FT-201 | Loop flow | m³/h | 180 |
| pressure | PT-201 | Header pressure | kPa | 255 |
| level | LT-101 | Tank level | % | 68 |
| valve | CV-101 | Valve position feedback | % | 62 |
| pumpA | P-201A | Pump A speed | rpm | 1450 |
| pumpB | P-201B | Pump B speed | rpm | 0 |
| load | Q-201 | Cooling load | kW | 1256 |
| power | PWR-101 | Chiller electrical power | kW | 315 |
| ambient | TT-001 | Outdoor air temperature | °C | 28 |

The controller or its OPC UA server supplies all thirteen measurements, including load and power. The demo uses a nominal water heat balance and illustrative power demand. Its 22 °C threshold is an example. Do not use the dashboard as a protection system or a commissioning reference.

### Stage offline

From the extracted directory choose a new private workspace outside the kit. Replace the example address, port, namespace and prefix with the approved values. Omit `--prefix` for bare names. This step makes no network connections.

```sh
python prepare.py ../north-loop-monitor --controller 192.168.10.10 --port 4840 --namespace 6 --prefix NL_
python prepare.py ../north-loop-monitor --verify
```

Review the printed mapping against the browse results. Preparation refuses an existing workspace. The generated configuration includes an absolute path to a persistent client PKI directory inside that workspace. Prepare a new workspace if you move it or change the mapping.

### Connect only after approval

Confirm the endpoint, read-only permissions, engineering units and acceptable sampling load with the responsible engineer. Run this command only on the authorized isolated network. The launcher verifies the staged project and starts the local gateway and Viewer without starting a simulator.

```sh
node cooling_plant.ts --bin-dir "/path/to/target/debug" --hardware ../north-loop-monitor --isolated
```

On initial certificate rejection, stop the launcher. Inspect `cooling-client-pki/rejected` in the private workspace. Independently confirm the server DER certificate's SHA-256 fingerprint, application URI, validity and endpoint identity with the engineer. After approval move only the verified file into `cooling-client-pki/trusted` without renaming it. Follow site procedures to trust the gateway's client certificate on the server if required. Restart the same command. Leave automatic trust disabled and certificate verification enabled. Investigate any unexpected certificate change.

The launcher waits for thirteen good numeric values before displaying the browser URL. If startup times out, inspect the trust relationship, namespace, access, endpoint and data types. Compare each value and its changes against the approved server before relying on the display. A browser connection alone does not demonstrate current PLC data. The utility has no write test, setpoint control or fault injection in hardware mode. Stop with Ctrl+C. Preserve the private workspace and keys according to site policy.

## From the source checkout

After `pnpm install --frozen-lockfile` and the Rust build above, use `node scripts/cooling_plant.ts --check` or `node scripts/cooling_plant.ts` at the repository root. Interactive source runs use Vite and the same gateway. Run `python scripts/test_cooling_plant.py` for offline configuration and local static host tests. A separately managed gateway can serve this project's `overview` view to a Viewer account. In the extracted kit, run `node serve.ts --port PORT` with its actual loopback WebSocket port. Add `--simulation` when the gateway is using simulated data.
