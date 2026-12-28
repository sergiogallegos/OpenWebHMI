# Cell 1 Assembly · OPC UA

**Hardware tested on a 5069-L330ERM/A, firmware 37.11.** This kit monitors an automatically cycling simulated station. Choose the separate EtherNet/IP kit for Operator commands. Opening the ZIP's index.html runs a standalone browser simulation.

| Kit in the ZIP | Studio 5000 v37 file | Project | Access |
| --- | --- | --- | --- |
| opcua | [Cell1_OPCUA.ACD](Cell1_OPCUA.ACD) | Cell1_Assembly_UA | 53 read-only signals |
| rockwell | Cell1.ACD | Cell1_Assembly | 53 signals and six Operator requests |

A download replaces the current program and resets simulated counts. Use only an authorized isolated bench with no connected machinery or field outputs. The [L5X](Cell1_OPCUA.L5X) has a 100 ms simulation task, output updates disabled and no field modules. Logout and closing the HMI leave the simulation running.

## Prepare offline

Use Python 3.11+ in the extracted opcua folder. Run `python prepare.py ../ua-preview` to create a new loopback project without starting a server or contacting a controller. The parent folder must exist. The script refuses to overwrite an existing workspace. See [agent instructions](AGENTS.md).

For the gateway and runtime, use the matching [OpenWebHMI checkout](https://github.com/sergiogallegos/OpenWebHMI), pinned Rust and Node toolchains and pnpm. From its root run these PowerShell commands.

```powershell
pnpm install --frozen-lockfile
cargo build --locked -p openwebhmi-gateway
$gateway = (Resolve-Path target/debug/openwebhmi-gateway.exe).Path
```

## Engineer handoff

1. Verify the target, mode, firmware, route, isolation and permission to replace the program. Upload the running project, reopen the backup and record the existing OPC UA port configuration separately. Stop other demo gateways. Compare the ACD with the ZIP's SHA256SUMS. Open a private copy in Studio, verify offline, download only after approval and confirm Cell1_Assembly_UA in Remote Run.
2. Review [Rockwell 1756-UM023, controller configuration and tag access](https://literature.rockwellautomation.com/idc/groups/literature/documents/um/1756-um023_-en-p.pdf#page=7). Configure the server separately from the project. Our Dual-IP A1 preset enabled the server only on A1 and client capability on both ports. The demo has no OPC UA client instructions. Confirm the actual port and read back its settings. Keep the bench isolated because the server also advertised an unsecured endpoint.
3. Browse the approved endpoint. Confirm the 53 names, read-only access, namespace and certificate identity. The tested NodeIds were `ns=6;s=TagName`. If only the namespace index differs, change the number below. For other differences stop and review the mapping.
4. In the same PowerShell session, switch to the extracted opcua directory. Use a new private workspace outside the repo and ZIP. Replace the example address with the approved A1 address.

Provision `OPENWEBHMI_AUDIT_HMAC_KEY` in the gateway terminal from a private secret store. Use a separate random 64-character hexadecimal key and keep it for every restart of this database.

```powershell
python prepare.py ../ua-live --controller 192.0.2.1 --namespace 6
if ($LASTEXITCODE) { throw "Staging failed" }
Set-Location ../ua-live
$env:OPENWEBHMI_JWT_SECRET = python -c "import secrets; print(secrets.token_hex(32))"
& $gateway --bind 127.0.0.1:8080 --data-dir . --project projects/cell1-opcua/project.toml
```

Keep the first-run administrator password and terminal private. Use the same workspace for restarts. The client requests Basic256Sha256 with SignAndEncrypt, anonymous PLC identity and certificate verification. On first rejection, stop the gateway. Independently confirm the server SHA-256 fingerprint, application URI, validity and address with the engineer. Use `Get-FileHash -Algorithm SHA256` on the individual DER file. Only after approval move that exact file from pki-opcua-client/rejected to pki-opcua-client/trusted without renaming it. Restart with the last command. Keep automatic trust off. Investigate any change of identity.

From the checkout root in a separate terminal, run `pnpm --dir apps/designer exec vite --host 127.0.0.1` and open the printed Designer URL. Enter `ws://127.0.0.1:8080` for Gateway URL and `cell1-opcua` for **Project ID**. Sign in as `admin` with the first-run password from the gateway terminal. Under **Users**, enter a new username and password, leave only **Viewer** selected and choose **Save user**. Keep the gateway running. In a third PowerShell terminal from the checkout run the following.

```powershell
$env:VITE_GATEWAY_URL = "ws://127.0.0.1:8080"
pnpm --dir apps/runtime-web exec vite --host 127.0.0.1
```

Append `/?project=cell1-opcua&view=machine` to the printed runtime URL. Sign in as Viewer. Verify the OPC UA header, advancing tick in Diagnostics, changing counts, six steps and quality in I/O. Gateway connected alone only confirms the browser link. If readings stay unavailable check Run, endpoint, trust, namespace and the gateway log. Do not load a command policy or attempt a test write.

## Bench results · 2026-12-21

The reopened Studio build and downloaded copy had ACD SHA-256 `1719f51c233ea8b6b5a6ed6c5d0e4155aa72e7b661884adabc82e76322ae30f5`. On the isolated controller all 53 AccessLevel and UserAccessLevel attributes were read-only. The encrypted gateway subscription reported good quality for 25 BOOL, 12 DINT, eight REAL and eight STRING values. A three-minute observation recorded 266 distinct heartbeat values, all six steps, rejects and both faults followed by automatic recovery. Chrome verified all six Viewer pages and logout. No OPC UA writes were attempted.

Expect a part about every six seconds, every tenth rejected. Every twelfth part triggers simulated jam 101 or low air 202. The cause clears after about five seconds and the station resumes after about ten. Updates arrive individually, so counters may briefly reflect adjacent scans.

**Time check.** The first sample showed January 1998. After the engineer set the clock, three encrypted reads of all 53 values reported December 21, 2026, about 1.15 seconds behind laptop UTC. ServerTimestamp was absent. The gateway stamps updates locally, the header uses browser time and elapsed time comes from the simulation. These readings do not establish precision synchronization or preservation of PLC source time.

### Ethernet recovery

The original client attempted to transfer its subscription after losing the session. This controller rejected the transfer and the Viewer continued to show stale values with good quality for over three minutes. The updated driver ends the old stream on transport loss. The gateway marks values unavailable and creates a new session and monitored items. Use the rebuilt gateway from this checkout.

To repeat, keep the controller powered and the Viewer open on the same laptop. Confirm the tick is advancing in Diagnostics. On an authorized isolated bench only, unplug A1 for 40 seconds, reconnect to A1, and leave the page open. Look for **Data unavailable** followed by fresh counts and an advancing heartbeat. A required restart or page refresh fails this check.

| A1 pull | Last heartbeat to all unavailable | All unavailable to all good | Heartbeat before → after |
| --- | ---: | ---: | ---: |
| 1 | 24.50 s | 45.57 s | 16943 → 17643 |
| 2 | 25.94 s | 94.00 s | 19470 → 20669 |
| 3 | 29.55 s | 46.22 s | 21060 → 21818 |

All 53 signals returned automatically on each pull. These are laptop observations on one continuous Viewer subscription. The unavailable interval includes time with the cable out, link negotiation and retries. Physical plug-in time was not instrumented. Values can appear good while frozen until transport loss is detected. Chrome also showed unavailable data and resumed at AC-000303 on pull 2 without a refresh.

### Remaining scope

The bench used identity checks against the controller and discovered certificate. An isolated simulator rejected a changed server certificate at the same endpoint until explicitly trusted. Independent fingerprint verification, authenticated PLC users, physical certificate renewal, controller restart and endurance remain open.

To finish, log out and stop both local processes. Have the authorized engineer restore and verify the original OPC UA port settings and backed-up program separately. Verify the intended controller mode and access. Keep credentials, keys, certificates and backups private.
