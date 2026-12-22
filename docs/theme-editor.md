# Theme Editor

The [Compact station design system](design/README.md) defines the HMI frame and status colors. The project theme controls palette and presentation. The station has one layout with responsive adjustments for smaller panels.

The Designer Theme panel edits one project-level theme stored as the `theme` artifact. The runtime loads that artifact when a project view opens and injects CSS variables into a single `openwebhmi-project-theme` style block.

The editable variables are:

| Variable | Theme field |
|---|---|
| `--primary-color` | `primary_color` |
| `--secondary-color` | `secondary_color` |
| `--background` | `background` |
| `--surface` | `surface` |
| `--text-primary` | `text_primary` |
| `--text-secondary` | `text_secondary` |
| `--accent` | `accent` |
| `--error` | `error` |
| `--warning` | `warning` |
| `--font-family` | `font_family` |
| `--font-size-base` | `font_size_base` |
| `--spacing-unit` | `spacing_unit` |
| `--border-radius` | `border_radius` |

The artifact stores separate `light` and `dark` variable sets plus the active `mode`. Designer previews leave the browser's runtime preference untouched. A pre-existing `openwebhmi.themeMode` browser override takes precedence at runtime.

Components should consume these variables with CSS fallbacks, for example:

```ts
background: "var(--primary-color, #1f4e79)"
```

Custom variables are a code-level extension for now: add the variable to `packages/protocol-ts/src/theme.ts`, add the matching Rust project-store type field, then consume it from component styles.

## Project palettes and logos

**OpenWebHMI** is the default for new machine exports and for the Designer Theme editor when there is no saved theme. The official demo and documentation keep their existing appearance. An unthemed runtime continues to use its legacy fallbacks. Default light colors include blue `#008cc2`, canvas `#f5f7fa`, white `#ffffff`, text `#0a0e1a`, muted text `#4a5568` and accent `#00658e`. The dark accent is `#65d1fa`. Blue HMI buttons use white labels and icons. Large desktop navigation and Start use the brand blue. Compact buttons and selected modes use `#0079a9` for contrast. Stop and alarms retain their own colors. Green indicates healthy signals and positive feedback.

| Palette | Appearance |
|---|---|
| OpenWebHMI | Blue navigation highlight, white panels and a light gray canvas |
| Sky | Blue and cool gray with tight corners |
| Lime | Cyan navigation with a lime accent |
| Steel | Charcoal navigation and square corners |
| Slate | Navy, slate and a yellow-green accent |
| Glacier | Pale ice surfaces and blue-gray navigation |
| Harbor | Deep blue navigation and a near-white canvas |
| Tide | Deep ocean surfaces and cyan accents, starting in dark mode |
| Reef | Teal with pale gray navigation and rounded corners |
| Cobalt | Blue with neutral surfaces and graphite dark mode |
| Fern | Green controls on white and mint surfaces |
| Sun | Amber accents and warm brown navigation |
| [Process](process-display.md) | Neutral surfaces, blue readings and labeled abnormal states |

Keep `"presentation": "process"` in exported Process themes to retain the shared display rules. Review custom graphics separately.

See the [interactive layouts and scope](process-display.md#demo-layouts-and-project-scope) for navigation differences and example widgets. Every preset includes light and dark values. In **New machine → Identity**, select a project palette and mode. Preview it under Simulate and Disconnected. **Export → Download theme.json** produces a project artifact for `<project>/theme/theme.json`. Save it alongside the project and view files. The widget export carries view properties only. In an existing project, use **Theme** to select both palettes, adjust individual fields and save. Choosing a palette keeps the selected widget pack. A browser mode override may take precedence over the saved mode. Explicit widget colors, chart series, equipment feedback and alternate widget packs may differ from the palette.

For a project logo, supply a same-origin path such as `/assets/logo.png` using simple filenames with letters, numbers, underscores or hyphens. PNG, JPEG and WebP paths are supported. Serve the asset separately at that path. To keep an image with the application, embed a PNG up to 48 KiB and 2048 pixels per side in the wizard. The profile and machine view include its data. A blank logo uses the built-in mark. Use approved artwork and keep customer files private.

Agents can set optional `palette`, `paletteMode` and `logo` fields on a machine profile. The palette name is case sensitive. See the [graphics catalog and export commands](graphics-catalog.md). The renderer computes foreground colors for primary, secondary and error backgrounds from six-digit hex values. Check custom color contrast in both modes. To contribute a preset, add a neutral name and a complete theme to the [preset library](../packages/component-library/src/project-palettes.json), include it in this table and update the palette tests. Preserve the default and verify that foreground colors remain readable.
