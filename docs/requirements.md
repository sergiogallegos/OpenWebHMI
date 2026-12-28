# From requirements to a local HMI or SCADA preview

Start with one decision an operator needs to make. Write a short brief, choose a reference project and define a test that shows whether the result is useful. [Edit the structured input by hand or with an agent](engineering.md). Keep the brief beside the editable source so the next engineer can reproduce the decision.

## Copy this project brief

Save a copy as `requirements.md` in your own project. Replace the example values. This is input for a person or coding agent. The CLI accepts a structured specification.

| Question | Example answer |
| --- | --- |
| What needs to change? | A shift lead needs to distinguish an isolated reject from a decline in quality. |
| Which equipment and signals? | Loading and inspection stations. Use simulated part IDs, outcomes and shift totals. Record the source, type, units and valid range for each signal. |
| Which controller and driver? | CompactLogix 5069-L330ERM, EtherNet/IP. Mapping is proposed until reviewed against the approved tag list. |
| What should the operator see? | Sky Light, Compact, 1920 × 1080 touch panel. Show shift yield beside the last 35 inspections. Label the two time windows. |
| What may the user do? | View results only. Preserve existing permissions and interlocks. No new writes. |
| What happens when data goes stale? | Mark results unavailable and retain the last valid timestamp. Never count missing results as passes. |
| How will we accept the change? | With 34 passes and one reject, recent yield reads 97.1%. A missing sample is visibly flagged. Shift totals stay independent. |
| Where does the first run happen? | Local simulation. Return a screenshot, test results, changed files and unresolved mappings. |

For process SCADA, replace the part example with a monitoring question. In [North Loop](https://openwebhmi.com/cooling/), compare TT-201 supply and TT-202 return in °C. Simulate high supply, check the 22 °C limit and confirm the return to normal in Events. Record the OPC UA node IDs and quality expectations separately.

For a packaging example, try the [PackML Carton Cell](https://openwebhmi.com/packml/). Record the expected unit state, operating mode, seal result and discharge counts. Check a normal carton and a missing seal in the browser. Use the [ADS guide](../examples/projects/packml-ads/README.md) for read-only monitoring of a local TwinCAT simulation.

## Generate from a structured brief

The CLI accepts a versioned JSON brief. A coding agent can translate your Markdown requirements into this format. Start from [assembly.requirements.json](../examples/authoring/assembly.requirements.json). The example generates the same machine as [assembly.json](../examples/authoring/assembly.json) with additional review information outside the project.

> Read docs/requirements.md and my requirements.md. Inspect the requirements_schema from the OpenWebHMI project catalog. Adapt examples/authoring/assembly.requirements.json in a fresh local workspace. Preserve existing IDs, use only addresses from my approved signal list and flag unsupported requirements separately. Return the plan and unmapped devices. Generate the offline project, validate it, export a Designer preview and record each observed acceptance result. Keep the PLC disconnected and leave deployment to a separate review.

Run from the repository root. These commands work in a POSIX shell or PowerShell 7.4+ with the repository’s Rust toolchain installed. On Windows the executable is `target/debug/owhmi.exe`. Use a new project directory each time and keep reports outside it.

```sh
cargo build --locked -p openwebhmi-cli
target/debug/owhmi project catalog > target/catalog.json
target/debug/owhmi project plan --requirements examples/authoring/assembly.requirements.json > target/plan.json
target/debug/owhmi project init target/assembly-draft --requirements examples/authoring/assembly.requirements.json > target/generated.json
target/debug/owhmi project validate target/assembly-draft
target/debug/owhmi project preview target/assembly-draft > target/assembly-draft.preview.json
```

Check each exit code before continuing. Exit code 2 returns a JSON error with a code, file and message. The plan command writes only to standard output. Compare `plan.json` and `generated.json` before accepting the output. For the same generator and unchanged brief, they should match.

### Review reported simulation results

Create a new evidence file for the selected draft and brief. The CLI verifies that the brief generates the selected project revision and refuses to replace an existing file. Keep the project directory, brief and evidence separate.

```sh
target/debug/owhmi project evidence target/assembly-draft --requirements examples/authoring/assembly.requirements.json --out target/results.json
target/debug/owhmi project review target/assembly-draft --requirements examples/authoring/assembly.requirements.json --evidence target/results.json
```

Ask your agent to run the preview checks, preserve each nested `check`, and fill in only the outer `status` and `observed` fields for each result. Use `passed` or `failed` with a specific observation of 1–512 characters. Leave unperformed checks as `not_run` with empty text. Run review again after recording the observations.

Review rejects stale revisions and missing, reordered or altered checks. By default, valid reports exit zero even if a check failed. Read `outcome` for `failed`, `incomplete` or `passed` and examine `unmapped_devices` separately. These are reported observations. The CLI cannot verify that the person or agent actually ran the checks. No result authorizes deployment.

For CI, request either or both conditions explicitly.

```sh
target/debug/owhmi project review target/assembly-draft --requirements examples/authoring/assembly.requirements.json --evidence target/results.json --require-passed --require-mapped
```

- `--require-passed` requires every check to report a pass with an observation.
- `--require-mapped` requires a proposed address for every device. Verify actual controller names, types and behavior separately. Never invent an address to satisfy the check.

An unmet condition returns exit 2 with `code` set to `review_blocked`. The response retains both revisions, the observations and unmapped paths. A fresh example returns `"blockers":["incomplete","unmapped_devices"]` with seven unmapped devices. Invalid or stale evidence returns `evidence` before these checks run.

### What the schema covers

| Input | Meaning |
| --- | --- |
| `schema_version`, `name`, `palette` | Use version 1, a short machine name and a case-sensitive palette from `project catalog`. This workflow generates Light with operator pages enabled. |
| `goal` | One operator outcome. The CLI retains the text for review. It does not interpret prose as control logic. |
| `controller` | Record `model` and a proposed `driver` from `ethernet_ip`, `opc_ua`, `ads`, `modbus` or `mqtt`. These fields do not configure a connection. |
| `stations` | Use 1–6 stations with 1–12 devices each. Choose motor, vfd, cylinder, sensor, valve or camera. See the [two-drive simulation](agent-projects.md#simulate-two-variable-frequency-drives). Keep station and device IDs globally unique. |
| `faceplates` | Optional. Enable expandable device cards and simulated manual controls with `true`. |
| `sources` | Optional list of device IDs and proposed read-only BOOL addresses. Omit unknown addresses. Use one entry per mapped device. No credentials. |
| `acceptance` | Supply 1–128 device checks with `device_id`, `action` and `expected`. Each device must exist in the brief. |

The CLI validates the document and cross-references. A proposed address is an unverified string. Check type, controller compatibility and access separately. The generated `mapping.json` contains simulation suggestions. Physical addresses remain in the brief and report. The generator creates no live drivers and enables no scripts.

### Read the plan and verify the preview

The assembly example has seven pages and eight simulated inputs. Only the feed motor has a proposed address. The other seven paths appear in `unmapped_devices`. The report links each check to the corresponding input and marks it `not_run`. A successful plan verifies the structure only.

Start [Designer](agent-projects.md#try-the-sample), choose **Preview project** and open `target/assembly-draft.preview.json`. Use the local simulation.

1. Start and stop the simulation. Select Manual, open Loading and expand Feed motor. Press Run motor and confirm Running. Press Stop motor to release it.
2. Expand Clamp cylinder. Extend and retract it. Check for Extended followed by Retracted.
3. Save actual observations, failures and a screenshot alongside the plan. Keep both revision IDs with this evidence.

![Generated assembly preview showing manual feed motor feedback](../apps/website/public/screenshots/requirements-preview.png)

`requirements_revision` identifies the normalized brief. `revision` identifies the generated simulation files. A changed goal or controller address changes the first ID even when the simulation is identical. A palette or layout change affects both. Re-run the plan after changes, generate into a fresh folder and use the [diff workflow](agent-edits.md) before replacing a reviewed draft.

For process measurements, a complete PackML state machine or a live connection, use the appropriate kit and record the unsupported parts of the brief. The station generator does not synthesize PLC logic or deliver the demo-specific applications.

## Engineering workflow

1. **Write the requirements.** Use the table above. Give your agent only approved project material. Keep credentials and private plant details out of shared prompts.
2. **Pick a reference.** [Download a kit](https://openwebhmi.com/#agent-prompts) to run a simulation, or use the [theme catalog](https://openwebhmi.com/#palettes) to adapt an editable project. A kit's offline HTML runs the demo. A catalog starter is a six-page machine profile. Neither contains a complete editable copy of the demo logic.
3. **Generate a first draft.** For the experimental station generator, follow the [CLI walkthrough](agent-projects.md). Translate the brief into a copy of [assembly.requirements.json](../examples/authoring/assembly.requirements.json), validate it and export the preview. Track unsupported requirements separately. The generator covers a station simulation. Use the [cooling plant source](../examples/projects/cooling-plant/README.md) for SCADA work.
4. **Simulate and test.** Open the snapshot in Designer under **Preview project**, or run the kit locally. Record the expected and observed values for each acceptance check. Distinguish simulated evidence from tests on hardware.
5. **Revise and review.** Ask for a diff and repeat the checks. Use the [agent edit guide](agent-edits.md) for supported changes or [Designer](graphics-catalog.md) for manual work on a test project. Connected edits save to that gateway. A preview snapshot does not synchronize edits back to the specification.
6. **Approve deployment separately.** Follow the selected kit's `DEPLOY.md`. Confirm the target, backup and recovery plan, tag mapping, permissions and test scope with the responsible engineer. A reviewed source change alone grants no permission to connect or deploy.

## Try a theme change

> Use the Sky theme to update my existing OpenWebHMI inspection project. Read requirements.md and inspect the editable source. Compare https://openwebhmi.com/play/?theme=Sky with https://openwebhmi.com/starters/sky-light.profile.json. Preserve my IDs, tags, commands and permissions. Show shift yield beside the latest 35 inspections using existing data. Flag any missing bindings or unsupported features. Test the acceptance cases locally with simulated data. Return the diff, screenshots and outstanding questions. Do not connect to equipment or deploy.

The intended workflow supports one project editable by developers, agents and Designer. Shared round-trip editing and integrated publishing are [planned](planning/agent-authoring.md). Today the project specification, Designer profile and preview snapshot have different formats.
