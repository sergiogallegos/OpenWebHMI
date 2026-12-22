# OpenWebHMI station generation brief

Read the [design system](README.md), [existing principles](principles.md) and [worked station example](station-example.md). Follow the repository and applicable app or package instructions for implementation.

## Inputs

Identify the operator task, station, source of truth, intended role and target viewport. Inspect the actual project view, logical paths, data types, units, quality, action policy and feedback. Mark missing information explicitly. Keep unverified controls read-only.

## Generate

Choose a [screen template](templates.md). Check the [component specifications](components.md) for each kind, including unavailable states and acceptance checks. Run `python scripts/test_component_catalog.py` when updating the catalog, templates or registry.

- Use one **Compact** layout at 1920 × 1080 with responsive reflow. Use [station tokens](../../packages/component-library/src/station-tokens.json) and the [OpenWebHMI palette](../../packages/component-library/src/project-palettes.json). Preserve the existing header, full-height blue rail, work area, equal-size commands and status strip.
- Keep state, icon and text together at the upper left. Use white line icons with short labels, tabular values, neutral surfaces and at least 48 × 48 px touch targets. Preserve visible keyboard focus. Avoid color-only signals and hover-only instructions.
- Compose [registered kinds](../../packages/component-library/src/registry.ts) with unique IDs. Match page names to child order. Use `MachineCommand` with existing action IDs, actual and permitted bindings. Keep simulated controls out of connected views.
- Show connection quality, blocked reasons, pending requests and actual feedback independently. Distinguish acknowledgement, cause clearing, reset and restart. Show missing data separately from zero or false.
- Label units, source, part, reporting window and simulated data. Leave OEE neutral until the owner supplies thresholds. Never fabricate controller behavior, alarm history, authorization or safety claims.
- Keep OEM changes to approved assets, labels, theme values and verified mappings. Preserve state semantics and command policy.

## Verify and return

Use the [review sequence](README.md#6-agent-instructions). Test operator and viewer, running, stopped, faulted, unavailable and recovery paths. Inspect Full HD, tablet and phone layouts in a browser. Return edited files, binding assumptions, screenshots, commands run, results and untested conditions. Keep deployment and equipment writes separate from screen authoring.
