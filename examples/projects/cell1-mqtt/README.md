# Cell 1 Assembly · MQTT

The local broker publishes one retained JSON snapshot per second on `factory/cell1/status`. The [project](project.toml) maps its 53 fields to Cell 1 tags using JSONPath. The Viewer has no command bindings. Use loopback only. The simulator allows anonymous clients and has no TLS or broker write restrictions.

The six-page Viewer follows an automatically cycling assembly station. A part takes six seconds. Every tenth part is rejected. Every twelfth part triggers a simulated jam (101) or low air (202). The cause clears after about five seconds and the cycle resumes after ten. Counters can update between requests.

## Try it on loopback

Use the pinned Rust and Node toolchains, pnpm and four local PowerShell terminals. From the checkout root, install dependencies and start the simulator.

```powershell
pnpm install --frozen-lockfile
cargo build --locked -p openwebhmi-gateway -p sim-mqtt
target/debug/sim-mqtt.exe --assembly --bind 127.0.0.1:1883
```

In the second terminal create a private workspace. The project name must match the folder. Only the gateway configuration and view are needed. Keep `--data-dir .` in the command below. Changing the working directory alone leaves the gateway using the default account and audit databases.

Provision `OPENWEBHMI_AUDIT_HMAC_KEY` in the gateway terminal from a private secret store. Use a separate random 64-character hexadecimal key and keep it for every restart of this database.

```powershell
$ErrorActionPreference = 'Stop'
$gateway = (Resolve-Path target/debug/openwebhmi-gateway.exe).Path
$work = Join-Path $HOME 'Cell1-MQTT-Bench'
New-Item -ItemType Directory -Path $work
$project = New-Item -ItemType Directory -Path "$work/projects/cell1-mqtt" -Force
Copy-Item examples/projects/cell1-mqtt/project.toml $project.FullName
Copy-Item examples/projects/cell1-mqtt/views $project.FullName -Recurse
$env:OPENWEBHMI_JWT_SECRET = node -p "require('node:crypto').randomBytes(32).toString('hex')"
Set-Location $work
& $gateway --bind 127.0.0.1:8080 --data-dir . --project projects/cell1-mqtt/project.toml
```

In terminal three start `pnpm --dir apps/designer exec vite --host 127.0.0.1`. Open the printed URL. Set Gateway URL to `ws://127.0.0.1:8080`, Project ID to `cell1-mqtt` and sign in as admin using the first-run password from the private gateway terminal. Under Users create a user with only Viewer selected. Save the user.

In terminal four, run the following.

```powershell
$env:VITE_GATEWAY_URL = "ws://127.0.0.1:8080"
pnpm --dir apps/runtime-web exec vite --host 127.0.0.1
```

Append `/?project=cell1-mqtt&view=machine` to the runtime URL. Sign in as Viewer. Look for an advancing tick under Diagnostics, new part IDs in Overview, changing OEE and good quality under I/O. Stop only the simulator to check unavailable quality. Restart it on the same port and verify the same Viewer resumes. A simulator restart resets the counters. Stop all processes with Ctrl+C after logout.

## Exercise recovery

The simulator also uses port 1884 for WebSockets. To test without a browser, run the following from the checkout root.

```powershell
cargo test --locked -p openwebhmi-driver-mqtt --all-features --test integration cell1_recovers_all_signals_after_tcp_loss
```

The test uses ephemeral ports. It cuts a TCP relay, checks Bad quality for all 53 addresses and publishes a jam snapshot during the outage. The same driver subscription must receive all 53 values with Good quality after reconnecting.

A retained message can predate reconnection. Watch the heartbeat advance to confirm the publisher is live. If only the publisher stops, the driver has no sample expiry timer. The gateway connection indicator can stay connected during internal retries. Use tag quality to diagnose TCP loss.

## Local browser results · 2026-12-22

Three consecutive runs passed on Windows with the debug gateway and a Viewer account in headless Chrome. Each run started with the assembly simulator, stopped it and started a separate aMQTT 0.12.2 broker on the same loopback port. The gateway and browser stayed open.

- A Viewer WebSocket subscription reported all 53 tags Good, then Bad during the outage. The Overview showed “Data unavailable”.
- Paho MQTT 2.2.0 published two retained QoS 1 snapshots with synthetic counters and part IDs. All 53 gateway values matched each snapshot. The same Chrome session displayed AC-000020 then AC-000021 without a reload or another sign-in.

This check covered plaintext MQTT on loopback and the Overview page. TLS, broker access controls, hardware, publisher-only outages and endurance remain unverified.

## Broker recovery retest · 2026-12-28

Three consecutive Windows runs repeated the same loopback broker swap with an isolated gateway data directory, audit key and Chrome profile per run. Each Viewer saw **Data unavailable** during the outage, then AC-000020 and AC-000021 without signing in again. All 53 tags changed from Good to Bad and back to Good. The recovered values matched both retained snapshots. The same test limits apply.
