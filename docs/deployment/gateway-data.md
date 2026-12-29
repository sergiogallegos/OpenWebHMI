# Gateway database locations

Use a private, persistent directory for each gateway installation. Give the
service account read and write access. An absolute `--data-dir` keeps the
same users and history when a service or terminal changes working directory.
Separate installations running as the same account otherwise share the
account's default databases.

## Audit key and session secret

Provision `OPENWEBHMI_AUDIT_HMAC_KEY` for **every** launch, including
`--dev-insecure` and portable simulations. Generate a private random value
once per database. For example, use a password manager to generate 32 random
bytes encoded as 64 hexadecimal characters. Supply the same text on each
restart and after restoring a backup. The gateway uses the literal UTF-8
bytes and requires at least 32 bytes. Keep the key in a separate secret
store with a protected recovery copy, outside the project, data directory
and database backups. A person with this key can authenticate changed rows.
Key rotation is unsupported. A replacement key cannot verify existing history.

Configure a separate `OPENWEBHMI_JWT_SECRET` for sessions. Local development
can use `--dev-insecure` for a temporary session secret. The portable demo
generates its own session secret. Neither option supplies an audit key.
The gateway also accepts `--audit-hmac-key` and `--jwt-secret`. Prefer
service-managed environment variables to avoid exposing secrets in process
arguments or shell history.

With the gateway on the path and both secrets configured, start a
Windows installation from PowerShell.

```powershell
openwebhmi-gateway --data-dir "C:\ProgramData\OpenWebHMI\Line1" --project "D:\Projects\line1\project.toml"
```

For a Linux service with an existing audit file, keep its explicit path.

```sh
openwebhmi-gateway --data-dir /var/lib/openwebhmi --audit-db /var/lib/openwebhmi/audit.sqlite --project /var/lib/openwebhmi/projects/line1/project.toml
```

## Historian maintenance

[Process history limits](../historian.md#retention) are optional. Use
`--history-retention-days`, `--history-max-rows-per-tag` and
`--history-min-free-bytes` to set them independently. Verify the history
path and backup before enabling deletion. The first pass runs at startup.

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

## Verify audit history

Stop the gateway or use a consistent snapshot. With the audit key supplied
in the environment, run the verifier from a trusted host. Replace the path
with the actual `--audit-db` path if configured.

```sh
cargo run --locked -p openwebhmi-audit-log --bin audit-verify -- /var/lib/openwebhmi/openwebhmi-audit.sqlite
```

The verifier accepts the same audit key variable or `--audit-hmac-key`.
It reads the database without migrating it. Without a key, it checks only
that each row points to the preceding digest. This cannot authenticate row
contents. Both checks can return success, so require a keyed result for
authentication. Stop and investigate a failed check before resuming service.

A valid chain alone cannot establish that the latest rows are present.
For independent checkpoints, an embedding application can periodically
call `AuditLog::write_anchor` with a protected append-only writer. Each
checkpoint records the verified head ID and hexadecimal digest on one
line. Schedule and monitor delivery separately. The stock gateway does
not automatically publish checkpoints. Compare saved IDs and digests with
the corresponding retained rows before accepting restored history. Archive
verified snapshots before retention removes rows needed for comparison.

For example, if your latest protected checkpoint has ID 4, run the following
query on the same stopped, authenticated copy using a read-only SQLite client.
Substitute the ID from your own checkpoint.

```sql
SELECT id, hash FROM audit_log WHERE id = 4;
```

Compare both fields with the protected record for this installation. A later
snapshot can contain more rows and still match. An older snapshot can pass
HMAC verification while missing the checkpoint entirely. If the row is absent
or differs, pause recovery and reconcile against archived copies. A match
establishes continuity through that checkpoint only.

## Upgrade an existing installation

1. Identify the previous service account, working directory, file overrides
   and active project. Stop the previous gateway and preserve a backup of its
   complete database directory, including SQLite sidecar files.
2. To keep the existing files in place, pass the previous working directory
   as an absolute `--data-dir`. Keep existing per-file overrides. If moving
   the files, copy the stopped installation's databases and sidecars together
   into a dedicated directory and check ownership before starting the service.
3. Confirm the source database against your protected backup or independent
   records. First open upgrades schema v1 to v2 automatically. It computes
   HMAC-SHA256 over the surviving rows after checking existing legacy digests.
   Nonempty histories receive a `HmacMigrationCompleted` event. This
   establishes integrity from migration onward. Earlier edits cannot be
   ruled out. Preserve the original snapshot and the new audit key separately.
4. Start one gateway. Verify the existing administrator login, audit history,
   alarm occurrences and historian samples. Restart from another working
   directory with the same absolute paths and verify the same records.

After migration, verify a stopped copy with the provisioned key and keep a
protected checkpoint. Investigate any unexpected new migration event or
missing checkpoint before accepting the journal. A replacement legacy
database can look like a first upgrade to the gateway.

If the upgrade fails, preserve the failed database
and sidecars, check the configured paths and recover the original key.
To roll back, restore the **entire** stopped pre-upgrade backup with its
matching gateway version. Reconcile later records separately. Never reset
schema metadata or rebuild a failed chain to force startup.

Without an explicit choice, startup stops if it finds a legacy database in
the current working directory that would be bypassed. The check only covers
files needed for this launch. It cannot discover old files in another
working directory. No database is moved or deleted automatically.
