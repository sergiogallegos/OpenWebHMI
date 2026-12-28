# Cell 1 Assembly · EtherNet/IP

**Hardware tested** on a CompactLogix 5069-L330ERM/A with firmware 37.11. The gateway uses `rust-ethernet-ip` 1.2.1. This is the 59-signal version with six Operator requests. Start with the [loopback guide](#quick-start-from-the-zip-or-a-checkout) and use the matching controller program only on an approved isolated bench.

[Cell1.ACD](Cell1.ACD) and [Cell1.L5X](Cell1.L5X) contain the same fictional `Cell1_Assembly` project for a 5069-L330ERM, revision 37.11. The Studio 5000 v37 build passed offline. The PLC task runs every 100 ms and simulates the station internally. The project has no field modules, motion or output commands. It starts stopped in Auto.

![Operator preview with a static simulator snapshot of the tightening step](assembly-preview.png)

## What has been tested

| Environment on 2026-12-21 | Evidence |
| --- | --- |
| Physical 5069-L330ERM/A, firmware 37.11 | The earlier `OWHMI_Cell` program and [18-tag read-only monitor](../../../docs/rockwell-cell.md#bench-evidence) ran through Running → Faulted → Stopped → Running. All 18 signals reported good quality, including both inspection results. [Chrome capture](bench-18.png) shows 381 inspected, 343 accepted and 38 rejected. |
| New 59-tag station, offline | Studio compiled the project and rebuilt a reopened ACD copy. Its exported tags, external access, 23 text constants and Structured Text matched the L5X. A translated scan model exercised both modes, stop priority, six steps, 24 parts, both faults, reset, OEE and shift rollover. This model does not establish PLC execution timing. |
| OpenWebHMI with sim-rockwell | Chrome exercised both roles and logout. Six named actions wrote the expected request bits in a separate permissive test fixture. All 59 tags went good → bad → good through three simulator restarts without reopening the view. |
| Physical Cell1_Assembly | All 59 signals, six named commands, Viewer and Operator sessions and three Ethernet disconnects passed on a 5069-L330ERM/A running firmware 37.11. See [hardware results](#physical-bench-results) and the [live operator screen](bench-59.png). |
| Still open | Controller restart, endurance, disconnect during an in-flight command and distribution review. |

## Physical bench results

**Functional demo acceptance passed** with OpenWebHMI's Rockwell driver and `rust-ethernet-ip` 1.2.1 on the 5069-L330ERM/A running 37.11. This result applies to the isolated controller simulation. Controller restart, loss during a pending request, the 24-hour continuous hardware gate and site commissioning are outside this result.

On December 21, 2026, the isolated controller ran the simulated assembly sequence without field equipment. The uploaded backup of the previous program was reopened before replacement. The downloaded ACD had SHA-256 `86e54a935813c673e7a9fb8f8317198774c5dcc85b19384c48064bb89f20f2a5`. The gateway polled at 500 ms with four operations per packet.

Chrome showed disabled Viewer controls and an enabled Operator Stop while running. Both users logged out. A separate Operator WebSocket client sent the six named actions through the gateway. Viewer feedback confirmed Manual, one six-step cycle, Auto, Start, Stop and Reset. A mid-cycle Stop preserved the completed count. Part 10 showed 8.2 N·m and was rejected. At part 12, alarm 101 latched until reset. The reset left the station stopped with 11 good and one rejected. OEE was 46.49% at the fault and continued falling during downtime.

The same Viewer subscription observed all three physical Ethernet pulls with the controller powered and the simulated station stopped. All 59 values became unavailable and recovered without restarting the gateway or refreshing the view. The PLC tick advanced, counts stayed at 12 and no request bit was set on return. No command was issued while disconnected.

| Pull | Last good to unavailable | Unavailable to all good | First successful ping to all good | PLC ticks before → after |
| --- | ---: | ---: | ---: | ---: |
| 1 | 10.53 s | 273.46 s | Unmeasured | 2457 → 5297 |
| 2 | 10.51 s | 26.47 s | 3.35 s | 5763 → 6133 |
| 3 | 10.51 s | 39.35 s | 5.25 s | 6448 → 6947 |

These are laptop observation intervals. The unavailable interval includes time unplugged. Continuous ping sampling began on pull 2. The first ping timeout preceded unavailable quality by 9.38 s and 8.89 s respectively. The last displayed sample can therefore look current for about ten seconds after a link failure. Gateway connectivity alone cannot establish PLC freshness.

After pull 3 a new Start command ran the station to 24 completed parts, 22 good and two rejected. Alarm 202 latched with simulated air at 3.1 bar. At 6.2 bar the cause cleared, the fault remained latched and the reset permissive returned. An explicit Reset cleared the alarm and left the station stopped in Auto.

## Quick start from the ZIP or a checkout

The ZIP's top-level `index.html` runs the offline rotor inspection demo. This folder is a separate assembly station. It uses the local Rust gateway and the browser runtime. Studio 5000 is only needed for the hardware path. For an agent, open this folder and give it the prompt in [AGENTS.md](AGENTS.md).

Use the matching [OpenWebHMI checkout](https://github.com/sergiogallegos/OpenWebHMI), pinned Rust and Node toolchains, pnpm and Python 3.11+. From the **checkout root** run the following. For an extracted kit replace `examples/projects/cell1/start.ts` with the quoted absolute path to `rockwell/start.ts`. Review the scripts and verify the kit's SHA256SUMS against the source before use.

```sh
pnpm install --frozen-lockfile
cargo build --locked -p openwebhmi-gateway -p sim-rockwell
node examples/projects/cell1/start.ts --check
node examples/projects/cell1/start.ts
```

The check reads 59 signals and checks the local runtime response. The second command starts a temporary Viewer session using a **static** step 4 fixture. Open the printed URL and read the temporary sign-in file locally. Counts stay fixed here. Ctrl+C ends this session. Keep the terminal private. The local clock uses browser time and Elapsed uses PLC shift time.

For physical testing, stop the fixture. Complete the [controller preparation](#connect-the-assembly-plc) with the responsible engineer first. Work from a copy of Cell1.ACD in a private folder. Studio may save edits and workstation metadata automatically. After the approved download, confirm the controller identity, slot 0, firmware, 59 tags and running project. Run the launcher from the checkout root with `--controller <approved-private-IPv4> --isolated` in place of `--check`. It uses a fresh private configuration and Viewer access. Verify the PLC tick and tag quality against Studio. For a separately authorized command trial, stop the launcher and repeat with `--operator` added. Sign in as Operator and follow the acceptance sequence. Never use this on production equipment. No script downloads controller logic. Ending the browser or launcher does not stop the PLC. Restore the reviewed backup using the site's approved procedure after testing.

## Manual setup

Use a checkout with dependencies installed, the pinned Rust toolchain, Python 3.11+, Node 24+ and pnpm. Run from the repository root.

```sh
cargo build --locked -p openwebhmi-gateway -p sim-rockwell
python scripts/test_rockwell_cell.py
node scripts/verify_rockwell_cell.ts --assembly
```

The verifier creates a temporary loopback project, signs in, subscribes, terminates its own simulator, then restarts it on the same port. It never sends a write. [Sim.toml](Sim.toml) is a **static** image of step 4 with the last part rejected. It can exercise connectivity and screen bindings. It does not run the PLC sequence or clear requests.

For an interactive preview, create a new private working directory outside the checkout. The following PowerShell commands create an isolated copy, start the simulator in the foreground and leave its port at 44818. Use a free port or stop any previous simulator first.

```powershell
$bench = Join-Path $HOME 'Cell1-Bench'
New-Item -ItemType Directory -Path $bench -ErrorAction Stop
New-Item -ItemType Directory -Path "$bench/projects"
Copy-Item -Recurse examples/projects/cell1 "$bench/projects/cell1"
Copy-Item examples/projects/cell1/commands.json "$bench/commands.json"
target/debug/sim-rockwell.exe --bind 127.0.0.1 --port 44818 --config "$bench/projects/cell1/Sim.toml"
```

In a second terminal from the checkout, start the local gateway with the policy outside the editable project. Use this secret generation only for a disposable session. Restarting with a new secret invalidates prior sessions. Keep the generated admin password private.

Provision `OPENWEBHMI_AUDIT_HMAC_KEY` in the gateway terminal from a private secret store. Use a separate random 64-character hexadecimal key and keep it for every restart of this database.

```powershell
$gateway = (Resolve-Path target/debug/openwebhmi-gateway.exe).Path
$env:OPENWEBHMI_JWT_SECRET = node -p "require('node:crypto').randomBytes(32).toString('hex')"
Set-Location "$HOME/Cell1-Bench"
& $gateway --bind 127.0.0.1:8080 --data-dir . --project projects/cell1/project.toml --machine-commands commands.json
```

In a third terminal, run `pnpm --dir apps/runtime-web exec vite --host 127.0.0.1` from the checkout. Append `/?project=cell1&view=machine` to the printed URL. Use the gateway runtime for this project. The browser-only demo has a separate simulation.

From the checkout root in a separate terminal, run `pnpm --dir apps/designer exec vite --host 127.0.0.1` and open the printed Designer URL. Enter `ws://127.0.0.1:8080` for Gateway URL and `cell1` for **Project ID**. Sign in as `admin` with the first-run password from the gateway terminal. Under **Users**, create separate accounts with individual passwords for **Viewer** and **Operator**. In the runtime, sign in as Viewer first and check that all commands are unavailable. Select **Log out** in the header and sign in as Operator. The policy grants the six actions only to Operator. The gateway rechecks the permissive and the PLC must clear the request. An accepted write alone cannot confirm movement or a mode change. Logout closes the session on this connection and clears the local login. It does not stop the PLC or revoke copies of a token elsewhere.

## Connect the assembly PLC

Use only an authorized isolated bench with no equipment attached. Back up and reopen the current controller project before replacement. Confirm the controller identity, firmware, network settings and recovery plan with the controls engineer. A download replaces existing logic. Never download to a production controller.

1. Stop the simulator and gateway. Review and verify the ACD offline in Studio 5000. After separate commissioning approval, download to the intended bench and confirm `Cell1_Assembly` in Run. Do not use the older 18-tag controller project with this command policy.
2. In the private copy of [project.toml](project.toml), set only the reviewed controller host and route. The supplied profile uses loopback, slot 0, 500 ms polling and up to four reads per packet. Compare the controller export to all 59 addresses, types and access settings. Only the six `Cmd_*` BOOL requests should have Read/Write access. Restrict network access to trusted hosts.
3. Restart the gateway with the separate [policy](commands.json). Keep it enabled so arbitrary WebSocket tag writes are blocked. Confirm the PLC tick advances on **Diagnostics** and compare live readings with Studio before enabling operator access. The HMI Stop is a supervisory request, never an emergency stop.

## Run the acceptance sequence

1. **Manual** → **Single cycle** runs feed, clamp, press, tighten, inspect and sort. Expect one completed assembly and a stopped station. Mode changes require a stopped, fault-free station.
2. **Auto** → **Start** repeats six-second cycles. **Stop** aborts the current part without counting it. Every tenth fastener produces 8.2 N·m instead of 12.4 N·m and routes the part to rejects. Check that completed parts equal good plus rejected after readings settle.
3. Every 12 parts the station stops. Alarm 101 indicates an outfeed jam. Alarm 202 indicates low air at part 24. They alternate. The cause clears after five seconds, the fault remains latched, and **Reset alarm** returns to Stopped. A new Start is required. The Alarms page shows active conditions and an event counter, with no persistent alarm journal.
4. **OEE** uses availability = running time / elapsed shift time, performance = 5 ideal seconds × completed parts / running seconds, and quality = good / completed. Multiply the three ratios by 100 for OEE percent. Zero denominators display zero. Stopped time counts against availability. The eight-hour clock measures task ticks. Shift rollover clears production metrics. Entering Run initializes the simulation.

## Disconnect and reconnect

First pass the loopback check above. Use the rebuilt gateway with the reconnect fix. For the original physical monitor, watch the elapsed clock and part total instead of the new PLC tick.

1. Leave the gateway and browser on the same laptop. Sign in as Viewer, record time, controller state, part ID, counts and quality. Confirm changing values before testing. Keep the PLC powered. Verify the bench cable is the only route to the PLC.
2. Disconnect only the isolated PLC Ethernet link. Record the time until quality becomes bad or unavailable. The browser can still show **Gateway connected**. No frozen value should remain marked good indefinitely. Do not issue a command while disconnected.
3. Reconnect the same cable. Without refreshing or restarting, record time to fresh good readings. Compare the tick, actual mode, fault state and counts with Studio. PLC simulation can continue or latch a fault while disconnected. Verify no automatic fallback and no replayed request.
4. Repeat three times. Record detected loss and recovery times, missing or stale signals, and any intervention. A required refresh or restart is a failed recovery. Preserve gateway logs before troubleshooting. Test controller restart separately with approval.
