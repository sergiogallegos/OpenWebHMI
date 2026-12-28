# Publish and recover screen text

This experimental workflow updates view titles and static Label text across an existing, script-free gateway project. Use a disposable copy for evaluation. It does not import the offline simulation package or activate a new machine configuration.

**Back up before staging.** The first draft blocks ordinary saves, deletes and replacement imports for the whole project. Discarding it before the first publication restores legacy editing. Once published, the project remains revision-controlled in this store. Use a gateway backup restored to a separate, empty store to resume legacy editing. Keep the original store until you have verified the restore.

For a combined screen, alarm and history edit, use [application deployment](application-deployment.md). Both workflows share a version and generation. Resolve the screen draft first. The screen-only client cannot manage an application draft or a published application.

## Try it with two sessions

1. Use a local authenticated gateway with an existing schema 1 project in its project store. The current Designer opens `phase1-demo`. Use a copy without scripts or real device connections. Point Runtime at the same gateway and open the home view.
2. In Designer select **Screen revisions**, then **Review latest**. Check the published text and generation. Edit a title or unbound Label and choose **Stage draft**. The comparison screen renders text fields only. Confirm Runtime still shows the published values.
3. In a second Designer session review the draft. Verify each proposed value. Administrators can **Publish draft**. Confirm the open Runtime updates. A stale editor must review again. Preserve unsaved notes before reloading.
4. Compare the rollback column with the current values. With no outstanding draft, an administrator can **Restore previous screens**. Verify the earlier text and the new version in Runtime.

## Give an agent draft access

An administrator can create a separate local user in Designer's user
administration panel. Select **DraftAuthor** alone. Use a dedicated account
per author so that the change journal identifies who staged the text. Give
the CLI only that user's credentials. Keep the administrator's session
separate for review and publication.

Start the gateway with `--project` pointing to a script-free project's
`project.toml`. If you also set `--project-store`, it must point to the same
store. A store alone does not select a project for this role.

| Operation | DraftAuthor access |
|---|---|
| Pull published screens | Selected project only. Includes the **complete view trees**, bindings and tag paths. Excludes driver configuration and script source. |
| Review, stage and reconcile | Can read and replace the shared screen draft at the current version and generation. The previous rollback screens are withheld. |
| Discard, publish or roll back | Denied. A Designer or Administrator can discard. Only an Administrator can activate changes. |
| Edit active files, deploy an application, manage accounts, inspect live data, run jobs, acknowledge alarms or operate equipment | Denied through the gateway. |

This role can replace another author's pending text after pulling it. Review
the **whole draft against the published screens** before activating it.
Restrict filesystem access separately. The account rules apply to gateway
requests and cannot prevent direct edits by someone with access to the store.

To reproduce the handoff on a development machine with Node 24 and Chrome,
build the debug binaries and run the isolated pilot from the repository root.

```sh
cargo build --workspace --all-features --locked
node scripts/verify_shared_pilot.ts --draft-browser
```

The pilot uses temporary accounts and a loopback Modbus simulator. An
Operator reloads the original screen after the CLI stages a change. A
separate administrator session compares the staged views with the submitted
views, publishes and rolls back. The pilot checks the Operator's screen after
each reload, the journal actors and zero Modbus writes.

## Pull and stage from the CLI

Use a DraftAuthor, Designer or Administrator account. Set `OWHMI_GATEWAY` to the trusted WebSocket endpoint and inject `OWHMI_TOKEN` into the CLI process. Alternatively, leave the token unset and supply `OWHMI_USER` and `OWHMI_PASSWORD` for a fresh login. Keep credentials out of files, command arguments and transcripts. The authenticated handshake uses a token query parameter, so configure proxies to omit query strings from logs.

Use `wss://` with a DNS name or IPv4 address and platform trust roots. Plain `ws://` requires `127.0.0.1` or `[::1]`, an explicit port and the root path. Credentials, query strings, fragments and redirects are rejected. The CLI limits requests to 1 MiB and replies to 4 MiB, including the full project snapshot.

```powershell
# Supply credentials through the environment before running these commands.
$env:OWHMI_GATEWAY = 'wss://gateway.example.invalid/'
owhmi project pull phase1-demo --out draft.json
# Edit only views in draft.json, then review both comparisons offline.
owhmi project changes draft.json
```

Pull creates a new UTF-8 JSON file and refuses to overwrite an existing path. Treat it as private project data. The version 1 `openwebhmi.screen-draft` contains the endpoint, project ID, published version, editor generation, management flags, `published_views`, `base_views`, `base_id` and editable `views`. When `from_draft` is true the starting point includes another author's staged edits. Preserve all fields except view titles and unbound Label `props.text` in `views`. Keep the file under 8 MiB.

Check `changes` for your edits and `against_published` for the combined effect on the active screens. Both list the view, component, field and before/after text. Confirm the gateway, project, version and generation with the reviewer. The review ID binds the stage action to that baseline and candidate. It is a content check, and gateway permissions still apply.

```powershell
# Use the exact review_id approved for this change.
owhmi project submit draft.json --reviewed APPROVED_ID
owhmi project pull phase1-demo --out verified.json
```

A successful submission returns `action: stage`, `published: false` and a new generation. The local file retains its original baseline. Verify the staged text in the new file or in **Screen revisions**. An administrator separately decides whether to publish.

Failures return JSON and exit status 2. Fix invalid edits (`screen_draft`) or empty changes (`no_changes`) locally. Review again on `review_mismatch`. Check identity and destination on `gateway_auth` or `gateway_mismatch`. On `revision_conflict` or `stage_unconfirmed`, pull to a new file and compare before taking further action. A lost acknowledgement may mean the draft was already staged. Never automatically resubmit.

## Recover an interrupted submission

If the acknowledgement is lost, keep the original file and approved ID. Restore access to the same endpoint and run this read-only check.

```powershell
owhmi project reconcile draft.json --reviewed APPROVED_ID
```

Compare `reviewed_version` and `reviewed_generation` with the current `version` and `generation`. Exit 0 means the observation succeeded. Inspect `status` before deciding what to do.

| Status | What the gateway currently shows | Next action |
|---|---|---|
| `draft_matches` | The exact candidate is staged one generation later with the original published screens and version. Another author could have staged identical text. | Avoid a duplicate submission. Verify the draft in Designer. |
| `baseline_unchanged` | The entire reviewed baseline still matches. An in-flight operation could still finish. | Check again once the connection settles. Require an explicit decision to submit. |
| `diverged` | Another state, including a later publication or rollback, was observed. | Pull a fresh file and review the differences. |

The command never stages, publishes or edits the file. A changed file, a different gateway or missing author permission stops the check.

## Review simultaneous edits in Designer

Choose **Review latest** while your edits are still open. When the draft generation changes, compare original, local and incoming text. Independent edits combine automatically. Choose **Use local** or **Use incoming** for each overlap and **Apply reviewed edits** to update your local copy. **Use latest draft** drops local changes. Only **Stage draft** sends the combined edits. If the published version changed, copy your unsaved text and reopen the project before continuing.

If the connection drops, keep the tab open. Choose **Reconnect** and **Review latest**. On session expiry the editor hides the draft. Choose **Sign in again** with the original account and review the current generation. A replacement account with the same name cannot resume the draft. Unsaved text lives in tab memory and is lost on page reload.

## Agent contract

Use an authenticated WebSocket session. Begin with `project.load` to obtain the complete published views and use the following request to obtain the current editor state.

```json
{"kind":"project.revision","request_id":"review-1","project_id":"phase1-demo","action":"review","version":0,"generation":0,"views":null}
```

Match `project.revision_result` by request and project ID. Stop on an error, a missing response or a version mismatch. A successful state contains the active version, editor generation, draft and previous view arrays (null when absent), and a managed flag. Review ignores the supplied counters. Every mutation requires both counters from the latest reviewed state.

- Designers and administrators can review, stage or discard. For `stage`, send all views in their original order, including unchanged views. Start from the existing draft when present. Preserve IDs, schema, roles, bindings, component trees and other properties. The limit is 128 views and 512 KiB per serialized set. For every other action send null views.
- Show the before and proposed values and request approval for this project, version, generation and action. Only administrators can `publish` or `rollback`. Never retry with newer counters automatically. On conflict or disconnect reload and compare before proceeding.
- Every accepted mutation advances generation. Activation advances the published version and announces each view at that version. Reload the project and verify the complete result. Rollback swaps two screen sets. It cannot reverse commands or external effects.

## Storage and recovery

Use one gateway and one shared project store. Direct file changes, concurrent independent writers and downgrades are unsupported. Older file-only projects start at version zero. Staging preserves the legacy view files. Publication switches the authoritative screen set to SQLite in `_index.sqlite`. A single transaction records the slots, counters and successful change journal with the actor. Errors return to the requester. Failed operations are not persisted in this journal.

Preserve the entire stopped store including SQLite for draft and rollback recovery. A gateway backup exports active artifacts only and aborts if the project version changes during collection. Its compressed archive and the offline simulation JSON both use the .owhmi suffix and are not interchangeable. This release has no full-project publication, script environment preparation, or guaranteed synchronized delivery to disconnected or lagging clients.
