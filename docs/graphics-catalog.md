# Graphics catalog

The catalog includes 42 graphics. Follow [component authoring](component-authoring.md) to build and inspect the PressureBadge example, edit a binding and preview a checked package.

Open Designer and select **Graphics catalog** before signing in. To run locally after installing workspace dependencies, use `pnpm --dir apps/designer exec vite --host 127.0.0.1` and append `/?graphics` to the printed address. Search by purpose, kind, access or binding. Select a graphic to inspect its default design preview, properties, binding names and starter view JSON. The preview has no gateway session. Some graphics require children, data or an open state to show content.

To start a machine directly, select a light **Project palette**, then **New machine with …**. This opens the offline six-page wizard in the selected style. The highlighted component is a preview and is not inserted automatically. See [downloadable starters](machine-profiles.md#catalog-starters).

In the project view editor, **Add child** uses the same categories. ModeSelector accepts MachineCommand children. CommandBar accepts MachineCommand and ModeSelector. Some layouts require specific slot order. See [machine profiles](machine-profiles.md) and the [sample authoring rules](../examples/projects/automated-cell-1/AGENTS.md).

![Designer graphics catalog with MachineCommand selected](../apps/website/public/screenshots/designer-graphics-catalog.png)

## From a specification to a screen

Start with the [machine description and CLI walkthrough](agent-projects.md) if you use a coding agent. Keep station names, units, tag paths, command permissions and expected fault behavior in the project repository. Use **Preview project** to inspect the generated simulation. To revise that snapshot, [edit and validate the source](agent-edits.md) and generate another preview.

### Edit by hand

1. Open **Graphics catalog** and search for `permissive`. Select **MachineCommand** to inspect its feedback and permission bindings. **New machine** starts a profile with your palette. Insert components separately.
2. In the [wizard](machine-profiles.md), choose Offline for a simulation or Rockwell for monitoring. Review the pages and export the files. Other drivers require their own project configuration. See the [OPC UA example](../examples/projects/cooling-plant/README.md).
3. To edit a gateway view, connect Designer to a disposable test project with edit access. Select a view and a Container. Use **Add child** to add a ValueDisplay. Select it, set the available properties and bind the value to an existing numeric tag. Compare its preview with the source value. The tag browser lists existing tags. Define new tags in the project configuration.
4. Adjust the font family and base font size in the theme editor. Check the longest label and smallest target screen. The component tree controls order and nesting. The editor does not offer freeform drag-and-drop or a universal per-widget font control.
5. Check the save status and screen revisions. Connected edits save to the selected gateway. Keep development separate from production. Follow the project's deployment guide for the target gateway.

The offline snapshot, wizard profile and connected view serve different purposes. A snapshot cannot currently round-trip manual edits back into the agent specification. Record reviewed changes in the source before regenerating.

## Choosing a graphic

| Operator intent | Start with | Important behavior |
|---|---|---|
| Display shift count or yield | KpiCard | Supply a numeric binding, unit and precision. |
| Explain a blocked start | PermissiveList | Provide Boolean paths and labels in the same order. |
| Request a machine action | MachineCommand | Use a configured action ID and independent permitted and actual feedback. |
| Set an ordinary authorized tag | Button | Provide a target and typed writeValue. Review the write separately from its visual style. |
| Compare inspection results | InspectionTable | Supply rows from the application and identify the observation window. |
| Identify a station | MachineLayout or Image | Supply approved artwork. Use alternative text for an Image. |

The [machine-readable catalog](../packages/component-library/src/graphics.json) describes each registered kind. Access describes the component's capabilities. Containers can include children with different capabilities. The gateway enforces authorization. A display can navigate or refresh a frame. A `tag-write` control can write a tag, `command` requests an action, `command-group` hosts those controls, and `acknowledge` can acknowledge alarms.

## Agent workflow

Compare 13 operator layouts in [Automated Cell 1](https://openwebhmi.com/play/). Use the theme menu to change the displayed instruments without resetting the simulation. Choose from 13 project palettes. For a neutral industrial display, follow the [Process palette and operator review guide](process-display.md). OpenWebHMI remains the default.

From the repository root, use Python 3.11+.

```sh
python3 scripts/graphics.py search
python3 scripts/graphics.py search permissive
python3 scripts/graphics.py search tag-write
python3 scripts/graphics.py palettes
python3 scripts/graphics.py export Fern ../my-cell/theme/theme.json --mode light
```

The export creates a new file and refuses to overwrite an existing one. For an existing project, export to a scratch directory first. Diff both modes and preserve the project's widget pack and intentional overrides. The [palette definitions](../packages/component-library/src/project-palettes.json) are complete theme artifacts. The [registry](../packages/component-library/src/registry.ts) resolves kinds to implementations. Read the definition's defaultProps, propsSchema and bindableProps before editing view JSON. Copy a graphic's starter JSON with a unique ID and resolve paths against the project's inventory. Validate the actual binding types and quality behavior.

Example prompt for a coding agent

> Read AGENTS.md, docs/graphics-catalog.md and docs/theme-editor.md. In my application, prepare the Fern palette and my approved logo. Find the appropriate component for displaying the drive permissives. Use the existing tag contract and report unresolved bindings. Preserve command permissions and the widget pack. Preview both modes with normal, missing and faulted values. Show the diff and test evidence. Leave the official examples unchanged. Stay offline and do not deploy.

## Simulation faceplates

A DeviceCard with `simulationTag` displays the proposed feedback name in an expandable panel in simulation. Bind `healthy` to a BOOL. The [assembly example](../examples/authoring/assembly.preview.json) uses `HMI_feed_Running` for the feed motor, with Run motor and Stop motor MachineCommand children. Each action has its own permitted and actual bindings. Only MachineCommand children appear inside the panel. Missing, bad or disconnected feedback hides the commands. A card without commands shows feedback only. Outside simulation the card retains its ordinary status and detail navigation.

Generate the complete structure using the [offline agent guide](agent-projects.md#check-a-device-faceplate). The proposed tag is display metadata. Never use it as a write path.

## Contributing a graphic

1. Define the operator's question and the expected state, units, input types, action, permissions and failure behavior. Check for an existing kind first. For a reusable arrangement of existing components, export a [widget](widget-export-import.md).
2. For a new built-in kind, add a typed definition under `packages/component-library/src/components/`. Include a stable kind, defaultProps, propsSchema, bindableProps and Render. Keep defaults serializable. Reuse CSS variables with fallbacks. Provide keyboard behavior, readable labels and a non-color cue for every operational state.
3. Register it in `registry.ts`, export it from `index.ts`, and add its matching key in `graphics.json`. Include group, purpose and access. Explain why an operator needs the graphic and disclose any side effect. The catalog derives the schema and preview from the definition.
4. Document an example configuration, normal and disconnected behavior, required children, supported data and limitations. For new writes or commands, follow the [command contract](machine-commands.md). A design preview must never issue writes.
5. Extend the nearest component and Designer tests, including invalid or stale data, disabled states, and any allowed write. Verify catalog coverage, import/export, keyboard operation and both modes at the intended screen size. Add a numbered smoke step to the [Designer checklist](../apps/designer/README.md).
6. Run `pnpm -r typecheck`, `pnpm -r test`, `pnpm -r build`, and `python3 -m unittest discover -s scripts -p test_graphics.py`. Record actual validation and remaining limitations. Register any redistributable artwork in the asset inventory with provenance and licensing. Keep customer assets in their application.
