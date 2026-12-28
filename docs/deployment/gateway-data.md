# Gateway database locations

Use a private, persistent directory for each gateway installation. Give the
service account read and write access. An absolute `--data-dir` keeps the
same users and history when a service or terminal changes working directory.
Separate installations running as the same account otherwise share the
account's default databases.

With the gateway on the path and `OPENWEBHMI_JWT_SECRET` configured, start a
Windows installation from PowerShell.

```powershell
openwebhmi-gateway --data-dir "C:\ProgramData\OpenWebHMI\Line1" --project "D:\Projects\line1\project.toml"
```

For a Linux service with an existing audit file, keep its explicit path.

```sh
openwebhmi-gateway --data-dir /var/lib/openwebhmi --audit-db /var/lib/openwebhmi/audit.sqlite --project /var/lib/openwebhmi/projects/line1/project.toml
```

## Defaults and overrides

| Platform | Default directory for the account running the gateway |
| --- | --- |
| Windows | `%LOCALAPPDATA%\OpenWebHMI` |
| macOS | `~/Library/Application Support/OpenWebHMI` |
| Linux | `$XDG_DATA_HOME/openwebhmi` when absolute, otherwise `~/.local/share/openwebhmi` |

If the gateway cannot resolve an absolute default, supply `--data-dir`.
It creates the directory when needed. On Unix, newly created directories
request owner-only permissions. On Windows, check inherited permissions.
Existing directory permissions are unchanged.

| File override | Default filename | When opened |
| --- | --- | --- |
| `--auth-db` | `openwebhmi-auth.sqlite` | Startup |
| `--audit-db` | `openwebhmi-audit.sqlite` | Startup |
| `--alarm-db` | `openwebhmi-alarms.sqlite` | Active project |
| `--history-db` | `openwebhmi-history.sqlite` | Active project |

An explicit file path wins for that database. Create its parent directory
before startup. Relative overrides resolve from the process working directory,
even when `--data-dir` is set. Use `--data-dir .` to opt into the previous
working-directory layout. A project store on its own does not activate a
project. Project files, the store index, release journals and station recorder
data keep their own paths.

## Upgrade an existing installation

1. Identify the previous service account, working directory, file overrides
   and active project. Stop the previous gateway and preserve a backup of its
   complete database directory, including SQLite sidecar files.
2. To keep the existing files in place, pass the previous working directory
   as an absolute `--data-dir`. Keep existing per-file overrides. If moving
   the files, copy the stopped installation's databases and sidecars together
   into a dedicated directory and check ownership before starting the service.
3. Start one gateway. Verify the existing administrator login, audit history,
   alarm occurrences and historian samples. Restart from another working
   directory with the same absolute paths and verify the same records.

Without an explicit choice, startup stops if it finds a legacy database in
the current working directory that would be bypassed. The check only covers
files needed for this launch. It cannot discover old files in another
working directory. No database is moved or deleted automatically.
