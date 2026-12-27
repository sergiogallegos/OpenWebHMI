# Publish a reviewed application revision

Use [the deployment CLI](../scripts/deploy.ts) with a disposable, authenticated gateway running an existing script-free schema 1 project. This experimental Linux workflow changes a screen, alarm limits and recording policies in one saved revision. The gateway keeps its existing drivers and control paths.

To see it without supplying credentials, run the [Clearwater gateway check](pump-station.md#verify-a-selection-on-a-local-gateway). It creates a private store, starts a loopback Modbus simulator and gateway, and exercises the CLI and browser. Only that disposable test automatically approves its own changes.

## Check compatibility first

- Start the gateway with `--project` pointing to the project's `project.toml`. The store must match the parent of the project directory. Use one gateway and one writer for the store. The deployment API requires an authenticated Administrator for every operation.
- Preserve the entire stopped store, including `_index.sqlite`, before the first deployment. Resolve any [screen-only draft](screen-revisions.md) first. A deployment draft blocks legacy editing and the screen-only API. Discarding it restores the earlier editing mode. Publishing moves the project permanently to application revisions in this store, including after rollback.
- Use a test installation. Review the effect on alarms and recording with the responsible operator. Reloading alarm definitions restarts evaluation for affected paths. Plan for changes to alarm state and sampling continuity. Existing device connections stay live.
- Use the repository Node toolchain. Provide `OWHMI_GATEWAY`, `OWHMI_USER` and `OWHMI_PASSWORD` to the process through your local secret manager. Use a trusted `wss://` endpoint or `ws://127.0.0.1` with the assigned port on a private test host. Keep credentials out of arguments, URLs, source files and captured evidence. The plan contains project data. Store it privately.

## Review, stage and publish

Run from the repository root. Replace `clearwater` with the active gateway project ID. Use a fresh working directory.

```sh
work=$(mktemp -d)
node scripts/deploy.ts clearwater review > "$work/review.json"
python3 -c 'import json,sys;print(json.dumps(json.load(open(sys.argv[1]))["active"],indent=2))' "$work/review.json" > "$work/application.json"
```

Edit the application in a code editor or with an agent. Preserve all three ordered arrays. The gateway checks the candidate and the current version before returning a plan. It checks them again on stage.

| Resource | Supported edit |
|---|---|
| `views` | Change titles or static, unbound Label text. Preserve IDs, structure, roles and bindings. |
| `alarms` | Change numeric `threshold` on existing high or low limits. Preserve alarm IDs, priority, acknowledgement policy, enabled state and tag paths. |
| `tags` | Add or replace `history` with both `rate_ms` and `deadband`. Use a positive integer and a nonnegative number, or null for each default. Remove the history field to stop recording. Keep addresses and driver IDs fixed. |

For the Clearwater fixture, change the diagnostics title to **Pressure inspection**, lower the high limit to 310 kPa and add `"history": {"rate_ms": 1, "deadband": 0.1}` to `transfer/header/flow`. These settings are for the synthetic test only. The prepared application is limited to 1 MiB and its views to 128 entries and 512 KiB. Keep the input file within 1 MiB. Driver configuration, project metadata, scripts, themes, machine command policies and gateway credentials are outside the application.

```sh
node scripts/deploy.ts clearwater stage "$work/application.json"
```

Inspect the endpoint, account, project, version, generation, active application, any existing draft and candidate. Staging replaces the draft. Obtain explicit approval for the exact plan before supplying its `review_id`. Stop after staging to verify that Runtime still shows the active version.

```sh
node scripts/deploy.ts clearwater stage "$work/application.json" --reviewed STAGE_ID
node scripts/deploy.ts clearwater publish
```

Compare `state.draft` with `active` and review the prior rollback slot that will be replaced. Use the new publication plan's ID only after approval. The CLI reloads the active configuration and checks it against the reviewed draft.

```sh
node scripts/deploy.ts clearwater publish --reviewed PUBLISH_ID
node scripts/deploy.ts clearwater review
```

Verify the live screen, tag quality, alarm behavior and new history separately. A successful reply confirms persistence. Browser and service updates are asynchronous. Do not infer that every subscriber has switched. A review ID detects a changed plan. Authentication and the gateway's version checks enforce access.

## Discard or recover

Run `discard` to plan removal of an unpublished draft. Run `rollback` with no draft to plan a swap with the previous application. Check the plan, get approval and repeat the chosen command with its own `--reviewed ID`. A swap advances the version again. It cannot undo recorded events, recover missed samples or reverse external effects.

On rejection, timeout or disconnect, stop and review the live project again. A lost reply can follow a successful commit. Never retry with fresh counters automatically. Preserve the original store for recovery. A project backup exports the active application only. Restore it to a separate empty store and verify the result before use. Direct file edits, downgrades and concurrent gateway processes sharing a store are unsupported.

## Agent and wire contract

Send `project.deploy` with `request_id`, `project_id`, `action`, `version`, `generation` and `application`. Match both IDs in `project.deploy_result`. Reject errors and missing state. See [paired protocol types](../packages/protocol-ts/src/index.ts).

- `review` with null application returns the editor state. Read `project.load` at the same version for the active application. A review with an application validates it against both counters without staging.
- `stage` requires the complete application. `publish`, `discard` and `rollback` take null. Every mutation checks both counters, advances generation and journals the successful action with the actor. Activation also advances the project version. The draft, previous application, active application and journal change together in SQLite.
- The server owns a single revision sequence shared with screen-only changes. There is no upload of a simulation package, driver hot swap, Python preparation or automatic deployment from Git.
