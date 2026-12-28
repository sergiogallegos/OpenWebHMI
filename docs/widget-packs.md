# Widget Packs

OpenWebHMI ships the default v1 component pack plus an opt-in Material Design demo pack.

## Switching Packs

Open the designer Theme module and set `Pack` to `Material Design`. The selection is stored in the project theme artifact as `pack: "material"`. Projects without a pack, or with `pack: null`, continue to render with the default pack.

The runtime reads the theme on load and resolves components through the selected pack. If the selected pack does not implement a component type, the runtime falls back to the default component and logs one warning per missing type.

## Material Demo Coverage

The Material demo styles eight components.

- `Button`
- `ToggleSwitch`
- `NumericInput`
- `Slider`
- `Card`
- `Dropdown`
- `Gauge`
- `Modal`

The other components, including the alarm table, use the default implementation.

## Contract

Both packs share the same property schema and control logic. Material supplies
the appearance for Button, Dropdown, ToggleSwitch, NumericInput and Slider.
Project palette changes apply to the shared surfaces, text, borders and
controls. Custom chart series and configured state colors retain their own
meaning. Test both modes when choosing explicit colors.

## Name and bind operator controls

In Designer, set **Accessible label** to identify the device and action. A
visible button named Start could use `Start demo pump`. Include units for
numeric controls. The [Material demo](../examples/projects/material-demo/views/home.json)
shows all five labels. Existing views with an empty or absent
`accessibleLabel` keep the following defaults.

| Control | Default accessible name | Write destination |
|---|---|---|
| Button | Button | `target` or its binding |
| NumericInput | Numeric input | `tagPath` |
| Slider | Slider input | `tagPath` |
| ToggleSwitch | Toggle switch | `tagPath` |
| Dropdown | Dropdown | `tagPath` |

The `value` binding supplies feedback. Configure the write destination
separately. An absent, empty or whitespace-only destination skips the write.
A project that requires a tag literally named `value` must specify it.

## Keyboard checks

Use a simulation or a disconnected test harness when checking commands.

- Move a release-mode slider with arrow keys, Home, End, Page Up or Page Down.
  Releasing the adjustment key or leaving the control commits a pending edit
  once. Pointer release also commits. Live mode throttles changes and sends a
  pending final value on release. Cancelling a pointer edit discards the draft.
- Tab to a switch and press Space. Its checked state follows the displayed
  value. A command alone cannot confirm equipment feedback.
- Tab to the alarm selection button inside the Alarm column and press Enter
  or Space. Clicking anywhere in the row selects it too. Check the details
  before taking action. Acknowledgment remains a separate permission-checked
  operation.
