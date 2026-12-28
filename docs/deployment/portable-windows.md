# OpenWebHMI on Windows x64

For the Linux container, follow **LINUX.txt** in this kit.

This local evaluation build runs a simulation. It requires a modern browser and
a Windows x64 PC. The gateway and browser pages run without an internet connection,
PLC, Studio 5000, Python, Node or Rust. Use a private Windows account for the demo.

## First run

1. Compare the ZIP's SHA-256 with the supplied checksum. Extract the entire ZIP
   into a new folder. Keep the adjacent files together.
2. Generate a private 64-character random hexadecimal audit key in a
   password manager. Keep it separate from the kit and data folder.
   Reuse that key for every launch and recovery of this profile.
   In PowerShell in the extracted folder, enter the key at the masked
   prompt and start the gateway.

   ```powershell
   $key = Read-Host 'Audit key' -AsSecureString
   $env:OPENWEBHMI_AUDIT_HMAC_KEY = [System.Net.NetworkCredential]::new('', $key).Password
   try { .\OpenWebHMI.exe } finally { Remove-Item Env:OPENWEBHMI_AUDIT_HMAC_KEY }
   ```

   Leave the console open. Wait for the simulation
   address. Save the first-run admin password privately. It appears only once.
3. Open **index.html** in Chrome or Edge. Sign in as **admin** using that password.
   The counter advances once per second and the sine wave repeats every minute.
   The gateway serves only the local computer at `ws://127.0.0.1:8080`.
4. Open **Automated Cell 1** from the page or open **cell/index.html**.
   Watch the inspected count advance and compare results in History. This
   simulation runs independently in the browser. It has no gateway credentials
   or controller connection. Browser simulation changes disappear on reload.

If startup fails, read the diagnostic in PowerShell and check that you supplied
the original key. If port 8080 is busy, check whether
another gateway is running. Stop your previous instance before starting a
replacement. Enter credentials only after your copy reports successful startup.

## Stop, back up and recover

Close the browser tab and press Ctrl+C in the gateway console. Wait for exit.
Repeat step 2 with the saved audit key and sign in again. Every launch uses a new
session key. The admin account and project files persist.

The data folder is `%LOCALAPPDATA%\OpenWebHMI\Portable`. It contains account
and journal databases and the editable `projects\portable-demo` sample. Keep
it private. Never extract an update into that folder.

1. With the gateway stopped, copy the **entire** data folder, including SQLite
   sidecar files, to a protected backup. Retain the previous program folder.
2. Extract an update to a different folder. Start it and verify sign-in, the
   saved project and moving values.
3. If startup fails, stop the candidate. Preserve the failed profile separately,
   restore the complete stopped backup at the original path, and run the previous
   version. Restoring a backup discards later changes in the active profile.

## Build information

See BUILD.txt for the source revision, source.zip for the corresponding source,
legal/ for licenses and dependency notices, and SHA256SUMS for individual files.
This is an unsigned evaluation build. It has no external listener or installation
service in its default mode.
