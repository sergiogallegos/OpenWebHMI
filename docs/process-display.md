# Process palette and display review

**Process** is an optional presentation preset for authoring industrial displays. OpenWebHMI remains the default for examples and new projects. See the [five-style comparison](https://openwebhmi.com/#palettes) for the same production screen with eight simulated cycles.

The [ISA-101 series](https://www.isa.org/standards/isa-101-series-of-standards) covers HMI philosophy, implementation, operation and maintenance. The [process display design paper, §§8.1 and 9](https://literature.rockwellautomation.com/idc/groups/literature/documents/wp/proces-wp023_-en-p.pdf#page=18) describes practical visual conventions. The hex values below are OpenWebHMI design choices. Selecting Process does not establish compliance, certification or approval for plant operation.

## Apply the preset

In Designer select **New machine → Identity → Project palette → Process** or select it in **Theme**. Choose light or dark and review the actual widgets. For an offline machine specification, use `"palette": "Process"` and `"mode": "light"`. For a machine profile, use `"paletteMode": "light"` instead of `mode`. A saved theme includes `"presentation": "process"`. Retain that field to keep the process display rules in Runtime.

Generate a new theme outside the application before comparing it with the current file.

```sh
python3 scripts/graphics.py palettes
python3 scripts/graphics.py export Process ./process-review.json --mode light
```

## Visual contract

| Purpose | Light | Dark | Application |
|---|---|---|---|
| Background and surfaces | #DCDCDC / #EDEDED | #212121 / #303030 | Flat surfaces, quiet navigation and legible boundaries |
| Static text | #191919 | #F0F0F0 | Labels, units and instructions |
| Good readings | #164B72 | #90C9EE | KPI values and bound numeric output |
| Fault | #AD1724 | #C51C28 | Explicit fault text and warning symbol, alarm counter |
| Quality attention | #EEB82C | #FFCA47 | Visible quality word on degraded ValueDisplay readings |

Use a label and a distinct shape or line treatment for important states. Running and stopped controls remain neutral. Reserve saturated alarm colors for abnormal conditions. Review alarm priority, acknowledgment and return-to-normal separately. A quality warning is distinct from a process alarm. Do not infer quality from a numeric value.

The preset styles the shared machine layout and specific industrial components. It cannot validate explicit colors, third-party widget packs, custom graphics, chart series, images, alarm priorities or the meaning of every process state. Review those individually. Retain control labels, units, operating limits, trend context and a route from overview to equipment detail.

## Prompt for a coding agent

> Read docs/process-display.md and the site's approved HMI philosophy and alarm guide. Prepare a separate candidate with Process in both modes. Preserve the logo, bindings, IDs, commands and permissions. Inventory every color used for a normal state, live value, alarm or invalid reading. Flag overrides, missing units and states distinguishable only by color. Simulate normal operation, a fault, recovery, missing feedback, stale data and disconnection. Capture each state with text visible at the intended panel resolution. Report untested states and conflicts with the site guide. Show the diff and stop before publishing or connecting to hardware.

## Acceptance at the site

1. Agree on operator tasks, display hierarchy, terminology, alarm priorities and response actions with the responsible engineer.
2. Check both modes on the target screen under expected lighting and viewing distance. Verify normal and alarm states in grayscale. Confirm that input fields, live values and instructions remain distinguishable.
3. Check overview, detail and alarm navigation, bad or missing feedback, communications loss, acknowledgment and recovery. Confirm any limits and alarm priorities against the approved design.
4. Record operator evaluation, training, review owner and version. Recheck after changes. To claim conformance, evaluate the complete application against the applicable standard and documented site requirements.

## Reproduce gallery captures

Start from `examples/authoring/assembly.json` in a scratch directory. Generate a fresh project and preview for each palette with the [authoring CLI](agent-projects.md). Use light mode for OpenWebHMI, Fern and Sun, dark mode for Tide and both modes for Process. In Designer at 1440 × 900 choose Start, advance eight cycles and select Production. Capture the machine frame only. For Process also capture the same frame after Simulate fault. Verify seven accepted parts, one rejected part, 88% yield and a labeled fault with one active alarm in each fault capture.
