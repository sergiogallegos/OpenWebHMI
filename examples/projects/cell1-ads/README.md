# Cell 1 Assembly · TwinCAT ADS

This Windows demo pairs a [TwinCAT 3 solution](TwinCAT/Cell1.sln) with a six-page Viewer. The PLC simulates an assembly station with no physical I/O mappings. Use a Viewer account for read-only access. The [command policy](commands.json) limits Start, Stop and Reset alarm to an Operator in the machine view.

## Offline build

Copy the TwinCAT folder to a scratch directory and open Cell1.sln in TwinCAT XAE. Build the solution for TwinCAT RT (x64). The standard PLC task calls [MAIN](TwinCAT/Station/Cell1/POUs/MAIN.TcPOU) every 10 ms. Its timer advances the simulation in nominal 100 ms steps. The station rejects every tenth part and alternates jam and low-air scenarios every twelve parts. Each fault clears automatically.

The [gateway project](project.toml) maps 53 status tags and three command requests to symbols on ADS port 851. For example, `cell/heartbeat` reads `851:MAIN.cell_heartbeat`. The Windows backend loads TcAdsDll.dll through the local router. Verify the target AMS Net ID before commissioning.

## Live test prerequisites

Use a dedicated local simulation target with a valid TC1200 license and TwinCAT XAR. Activating this solution replaces the target configuration and can displace an existing boot project on port 851. Preserve the existing project and confirm the target is available for the simulation before activation. Building offline does not activate or download the project.

### Separate Usermode Runtime

If XAE reports error `0x1024` with virtualization-based security enabled, use the [Beckhoff Usermode Runtime](https://infosys.beckhoff.com/content/1033/tc170x_tc3_usermode_runtime/11319883275.html) for simulation. Keep the machine's original runtime in Config mode. The [user-mode process](https://infosys.beckhoff.com/content/1033/tc170x_tc3_usermode_runtime/11666120715.html) has its own configuration directory and AMS Net ID.

1. Start a dedicated instance from the installed UmRT template. Record the AMS Net ID printed at startup. Verify it again each time you start the instance.
2. Select that exact target in XAE before activation. Verify TC1200 under SYSTEM → License on that target. If needed, follow [Beckhoff's trial instructions](https://infosys.beckhoff.com/content/1033/tc3_licensing/3510308491.html).
3. Enable the simulation PLC boot project and autostart on the dedicated instance. Activate and request Run. Confirm both the system and port 851 report Run. A successful build alone does not establish that the PLC started.
4. Set `ams_net_id` in the private copy of project.toml to the instance's AMS Net ID. The default loopback address selects the machine's normal runtime.

## Connect the Viewer

Once the simulated PLC is running, install the workspace dependencies with `pnpm install --frozen-lockfile` and run `cargo build --locked -p openwebhmi-gateway` from the repository root.

In PowerShell create a private workspace. The project name must match the folder. Only the gateway configuration and view are needed.

Provision `OPENWEBHMI_AUDIT_HMAC_KEY` in the gateway terminal from a private secret store. Use a separate random 64-character hexadecimal key and keep it for every restart of this database.

```powershell
$ErrorActionPreference = 'Stop'
$gateway = (Resolve-Path target/debug/openwebhmi-gateway.exe).Path
$work = Join-Path $HOME 'Cell1-ADS-Bench'
New-Item -ItemType Directory -Path $work
$project = New-Item -ItemType Directory -Path "$work/projects/cell1-ads" -Force
Copy-Item examples/projects/cell1-ads/project.toml $project.FullName
Copy-Item examples/projects/cell1-ads/commands.json $work
Copy-Item examples/projects/cell1-ads/views $project.FullName -Recurse
$netId = Read-Host 'Verified simulation AMS Net ID'
$octets = $netId.Split('.')
if ($octets.Count -ne 6 -or ($octets | Where-Object { $_ -notmatch '^[0-9]{1,3}$' -or [int]$_ -gt 255 })) {
    throw 'Invalid AMS Net ID'
}
$config = Join-Path $project.FullName 'project.toml'
$text = [IO.File]::ReadAllText($config)
[IO.File]::WriteAllText($config, $text.Replace('127.0.0.1.1.1', $netId))
$env:OPENWEBHMI_JWT_SECRET = node -p "require('node:crypto').randomBytes(32).toString('hex')"
Set-Location $work
& $gateway --bind 127.0.0.1:8080 --data-dir . --project projects/cell1-ads/project.toml --machine-commands commands.json
```

In a second terminal start `pnpm --dir apps/designer exec vite --host 127.0.0.1`. Open the printed URL. Set Gateway URL to `ws://127.0.0.1:8080`, Project ID to `cell1-ads` and sign in as admin using the first-run password from the private gateway terminal. Under Users create a user with only Viewer selected. Save the user. For command testing, create a separate user with only Operator selected.

In a third terminal, run the following.

```powershell
$env:VITE_GATEWAY_URL = "ws://127.0.0.1:8080"
pnpm --dir apps/runtime-web exec vite --host 127.0.0.1
```

Append `/?project=cell1-ads&view=machine` to the runtime URL. Sign in as Viewer. Look for an advancing tick under Diagnostics, new part IDs in Overview, changing OEE and good quality under I/O.

## Check commands and recovery

Use only the isolated simulation. Sign in as Operator and confirm each action from PLC feedback.

- **Stop** pauses the assembly cycle. The PLC heartbeat continues while the part count stays fixed.
- **Start** resumes the cycle from the stopped state.
- **Reset alarm** becomes available after the simulated cause clears. Reset during that window clears the alarm and leaves the station stopped. Press Start to resume. If you do nothing, the original automatic recovery completes.

For a communication test, keep the browser and gateway open. Switch only the simulated PLC to STOP in XAE. Check that the display reports unavailable data. Return the PLC to Run and verify the heartbeat advances. Repeat with the simulation target in Config mode and then with its process stopped. Check the AMS Net ID on restart. A different Net ID requires updating the private configuration.

## Validation

On 2026-12-22 TwinCAT XAE 3.1.4026.28 built the offline application. The command-enabled TMC matched all 56 addresses with 28 BOOL, 12 DINT, 8 REAL and 8 STRING(80) symbols. The local kernel-mode target rejected activation with error 0x1024. The simulator ran in Beckhoff Usermode Runtime 1.29.2 with Windows virtualization-based security enabled.

Three consecutive checks used a fresh debug gateway and a Viewer session in headless Chrome. Each received Good quality for the original 53 monitoring tags over native ADS notifications. The type counts matched the TMC, the heartbeat advanced, and the Overview showed successive part IDs. These checks used the Windows TwinCAT router backend and a simulated PLC. The Operator test confirmed Stop, Start and Reset alarm using PLC feedback. Chrome also exercised all three buttons and confirmed Start became available after Reset alarm. A raw Viewer write, a premature reset and a second stop were rejected. Physical hardware, other pages and endurance remain unverified.

With all 56 tags enabled, one Chrome Operator session stayed open through PLC STOP, Config mode and three consecutive process interruptions. All tags changed from Good to Bad and back to Good each time. The Overview displayed unavailable data and recovered without a reload. The three local process interruptions took 0.27–0.28 seconds to show unavailable data. This measures loss detection on this PC. It does not establish a network timeout or a recovery deadline.

The driver checks the ADS state of each subscribed port every 250–1000 ms, depending on the configured poll rate. A failed state read or a state other than Run ends the subscription. The gateway marks tags Bad and reconnects with a fresh symbol table. A paused assembly with its PLC still in Run retains live feedback.

The first run with the old driver reported 46 Good tags and incorrect values. The Windows SDK packs the sample length at byte 12 and starts the payload at byte 16. The corrected callback checks that length against the subscribed symbol size before decoding.
