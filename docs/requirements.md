# From requirements to a local HMI or SCADA preview

Start with one decision an operator needs to make. Give your coding agent a short brief, a reference project and a test that shows whether the result is useful. Keep the brief beside the editable source so the next engineer can reproduce the decision.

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

## Engineering workflow

1. **Write the requirements.** Use the table above. Give your agent only approved project material. Keep credentials and private plant details out of shared prompts.
2. **Pick a reference.** [Download a kit](https://openwebhmi.com/#agent-prompts) to run a simulation, or use the [theme catalog](https://openwebhmi.com/#palettes) to adapt an editable project. A kit's offline HTML runs the demo. A catalog starter is a six-page machine profile. Neither contains a complete editable copy of the demo logic.
3. **Generate a first draft.** For the experimental station generator, follow the [CLI walkthrough](agent-projects.md). Translate the brief into a copy of [assembly.json](../examples/authoring/assembly.json), validate it and export the preview. Track unsupported requirements separately. The generator covers a station simulation. Use the [cooling plant source](../examples/projects/cooling-plant/README.md) for SCADA work.
4. **Simulate and test.** Open the snapshot in Designer under **Preview project**, or run the kit locally. Record the expected and observed values for each acceptance check. Distinguish simulated evidence from tests on hardware.
5. **Revise and review.** Ask for a diff and repeat the checks. Use the [agent edit guide](agent-edits.md) for supported changes or [Designer](graphics-catalog.md) for manual work on a test project. Connected edits save to that gateway. A preview snapshot does not synchronize edits back to the specification.
6. **Approve deployment separately.** Follow the selected kit's `DEPLOY.md`. Confirm the target, backup and recovery plan, tag mapping, permissions and test scope with the responsible engineer. A reviewed source change alone grants no permission to connect or deploy.

## Try a theme change

> Use the Sky theme to update my existing OpenWebHMI inspection project. Read requirements.md and inspect the editable source. Compare https://openwebhmi.com/play/?theme=Sky with https://openwebhmi.com/starters/sky-light.profile.json. Preserve my IDs, tags, commands and permissions. Show shift yield beside the latest 35 inspections using existing data. Flag any missing bindings or unsupported features. Test the acceptance cases locally with simulated data. Return the diff, screenshots and outstanding questions. Do not connect to equipment or deploy.

The intended workflow supports one project editable by developers, agents and Designer. Shared round-trip editing and integrated publishing are [planned](planning/agent-authoring.md). Today the project specification, Designer profile and preview snapshot have different formats.
