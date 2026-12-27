# Offline simulations

For [pump.json](pump.json), follow the [pump workflow](../../docs/pump-station.md) and use `pump_schema` from the CLI catalog. Keep the original file, generate in a fresh directory and report the revision, browser observations, daily summary and skipped checks. The assembly patch and evidence formats do not apply to this template.

## Assembly simulation workspace

This example is an offline station project. The repository's root AGENTS.md governs platform changes. For a project-only exercise, keep the originals intact and use a new local directory for each candidate.

- Start from [assembly.requirements.json](assembly.requirements.json). The Markdown brief captures intent. The CLI reads structured JSON. Use the schema from `owhmi project catalog` and the [editor walkthrough](../../docs/engineering.md).
- Preserve IDs, explicit permissions and approved addresses. List missing mappings and unsupported requests. Never guess a PLC address. Keep credentials, private controller exports and runtime data out of source control.
- Plan, generate, validate and export a preview. Stop on errors and report the diagnostic with the affected file. Use [offline edits](../../docs/agent-edits.md) for supported patches. Keep reports outside generated source.
- Record the requirements and project revisions, diff, validation result, unresolved mappings and each observed outcome. Distinguish generated snapshots from browser tests and physical evidence. Leave skipped checks as `not_run`.
- Keep this workflow offline. Do not execute project scripts, change a live gateway, contact controllers or deploy. [Package rehearsal](../../docs/offline-packages.md) uses a private local directory.
