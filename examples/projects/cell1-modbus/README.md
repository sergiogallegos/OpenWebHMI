# Cell 1 Assembly · Modbus TCP

**The laptop simulator runs today. The PLC file is an offline register map only.** The controller project has no Modbus listener. Do not replace a working PLC program with this file to test connectivity. No vendor AOI is bundled.

The six-page Viewer follows an automatically cycling assembly station. A part takes six seconds. Every tenth part is rejected. Every twelfth part triggers a simulated jam (101) or low air (202). The cause clears after about five seconds and the cycle resumes after ten. Counters can update between requests.

## Try it on loopback

Use the pinned Rust and Node toolchains, pnpm and four local PowerShell terminals. From the checkout root, install dependencies and start the simulator.

```powershell
pnpm install --frozen-lockfile
cargo build --locked -p openwebhmi-gateway -p sim-modbus
target/debug/sim-modbus.exe --assembly --bind 127.0.0.1:5502
```

In the second terminal create a private workspace. The project name must match the folder. Only the gateway configuration and view are needed.

Provision `OPENWEBHMI_AUDIT_HMAC_KEY` in the gateway terminal from a private secret store. Use a separate random 64-character hexadecimal key and keep it for every restart of this database.

```powershell
$ErrorActionPreference = 'Stop'
$gateway = (Resolve-Path target/debug/openwebhmi-gateway.exe).Path
$work = Join-Path $HOME 'Cell1-Modbus-Bench'
New-Item -ItemType Directory -Path $work
$project = New-Item -ItemType Directory -Path "$work/projects/cell1-modbus" -Force
Copy-Item examples/projects/cell1-modbus/project.toml $project.FullName
Copy-Item examples/projects/cell1-modbus/views $project.FullName -Recurse
$env:OPENWEBHMI_JWT_SECRET = node -p "require('node:crypto').randomBytes(32).toString('hex')"
Set-Location $work
& $gateway --bind 127.0.0.1:8080 --data-dir . --project projects/cell1-modbus/project.toml
```

In terminal three start `pnpm --dir apps/designer exec vite --host 127.0.0.1`. Open the printed URL. Set Gateway URL to `ws://127.0.0.1:8080`, Project ID to `cell1-modbus` and sign in as admin using the first-run password from the private gateway terminal. Under Users create a user with only Viewer selected. Save the user.

In terminal four, run the following.

```powershell
$env:VITE_GATEWAY_URL = "ws://127.0.0.1:8080"
pnpm --dir apps/runtime-web exec vite --host 127.0.0.1
```

Append `/?project=cell1-modbus&view=machine` to the runtime URL. Sign in as Viewer. Look for an advancing tick under Diagnostics, new part IDs in Overview, changing OEE and good quality under I/O. Stop only the simulator to check unavailable quality. Restart it on the same port and verify the same Viewer resumes. A simulator restart resets the counters. Stop all processes with Ctrl+C after logout.

## Address contract

Use unit ID 1. The [CSV](registers.csv) gives zero-based wire offsets. In tools that display one-based references, discrete offset 0 may appear as 10001 and input offset 0 as 30001. Never paste those display numbers into the zero-based project. The [project](project.toml) requests only FC02 and FC04. The driver groups adjacent requests.

| Area and offsets | Logix source | Format |
| --- | --- | --- |
| Discrete inputs 0–24 | MB_Discrete[0] bits 0–24 | 25 booleans |
| Input registers 0–23 | MB_Input[0] through [23] | 12 signed 32-bit counters and states, high word first |
| Input registers 24–39 | MB_Input[24] through [39] | 8 IEEE 754 single precision values, high word first |
| Input registers 40–119 | MB_Input[40] through [119] | 8 ASCII strings, high byte first with zero padding |
| Input registers 120–123 | MB_Input[120] through [123] | Additional diagnostic constants outside the 53 HMI signals |

Check `1/input/120:2:f32` and `1/input/122:2:f32_le`. Both should return **12.5**. Raw words should be 4148 0000 0000 4148 in hex. A mismatch suggests an address-base, byte-order or word-order issue. Also check the ideal cycle at offset 38 is 5.0 and the mode at 116 is Auto.

## Validation record · 2026-12-21

A three-minute laptop run returned good quality for 53 gateway signals. It included the six steps, passing and rejected parts, alarms 101 and 202, and automatic recovery. Chrome opened all six pages and logged out. A separate continuous Viewer subscription went from all good to all unavailable and back to all good on three simulator process restarts. The driver's loopback tests also read both 12.5 constants, rejected an out-of-range register and confirmed rejection of a coil write on the simulator only.

Studio 5000 built the map-only ACD, reopened and rebuilt it, and exported matching Structured Text. A separate private ACD with the Rockwell v2.04 server ran on an isolated 5069-L330ERM/A, firmware 37.11, after upload and verification of the prior OPC UA project. Only station logic was simulated. The gateway read the physical controller on A1 using unit 1, FC02 and FC04. Chrome exercised all six Viewer pages and logout.

During a 180 s physical run the Viewer received good quality for all 53 signals. The count advanced from 6 to 33 parts, ending at 30 good and 3 rejected. All six steps appeared, both simulated faults (101 and 202) cleared and production resumed.

A separate read-only client checked the 53 CSV mappings against Logix tag reads immediately before and after the Modbus requests. Strings and bits matched an endpoint sample. Numeric values were equal or within the observed interval. All 53 checks passed during normal cycling and again during simulated fault 202. This comparison accommodates changing values across scans. Both diagnostic floats decoded to 12.5, the ideal cycle was 5.0 and the mode was Auto.

After a secondary test client disconnected, the AOI reported `Sts_LastError = -4` (socket read message error) with `Sts_Faulted = false`. The gateway continued receiving data. Check active connection count, live quality and a moving heartbeat alongside the stored code. No Modbus writes, power cycle, endurance run or serial RTU trial were performed on hardware.

**First A1 cable test failed on the initial private build.** All 53 signals went unavailable 2.06 s after the last fresh heartbeat. After reconnect, the controller stayed in Remote Run with an advancing heartbeat over EtherNet/IP. Both the gateway and an independent TCP client saw connection refused on port 502. The AOI reported waiting with zero active clients. This failure is separate from the passing simulator restart tests.

The second private build added a bounded restart in the 100 ms station task. After at least one active client, count consecutive scans with zero active connections. Clear the enable bit after 150 scans, wait for `Sts_EN` to clear, then re-enable. Retry after another 300 and 450 offline scans at most. A successful connection resets the attempt counter. A newly started server without a first client stays enabled.

**Dedicated bench only.** Disabling this AOI can invoke Delete All Sockets on the controller. Other socket applications could lose their connections. Do not use this recovery pattern on shared equipment. The controller program and counts were reset for the revised download. The existing gateway and Viewer reconnected without a restart. That download is excluded from cable recovery results.

### Revised A1 cable tests

All three trials passed on the same Viewer connection with PLC power maintained. Times are UTC on 2026-12-21. Detection measures from the last gateway heartbeat timestamp until all signals were unavailable. The unavailable interval includes the unplugged time, link negotiation, server restart and gateway retries. The exact physical reconnection instant was not instrumented.

| Trial | Last good sample | All unavailable | All 53 good | Detection | Unavailable | Heartbeat | Parts |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 23:50:34.442 | 23:50:36.537 | 23:51:15.843 | 2.096 s | 39.306 s | 627 to 1041 | 10 to 15 |
| 2 | 23:51:38.342 | 23:51:40.439 | 23:52:30.983 | 2.097 s | 50.544 s | 1266 to 1792 | 19 to 26 |
| 3 | 23:52:52.241 | 23:52:54.402 | 23:53:34.102 | 2.164 s | 39.700 s | 2005 to 2423 | 30 to 36 |

The server restart counter reached three, with one active client and no active fault after recovery. A final independent check passed all 53 mappings and both diagnostic floats. Keep the server and recovery logic in a private engineering copy. The public ACD only generates the register image.

## 5069-L330ERM/A hardware handoff

1. Review [Cell1_Modbus_Map.L5X](Cell1_Modbus_Map.L5X) and a private copy of [Cell1_Modbus_Map.ACD](Cell1_Modbus_Map.ACD) in Studio 5000 v37. The offline project is Cell1_Assembly_MB, firmware 37.11, with one 100 ms simulation task, disabled output updates and no field modules. Its map-only ACD SHA-256 is `ad53f66c5a846b4f2a9b62c84332a516458dde331a3648b76bdfc3ef3d5d621a`.
2. Obtain the **server** instructions from [Rockwell sample 101037](https://www.rockwellautomation.com/en-us/search.html?keyword=modbus+aoi&tab=downloads). Review the current sample documentation, license and [PN1619](https://www.rockwellautomation.com/en-gb/trust-center/security-advisories/advisory.PN1619.html). Use version 2.04.00 or later. The [socket interface guide](https://literature.rockwellautomation.com/idc/groups/literature/documents/at/enet-at002_-en-p.pdf#page=7) covers the controller family. OpenWebHMI is the TCP client.
3. In a private copy, follow the vendor manual for your version. The v2.04 bench build used these settings.
   - Add a 20 ms periodic task at priority 12 with output updates disabled. Schedule a dedicated ladder program and use **Import Rungs** with `raC_Opr_NetModbusTCPServer_Rung.L5X`. Check all seven MESSAGE configurations against the source.
   - On the station's first scan keep `Server_01_EN` false. Set `Server_01_Parameters.LocalSlot` to 0, `LocalAddress` to the controller's A1 IPv4 string and `LocalPort` to 502. Enable the server on subsequent scans.
   - At the end of the station routine use `CPS(MB_Input[0],Server_01_Data.InpRegisters_3xxx[0],124);`. Assign each bit of `MB_Discrete[0]` from 0 through 24 to the same index in `Server_01_Data.DiscInputs_1xxx`. Read the 120 station registers separately from the four diagnostic words. The v2.04 server allows up to 120 registers per request.
   - Keep coils and holding registers completely separate from the station. The server accepts network writes to those arrays even when the HMI uses only reads. Restrict the bench to the test laptop. Review exposed services, build, reopen and verify the private copy offline.
4. Only with approval, verify the isolated bench identity, no connected equipment, and a reopened backup of the running project. Record the original controller mode and network settings separately. Stop other test gateways before a download. A download replaces the program. Have the engineer confirm the final server project in Run and its listener on A1.
5. Stop the laptop simulator. In the private project copy set host to the approved A1 IP and port to the verified listener (typically 502). Restart the gateway. Confirm good quality for all 53 tags and compare values against Studio at steady steps and both faults. Verify the diagnostic words and text. Do not issue writes.
6. With permission, interrupt only the isolated A1 cable while keeping PLC power on. Require unavailable quality and automatic recovery on the same Viewer, advancing heartbeat and retained part counts. Record last fresh, first unavailable and all-good times over three trials. Restart, endurance and serial RTU are separate tests. Restore the original program and network configuration with the engineer when requested.

For automated checks see the [driver recovery guide](../../../docs/gateway-drivers.md#reproduce-modbus-tcp-recovery). A gateway talking to the laptop simulator proves the TCP path locally. Hardware acceptance requires the PLC itself to serve the requests.
