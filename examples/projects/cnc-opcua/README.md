# Orbit 03 · Three-axis virtual mill

Open the extracted `index.html` to try the simulation without a controller. In a checkout, run `pnpm --dir apps/runtime-web exec vite --host 127.0.0.1` and open `/cnc.html`. The silver console starts mid-cut. Blue marks the active program block and selected keys. The status strip identifies a running pass, a hold or a fault. All controls in this preview act locally. The connected Viewer has no motion controls.

## Try a part in the simulator

1. Press **Feed Hold** during N30. Compare the highlighted line with the tool position in TOP and ISO. At default settings the distance from X55 Y40 should be 25 mm. Hold freezes motion while the spindle setpoint remains active.
2. Select **Single block**, then **Cycle Start**. At the N40 boundary the tool has returned to X80 Y40. Step through retract and spin down. Parts increments only when the cycle wraps. Turn off Single block and enable Part stop to hold after each part.
3. **Reset** returns to AUTO at the beginning of the profile. Under **Setup**, change the radius or depth. Try **Dry run** for Z+1 clearance with no new part. Feed override scales the plunge, circular pass and retract. Cycle phase shows progress through the nominal 20 seconds.
4. Changing mode resets the virtual cycle. In **JOG**, choose an increment and tap X+, Y− or Z+. **Home** returns to the programmed start. In **MDI**, type one absolute virtual move such as `G00 X50` and press Enter. Try M03, M04, M05, M08 or M09. An invalid block or travel limit stops manual input until Reset. The NC listing is illustrative. There is no general G-code parser or collision model.

![Enter a single virtual move on the MDI keypad](https://openwebhmi.com/screenshots/cnc-mdi.png)

## Make the display your own

Trace X from the read-only symbol in `PLC_PRG.st` to the address in `project.toml`, then the `mill/Xmm` binding in `views/overview.json`. This JSON is the gateway view for access and tag bindings. Find the matching panel source in `source/apps/runtime-web/src/cnc/` in the extracted kit or `apps/runtime-web/src/cnc/` in the checkout. The silver surfaces, selection states and key colors are defined in `orbit.css`. The Viewer in main.tsx subscribes through GatewayClient. motion.ts rejects invalid frames, Console.tsx displays them and Mill.tsx projects millimeters onto the stock. controller.ts handles browser interactions only.

For a first exercise add a radius readout using `Math.hypot(frame.Xmm - 55, frame.Ymm - 40)`. Show a dash for missing data. Verify all four quadrants in motion.test.ts, then run `pnpm --dir apps/runtime-web exec vitest run src/cnc` and `pnpm --dir apps/runtime-web build:cnc`. After building the website demos, run `node scripts/check_orbit_light.ts` with Chrome installed to verify the offline preview at six screen widths and refresh the two simulator screenshots. A derived display value needs no new PLC tag. If changing the underlying profile, update the PLC, preview, independent simulator, program labels, limits and tests together.

## Build the CODESYS application

![Circular cut in the offline mill](https://openwebhmi.com/screenshots/cnc-orbit.png)

Run from this directory in PowerShell with CODESYS V3.5 SP22 Patch 6, ScriptEngine and Control Win V3 x64 device 3.5.22.60 installed. Choose a fresh output file. The script uses the local Standard template and creates the OPC UA symbol configuration offline.

```powershell
$env:ORBIT_SOURCE = $PWD.Path
$env:ORBIT_IDE = 'C:\Program Files\CODESYS 3.5.22.60\CODESYS'
$env:ORBIT_OUTPUT = Join-Path $env:TEMP 'Orbit.project'
& "$env:ORBIT_IDE\Common\CODESYS.exe" '--profile=CODESYS V3.5 SP22 Patch 6' --noUI "--runscript=$env:ORBIT_SOURCE\build_project.py" | Out-Host
Test-Path $env:ORBIT_OUTPUT
```

Inspect PLC_PRG, the cyclic task and Symbols in the saved project. Only the seven listed variables should be published read-only. The Structured Text calculates a tool center and spindle speed from elapsed time. It uses no fieldbus, G-code interpreter, servo drive, physical I/O or SoftMotion license. Do not use this simulation to drive a machine.

| Block | Time | Expected |
|---|---|---|
| N10 | 0–2 s | Spin up to 6,000 rpm at X80 Y40 Z5 |
| N20 | 2–4 s | Plunge to Z−2 mm |
| N30 | 4–16 s | Counterclockwise circle, radius 25 mm, center X55 Y40 |
| N40 | 16–18 s | Retract to Z5 |
| N50 | 18–20 s | Spin down, increment Parts once and repeat |

### First Control Win login

Open the saved project, double-click the Control Win device and select the local gateway and verified local target under Communication Settings. Select Application and use Online → Login. If prompted to provision the first administrator, store the new credentials privately. Download only to the empty isolated runtime. Press F5 and open PLC_PRG to check PhaseMs and Parts.

If discovery lists only None, check **View → Security Screen → Devices → OPC UA Server**. For a new isolated installation with no certificate, follow the [CODESYS certificate guide](https://content.helpme-codesys.com/en/CODESYS%20Communication/_comm_configuration_of_opcua_certificates.html) and restart the isolated runtime. Rediscover endpoints before configuring the gateway. If localhost resolves to IPv6 but the server listens only on IPv4, check the advertised IPv4 endpoint and certificate identity. A successful IDE login does not establish OPC UA access.

### Commission the local connection

1. In the Control Win device editor open **Users and Groups** and synchronize. In the upper Users panel select **Add** and create a separate device user such as OrbitViewer in the **Watch** group. Check Access Rights and Symbol Rights for read access to the seven demo symbols. Changes in synchronized mode apply immediately. Keep the engineering administrator separate.
2. Use the server's advertised DNS name from its certificate in your private project. If Control Win is on the same PC as the gateway and accepts IPv4 only, add `connect_via_loopback = true` in `[drivers.config]`. This keeps the DNS identity while directing discovery and OPC UA traffic through 127.0.0.1.
3. Start the gateway with a dedicated private PKI folder to generate its client certificate. Stop it while verifying trust. Compare the server certificate against **Security Screen → Devices → OPC UA Server**. Check thumbprint, name, application URI and dates. Move only the verified server certificate from the client's rejected folder to trusted, retaining the name. If it is absent, obtain it from the device administrator.
4. On the device, refresh **Security Screen → Devices → Certificates → Quarantined**. Compare the client certificate with the gateway's `orbit-client-pki/own/cert.der`. Double-click to see Details. After independent verification drag only the matching public certificate into **Trusted** on this isolated controller. Keep private keys on their own machines. See the [CODESYS device certificate stores](https://content.helpme-codesys.com/en/CODESYS%20Security%20Agent/_csa_dlg_security_screen_devices.html).
5. For a username endpoint, set `auth = { mode = "username", username = "OrbitViewer", password = "<private device password>" }` in the private `[drivers.config]` only. Restrict access to the file and exclude it from source control and downloads. The browser signs in separately with a gateway Viewer account. Remove test permissions and stop the isolated runtime when done.

## Test the OPC UA path without Control Win

In the source checkout, run `cargo run --locked -p sim-opcua -- --orbit --bind 127.0.0.1:0`. Keep the process running and note the printed endpoint and namespace index. This independent Rust simulation exercises the gateway and does not execute Structured Text.

Create a fresh private copy of this project under `projects/cnc-opcua`. **Only for this loopback simulator**, set its endpoint to the printed URL and both policy and mode to `None`. Use the printed namespace and the exact variable names as string identifiers. For example, namespace 2 uses `ns=2;s=Xmm`, `ns=2;s=Ymm`, `ns=2;s=Zmm`, `ns=2;s=Rpm`, `ns=2;s=Block`, `ns=2;s=PhaseMs` and `ns=2;s=Parts`. Follow steps 4–5 below with the simulator as the data source. Never reuse this private configuration for Control Win.

## Connect the read-only Viewer

1. Use a dedicated, isolated Control Win x64 instance with no field equipment. Confirm the target identity, backup and restore procedure before an authorized download. Start the virtual application and verify the cycle in the IDE. A browser preview alone does not exercise OPC UA.
2. Browse the local OPC UA endpoint with an authorized client. In a private copy of `project.toml`, replace the example endpoint and NodeIds with actual values for Xmm, Ymm, Zmm (LREAL) and Rpm, Block, PhaseMs, Parts (DINT). Namespace indexes and device names vary. Keep the matching view beside the project in `projects/cnc-opcua/views/overview.json`.
3. Verify the server certificate, endpoint hostname and application URI. Configure mutual trust and a read-only session for Basic256Sha256 with SignAndEncrypt. Follow the [gateway driver guide](https://github.com/sergiogallegos/OpenWebHMI/blob/main/docs/gateway-drivers.md). Keep credentials and PKI outside the kit. The sample contains no credentials. Do not weaken the server policy to make the demo connect.
4. With a private JWT secret, separate persistent `OPENWEBHMI_AUDIT_HMAC_KEY` (at least 32 random bytes) and Viewer account configured, run `openwebhmi-gateway --bind 127.0.0.1:8080 --project projects/cnc-opcua/project.toml` from the private workspace. Serve the extracted Viewer with `python -m http.server --bind 127.0.0.1 --directory runtime 0` from the kit folder. Open the printed loopback URL. In a checkout use `/cnc.html?source=gateway` on the Vite server.
5. Compare the seven readings with CODESYS. At 7 s expect X55 Y65 Z−2. Check Parts after a full cycle. Stop only the isolated application and verify the Viewer hides readings once PhaseMs stops advancing for two seconds. Recheck the source before restarting. Record observed results separately from offline tests.

The connected display uses measured coordinates and estimates feed and the highlighted arc from cycle time. Adjacent subscriptions can represent different scans.

## Local verification · 2026-12-22

CODESYS Control Win V3 x64 3.5.22.60 ran the virtual program on an isolated Windows laptop. The OpenWebHMI driver authenticated with a Watch user over Basic256Sha256 and SignAndEncrypt after mutual certificate verification. All seven sample NodeIds matched this instance. The driver observed Parts advance from 33 to 34. The gateway Viewer showed N30 at X53.979 Y64.979 Z−2.000, 6,000 rpm and 34 completed parts. This test used no servos, physical I/O or PLC writes. The loss-of-source check used the independent OPC UA simulator.

The Control Win capture below shows the earlier dark panel. The silver panel shares the same read-only mapping.

![OpenWebHMI Viewer during the Control Win test](https://openwebhmi.com/screenshots/cnc-codesys.png)

[Report a problem](https://github.com/sergiogallegos/OpenWebHMI/issues/new?template=cell-feedback.yml)
