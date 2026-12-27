# Publish and recover screen text

This experimental workflow updates view titles and static Label text across an existing, script-free gateway project. Use a disposable copy for evaluation. It does not import the offline simulation package or activate a new machine configuration.

**Back up before staging.** The first draft blocks ordinary saves, deletes and replacement imports for the whole project. Discarding it before the first publication restores legacy editing. Once published, the project remains revision-controlled in this store. Use a gateway backup restored to a separate, empty store to resume legacy editing. Keep the original store until you have verified the restore.

For a combined screen, alarm and history edit, use [application deployment](application-deployment.md). Both workflows share a version and generation. Resolve the screen draft first. The screen-only client cannot manage an application draft or a published application.

## Try it with two sessions

1. Use a local authenticated gateway with an existing schema 1 project in its project store. The current Designer opens `phase1-demo`. Use a copy without scripts or real device connections. Point Runtime at the same gateway and open the home view.
2. In Designer select **Screen revisions**, then **Review latest**. Check the published text and generation. Edit a title or unbound Label and choose **Stage draft**. The comparison screen renders text fields only. Confirm Runtime still shows the published values.
3. In a second Designer session review the draft. Verify each proposed value. Administrators can **Publish draft**. Confirm the open Runtime updates. A stale editor must review again. Preserve unsaved notes before reloading.
4. Compare the rollback column with the current values. With no outstanding draft, an administrator can **Restore previous screens**. Verify the earlier text and the new version in Runtime.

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
