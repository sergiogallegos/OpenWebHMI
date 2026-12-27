# Engineer an HMI from source

Start with a text file in your editor. A coding agent can work on the same file and run the same checks. You can reproduce the example below without an AI account, a gateway or a PLC.

The CLI supports the assembly example below and a [three-pump transfer simulation](pump-station.md) with automated browser checks, a Python report and local rollback. For process SCADA, use [North Loop](../examples/projects/cooling-plant/README.md) as a worked example of measurements, trends and events. The generator cannot turn an arbitrary plant description into a commissioned system.

For a connected, script-free project, [pull and stage screen text](screen-revisions.md#pull-and-stage-from-the-cli). Back up first because the initial draft blocks ordinary saves. After a lost reply use [read-only reconciliation](screen-revisions.md#recover-an-interrupted-submission) before deciding whether another submission is needed.

## Make one change by hand

Copy [the assembly brief](../examples/authoring/assembly.requirements.json) to a working directory. Change the feed motor label to “Infeed conveyor” and keep its ID `feed`. The proposed feedback mapping and acceptance check refer to that ID. Preserve the original for comparison.

The following POSIX commands run from a source checkout with the pinned Rust toolchain. For PowerShell and the evidence template, see [requirements](requirements.md#generate-from-a-structured-brief).

```sh
cargo build --locked -p openwebhmi-cli
cli=target/debug/owhmi
work=$(mktemp -d)
cp examples/authoring/assembly.requirements.json "$work/brief.json"
# Edit the copy before continuing.
"$cli" --help
"$cli" project catalog > "$work/catalog.json"
"$cli" project plan --requirements "$work/brief.json" > "$work/plan.json"
"$cli" project init "$work/candidate" --requirements "$work/brief.json" > "$work/generated.json"
"$cli" project validate "$work/candidate"
"$cli" project preview "$work/candidate" > "$work/preview.json"
"$cli" project evidence "$work/candidate" --requirements "$work/brief.json" --out "$work/results.json"
```

Check each exit code. Inspect the catalog for allowed device kinds and compare the plan with the generated result. The sample leaves seven devices unmapped. Keep them visible for engineering review. Editing the brief and regenerating into a fresh directory preserves the prior candidate. Arbitrary changes to generated files do not flow back into the brief.

For a team checkout, [create a standalone workspace](agent-projects.md#create-a-standalone-workspace). Keep the matching brief with the team after checking it for private controller details. Use [review conditions](requirements.md#review-reported-simulation-results) to stop CI on incomplete observations or missing proposed mappings.

## Ask an agent to do the same work

> Follow docs/engineering.md and examples/authoring/AGENTS.md. Change the feed motor label to Infeed conveyor in a separate copy. Preserve the device ID and proposed feedback. Return the source diff, both revision IDs, validation results and unmapped devices. If the browser is available, exercise the two manual checks in simulation and capture the resulting screen. Mark every skipped check as not_run. Stop before connecting to a gateway, running project scripts or deploying.

## Inspect what changed

1. Open the exported snapshot under [Preview project](agent-projects.md#try-the-sample) or [run the browser checker](agent-projects.md#verify-the-rendered-machine) against the reviewed revision. Confirm that the new label fits on the Loading page. A preview export alone provides no evidence of the rendered layout.
2. In simulation, stop the machine, select Manual and run the feed motor. Check Running feedback. Stop the motor before extending and retracting the clamp. Record the visible results and any discrepancies.
3. Use [project review](requirements.md#review-reported-simulation-results) with the edited brief, candidate and observations. Inspect the reported outcome even when the command succeeds. Keep screenshots and results with both revision IDs.
4. For another iteration, use [candidate edits and comparison](agent-edits.md). Review changed permissions, addresses and actions separately from presentation changes.
5. If the engineer and agent both changed the same starting project, [merge the saved revisions](agent-edits.md#merge-saved-revisions). Review the merged result against the latest engineering revision.

## Extend a gateway project with Python

Use ordinary Python files and [the current CPython API](../crates/scripting/README.md). Register handlers in a separate trusted gateway project. Use the [managed Python release workflow](python-environments.md) to check scripts, prepare local wheels and pin the worker environment to a source revision on Linux. Publish compatible changes using the [Linux live Python CLI](python-environments.md#publish-and-roll-back-live-on-linux). Use [named application jobs](python-on-demand.md#configure-a-job-catalog) for authenticated operator calculations with [typed inputs](python-on-demand.md#declare-typed-job-parameters) and [searchable run history](python-on-demand.md#search-private-job-history). Set [project calculation limits](python-capacity.md#configure-calculation-limits) and verify the effective worker budget through the administrator CLI. Use [scheduled Python jobs](python-jobs.md) for background processing and test them explicitly with mock readings. Use [bounded Python reports](python-reports.md) to test a read-only calculation with mock tags and retrieve CSV and PDF from the gateway. Use [named SQLite connections](python-databases.md) to record and report simulated batches on Linux. Use the [offline maintenance CLI](python-databases.md#offline-backup) to back up, prune or restore one connection. Generated station previews do not exercise gateway scripts. Keep calculations independent of the gateway so they can be tested with fixed inputs. Review dependencies and any requested writes before enabling a worker.

## Release and maintain a revision

- **Today** you can [rehearse package selection and rollback](offline-packages.md) in a local directory. Use [gateway screen revisions](screen-revisions.md) for presentation changes or the [deployment CLI](application-deployment.md) to review screen text, alarm limits and tag history together. The [Modbus monitor](application-deployment.md#deploy-read-only-modbus-mappings) also allows compatible input swaps and polling changes. Connected Designer saves can affect the selected gateway. Keep experiments on a test instance.
- **For a fault** record the project revision, observed time, affected screen, signal quality and last known good value. Remove credentials and private site details before sharing evidence. Reproduce the symptom in a local fixture, add a failing check, correct the source and rerun it. Preserve the original evidence.
- **Planned** full project publication will require a reviewed revision, an authorized target, readiness checks and rollback. A Git merge, a successful simulation or an agent response grants no deployment or controller authority.

See the [v1 engineering priorities](roadmap.md#engineering-priorities) and [acceptance scenario](planning/agent-authoring.md#pump-screen-acceptance-scenario).
