# Change a generated HMI and compare revisions

After review, [export the candidate and rehearse a local rollback](offline-packages.md).

Use this workflow with a simulation project that passes `owhmi project validate`. Each edit creates a separate candidate. The source remains available for comparison and rollback. The commands never open a controller connection, execute a script or change a running system.

## Prompt for a coding agent

> Read docs/agent-edits.md. Inspect the existing assembly project. Add a final inspection station with transfer and takeaway motors, a reject cylinder and a final camera. Preserve existing station and device IDs, operator screens, faceplates, palette, logo and feedback tags. Use the patch schema from the CLI. Write a fresh candidate, compare it with the original, and run the candidate simulation. Check the approved Logix inventory for new or changed signals. Show the changed files, revision IDs, mapping issues, screenshots and tests. Stop for review. Never modify the original, execute project scripts, publish, connect to hardware or deploy.

## Rehearse the change

Run the commands below from the repository root with Rust installed. Use a fresh private workspace. For an existing project, set `base` to its path and skip `init`. Keep patches, reports and preview files outside the project directories.

```sh
cargo build --locked -p openwebhmi-cli
cli=target/debug/owhmi
work=$(mktemp -d)
base="$work/base"
next="$work/candidate"
echo "$work"
"$cli" project init "$base" --spec examples/authoring/assembly.json
"$cli" project inspect "$base" > "$work/before.json"
"$cli" project catalog > "$work/catalog.json"
"$cli" project edit "$base" --patch examples/authoring/add-inspection.json \
  --out "$next" > "$work/changes.json"
"$cli" project validate "$next"
"$cli" project diff "$base" "$next"
"$cli" project preview "$next" --base "$base" > "$work/preview.json"
```

Check each exit code before continuing. Exit 2 includes a JSON diagnostic. `edit` validates the source and processes the patch in memory before creating the destination. It rejects an empty change. A filesystem error during writing may leave a partial destination. Inspect it and retry in a new folder.

The [example patch](../examples/authoring/add-inspection.json) adds one station and four devices. Expect exactly three changed files, `machine.spec.json`, `views/machine.json` and `mapping.json`. The original eight signals should have no changes. The diff compares stations and devices by ID and signals by HMI path. A label change keeps the existing identity. Settings include page order and a logo digest so the report can show a branding change without printing image data.

## Check the candidate

1. Run [Designer locally](agent-projects.md#try-the-sample). Choose **Preview project** and load the candidate preview JSON. Expand **Review changes**. Compare the displayed base, candidate and review IDs against a fresh CLI diff. The browser displays metadata from the selected file. The CLI recomputes the revisions from source.
2. Open **Final inspection**. In Manual, expand **Transfer motor** and run it. Check the other motor stays stopped. Press Stop, switch to Auto, start and advance a cycle. The reject cylinder should extend.
3. Raise and clear a simulated fault. Verify the camera transitions offline and back online and the motor stays stopped. Verify 12 signals on **I/O**.
4. Compare the proposed feedback signals with the saved project using the [Logix review guide](logix-inventory.md). The synthetic baseline intentionally lacks the four new declarations.

```sh
python3 scripts/logix_inventory.py --snapshot examples/authoring/logix/inventory.json \
  --mapping "$next/mapping.json" > "$work/inventory.json"
```

Expect exit 1 with four missing tags. The new addresses are proposals only. Keep the candidate in simulation until a controls engineer verifies the mappings. An HMI review ID and a Logix inventory review ID have separate purposes.

## Accept an offline copy

After the engineer reviews the candidate, use the approved HMI `review_id` from the CLI diff. Do not automatically pass IDs directly from a generated report into the apply command.

```sh
"$cli" project apply "$base" "$next" --reviewed APPROVED_HMI_REVIEW_ID \
  --out "$work/accepted"
"$cli" project validate "$work/accepted"
```

The output revision should equal `candidate_revision`. The command always creates a new simulation source folder outside both inputs. It leaves the original and candidate untouched. Reopen the original to roll back locally. If an input changed, repeat the diff and simulation before seeking a new review.

## Merge saved revisions

Use three saved, validated projects of the same template. Keep the common starting revision as `ancestor`, the engineer's latest revision as `current`, and the agent's candidate as `proposed`. Confirm the starting revision with both editors. The CLI cannot infer ancestry from the folders.

For example, after the assembly rehearsal above, copy `$base/machine.spec.json` to `$work/manual.json`. Change “Feed motor” to “Infeed conveyor” in the copy. Leave the ID `feed` intact. The agent has already added Final inspection in `$next`.

```sh
"$cli" project init "$work/current" --spec "$work/manual.json"
"$cli" project merge "$base" "$work/current" "$next" --out "$work/merged"
"$cli" project validate "$work/merged"
"$cli" project diff "$work/current" "$work/merged"
"$cli" project preview "$work/merged" --base "$work/current" > "$work/merged-preview.json"
```

Expect the new label, three stations and 12 signals. The merge result includes `ancestor_revision` and `proposed_revision`. Its `base_revision` is the engineer's current version. The `candidate_revision` identifies the merged result. Compare the `review_id` with the fresh diff and preview. Repeat simulation and mapping checks before using `project apply` with **current** and **merged**. Any previous approval applies only to its original revision pair.

Machine stations and devices match by stable ID. Independent fields can change on the same device. Identical edits agree. Changing a label while the other editor deletes that device conflicts. Different changes to the same ID sequence conflict at `@order`. Pump and tank label lists are each treated as one field. Regeneration also checks the combined project for errors such as duplicate feedback tags.

On exit 2, read the JSON diagnosis before proceeding. For `code: "conflict"`, inspect `conflicts` for paths such as `/stations/load/equipment/feed/label`. These paths use IDs instead of array indices. Compare the named fields with `project inspect` on each input, keep both versions, and ask the engineer to resolve the overlap. Regenerate the revised proposal into a fresh folder and retry. Conflicts and invalid inputs create no output directory.

This command combines generated simulation specs only. Preserve the requirements brief separately and reconcile it before regenerating from requirements. Use saved snapshots without active writers. There is no file watcher, unsaved form synchronization or automatic publication.

## Patch reference

Use `schema_version` 1 and an `operations` array of 1–128 entries. The CLI catalog returns `patch_schema` and `machine_schema`. Operations run in order and each intermediate machine must have valid station and device counts and unique IDs.

| Operation | Fields | Effect |
|---|---|---|
| `add_station` | `station` | Append a complete station with equipment. |
| `add_device` | `station_id`, `device` | Append equipment to one existing station. |
| `rename` | `id`, `label` | Change a station or device label, retaining the ID. |
| `remove` | `id` | Remove a device or an entire station and its devices from the candidate. |
| `set_feedback` | `id`, `tag` | Set the device's proposed read-only BOOL name, preserving its HMI path. |
| `set_theme` | `palette`, `mode` | Choose a named palette and light or dark mode. |

An optional device `feedback_tag` in the machine spec records an explicit proposal. Use unique case-insensitive scalar names of at most 32 characters, beginning with a letter and containing letters, digits and single internal underscores. Confirm the actual signal meaning independently.

Revisions use SHA-256 over canonical generated file contents and paths, encoded as unpadded URL-safe base64. Reformatting the spec or converting LF to CRLF leaves the revision unchanged. The review ID binds the ordered pair of revisions. It does not authenticate an approver or prove a simulation was performed.

This workflow rejects manual drift in generated views, scripts and mappings. Keep custom work outside the generated tree and review it separately.
