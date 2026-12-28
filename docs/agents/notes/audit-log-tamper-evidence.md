# Audit log tamper evidence

Schema v2 stores HMAC-SHA256 over the previous 32 digest bytes followed by
the canonical JSON row. The row includes ID, timestamp, actor metadata,
event kind, payload JSON string and previous hash in their original order.
The first link uses 32 zero bytes as the prefix. The operator supplies
the key separately from SQLite. Use one gateway writer per database.

On first open, the gateway checks the surviving legacy SHA-256 digests
and links before re-keying in ID order. Old retention may have removed
a prefix. A database predating hash columns has no digests to check.
For nonempty histories the transaction appends `HmacMigrationCompleted`,
plus `MigrationCompleted` for pre-hash data. Migration authenticates the
snapshot accepted at upgrade time. It cannot establish whether the older
history was accurate. Preserve a verified, independent backup.

`AuditLog::verify_chain()` checks the retained rows and their authenticated
starting boundary. Retention expires a contiguous prefix and preserves
the remaining digests. An edited row or broken internal link fails keyed
verification. The read-only `audit-verify` CLI checks only linkage when
the key is absent. Require an explicit authenticated result for acceptance.

A valid local database can still be an older snapshot. An embedding host
can call `AuditLog::write_anchor` periodically with an external append-only
sink. It emits `<id> <hex digest>` and a newline for a verified nonempty
chain. Protect checkpoints and reconcile them against the matching records
before accepting recovery. See [operator instructions](../../deployment/gateway-data.md#verify-audit-history).

The chain does not establish authorization, clock accuracy, regulatory
certification or custody of the key. Anyone holding the key can generate
valid records. Use distinct keys across installations.
