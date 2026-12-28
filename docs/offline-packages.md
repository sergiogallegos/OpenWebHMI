# Transfer an HMI and rehearse rollback

For a project that requires a trusted component, try the [PressureBadge package](component-authoring.md). Its source and artifact identity travel with the project. Preflight, verification and target preview check the declared local inventory.

An `.owhmi` file carries a generated simulation project. This page uses the assembly template. For pump projects use the [transfer station workflow](pump-station.md#rehearse-installation-and-rollback). Open the [assembly package](../examples/authoring/assembly.owhmi) in [Designer](agent-projects.md#try-the-sample) with **Preview project** on localhost or HTTPS. Select the package in the **Preview JSON** picker. Check the revision and the seven navigation entries. Controls use synthetic data.

A target in this workflow is a private local directory. The CLI checks a declared profile and selects a simulation revision there. It does not probe the host, install software, publish to a gateway, change runtime state or contact a PLC. [Gateway installation](deployment/raspberry-pi.md) is separate.

For existing gateway projects, see the separate [screen revision workflow](screen-revisions.md). It accepts presentation edits only.

## Prompt for an agent

> Follow docs/offline-packages.md in a fresh workspace. Inspect the assembly package, import it, create the final inspection candidate and export it. Show me the target ID, generation, before and after revisions, changed devices, mapping gaps, required space and review ID before each change. Wait for my approval of that specific plan. Verify each selection against the reviewed manifest and capture Designer screenshots before and after rollback. Stop on any discrepancy. Keep the original project untouched. Use simulation only, without executing project scripts or connecting to hardware.

## Create a portable candidate

Run from the repository root on macOS or Linux. Keep the same shell for subsequent steps. Stop on a nonzero exit. Exit 2 gives a JSON diagnostic. Use new paths for each export, import and target initialization. A filesystem failure can leave an incomplete directory.

```sh
cargo build --locked -p openwebhmi-cli
cli=target/debug/owhmi
work=$(mktemp -d)
echo "$work"
base=examples/authoring/assembly.owhmi
next="$work/inspection.owhmi"
bench="$work/bench"
"$cli" package inspect "$base"
"$cli" package import "$base" --out "$work/base"
"$cli" project edit "$work/base" --patch examples/authoring/add-inspection.json --out "$work/candidate"
"$cli" package export "$work/candidate" --out "$next"
"$cli" package inspect "$next"
```

For an existing [reviewed project](agent-edits.md), export its directory instead. Transfer the package unchanged and inspect it again with the same CLI build on the receiving machine. Compare the revision with a trusted copy. Review names and suggested tags before sharing. Four new feedback paths in this example need separate mapping review.

## Review and select a revision

```sh
"$cli" target init "$bench" --name "Assembly bench" --capacity-bytes 4000000
"$cli" target preflight "$bench" "$base"
```

Check the profile identity, generation 0, empty current revision, resource manifest and required bytes. Substitute the approved plan's `review_id` and `manifest.revision` in the following commands. Save each plan separately. A project edit review ID cannot authorize a target operation.

```sh
"$cli" target install "$bench" "$base" --reviewed BASE_REVIEW_ID
"$cli" target verify "$bench" --revision BASE_REVISION
"$cli" target preflight "$bench" "$next"
```

Check that the base revision matches and the diff adds Final inspection and four devices. Review the new plan before proceeding.

```sh
"$cli" target install "$bench" "$next" --reviewed CANDIDATE_REVIEW_ID
"$cli" target verify "$bench" --revision CANDIDATE_REVISION
"$cli" target preview "$bench" > "$work/installed.json"
"$cli" target preflight "$bench" --rollback
```

Open installed.json in Designer. Expect generation 2, eight pages and twelve feedback signals. Confirm that the rollback plan selects the original revision and removes only the expected additions. After approval, run the following commands.

```sh
"$cli" target rollback "$bench" --reviewed ROLLBACK_REVIEW_ID
"$cli" target verify "$bench" --revision BASE_REVISION
"$cli" target preview "$bench" > "$work/restored.json"
"$cli" target status "$bench"
```

Open restored.json. Expect generation 3, seven pages and eight feedback signals. Rollback swaps the two slots. The next install replaces the older fallback. Keep independent package backups.

## What the checks cover

- Version 1 uses UTF-8 JSON up to 1 MiB. The manifest lists the project schema, CLI engine and component versions, component kinds, resource byte counts and SHA-256 digests in unpadded base64url. The revision hashes the compact sorted file map. Only generated files travel, including the inactive example script. Drivers, services, Python execution and secret references are unsupported.
- The CLI regenerates the complete package from the machine specification and requires an exact byte match. Designer checks resource hashes and the simulation view for preview. Use the CLI for acceptance. Checksums and review IDs cannot establish authorship or enforce permissions.
- The local profile lists available components and an optional change guard via `allow_changes`. Preflight checks versions, components and the serialized two-slot budget, capped at 5 MiB. Reserve extra disk space for the temporary replacement. Free disk space is not measured.
- The CLI locks the profile, checks the plan again, writes and syncs a sibling file, replaces state and reads it back. A stale plan needs fresh review even if rollback restored the same project. If a command fails, check status before retrying. A readback failure can occur after replacement. Preserve damaged state for inspection and recover from a trusted package in a fresh directory. Use a private local filesystem. Power-loss recovery and shared network filesystems are untested.
