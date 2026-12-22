# OpenWebHMI Design System v1.0

**Reference station · 1920 × 1080 · OpenWebHMI palette · Compact density**

An operator returning to the panel should be able to answer four questions at a glance. Which machine am I looking at? What is it doing? What needs attention? What can I do next? Keep those answers in the same places when the page, role or machine state changes.

[Build a station from a real view](station-example.md) · [Agent brief](AGENTS.md) · [Station tokens](../../packages/component-library/src/station-tokens.json) · [Theme values](../../packages/component-library/src/project-palettes.json) · [Principles and standards](principles.md)

Version 1.0 describes the design system. The [platform scope](../../VISION.md) and [future design work](../design-system-roadmap.md) have separate release criteria. In this guide, **implemented** refers to a named component or example in this repository. **Guidance** explains how to design new screens. Verify every binding and control against the target project.

## 1. Foundations

### Color and hierarchy

Use a quiet work surface, one continuous slate-blue rail and a small number of strong signals. A stopped cell must be recognizable across the aisle. A job number should still be easy to read up close. Leave neutral space around the fault indication so it remains conspicuous even when every device has a value.

The OpenWebHMI project palette supplies the general surface and text colors. The station supplies stable colors for the operating state and controls. Changing the project accent should leave the meaning of a fault intact.

| Project token | Light | Dark | Use |
| --- | --- | --- | --- |
| `--background` | `#f5f7fa` | `#0a0e1a` | Page behind panels |
| `--surface` | `#ffffff` | `#131826` | Work area, cards and fields |
| `--text-primary` | `#0a0e1a` | `#f5f7fa` | Values and instructions |
| `--text-secondary` | `#4a5568` | `#cbd6e2` | Units, timestamps and captions |
| `--primary-color` | `#008cc2` | `#008cc2` | Project identity |
| `--accent` | `#00658e` | `#65d1fa` | Interactive emphasis |
| `--warning` | `#e47543` | `#efaa36` | Warning accent alongside readable text |
| `--error` | `#c5352c` | `#b42325` | Validation and error accents |

| Station input | Visible state | Shape | Fill |
| --- | --- | --- | --- |
| `Running` | Production running | Play inside circle | `#286454` |
| `Stopped` | Production stopped | Square inside circle | `#815119` |
| `Idle` | Idle | Clock | `#85530e` |
| `Manual` | Manual | Hand | `#31495e` |
| `Faulted` | Production fault | Warning triangle | `#ae302c` |
| Missing, disconnected or unrecognized | Unavailable or supplied state text | Crossed signal | `#586579` |

Use white `#ffffff` glyphs and labels on these solid fills. Running green also identifies an enabled Start. Fault red identifies enabled Stop and active alarm attention. The rail and selected mode use `#31495e`. The operating mode and the production state are separate observations. For instance a stopped station can still be in Automatic. Map controller values to the exact state strings accepted by [StationHeader](../../packages/component-library/src/components/Station.tsx).

### Typography, spacing and density

Use the system stack `-apple-system, BlinkMacSystemFont, "Segoe UI Variable", "Segoe UI", system-ui, sans-serif`. Use tabular numerals so a new reading does not shift adjacent values. Keep action verbs in sentence case. Reserve tracked uppercase text for short header captions. Use a regular body, medium labels and semibold commands. Keep units beside the value and use a consistent number of decimals.

Station dimensions below are design tokens in CSS pixels for full-size layouts. Responsive rules, available space, font metrics and borders affect the rendered boxes. Keep touch targets at least **48 × 48 CSS px**. Validate physical reach and legibility on the actual display with representative users, gloves, light and viewing distance.

| Token group | Compact | CSS variable |
| --- | ---: | --- |
| Navigation rail width | 96 | `--station-railWidth` |
| Navigation target height | 64 | `--station-navHeight` |
| Navigation icon / label | 22 / 13 | `--station-navIcon` / `--station-navText` |
| Command height | 76 | `--station-commandHeight` |
| Command icon / label | 24 / 16 | `--station-commandIcon` / `--station-commandText` |
| Body / label | 16 / 15 | `--station-body` / `--station-label` |
| KPI / status | 42 / 14 | `--station-kpi` / `--station-status` |
| Gap | 8 | `--station-gap` |

- **Compact is the single station layout.** Keep shared dimensions and colors in the station tokens. Generated CSS variable names preserve case, including `--station-railWidth`. Reuse colors such as `--station-rail` and `--station-fault` in station components.
- Align within a group using 4 or 8 px. Separate related fields by 12 or 16 px and sections by 20, 24 or 32 px. Use the 8 px gap for repeated controls.
- The base project spacing unit is 8 px and the base radius is 7 px. Command corners are 8 px. Use thin dividers and the restrained card shadow `0 2px 5px #12294208`. Avoid glossy fills, ornamental gradients, heavy shadows and nested decorative panels.
- Draw a single-color outline on a 24 × 24 SVG viewBox with rounded joins and caps. Inherit `currentColor`. Pair icons with words. Decorative duplicates are hidden from assistive technology. Use the station icon vocabulary before adding another path.

## 2. Screen architecture

The production station keeps the machine context, navigation and control locations stable. A change of page replaces the work area. A change in operating state updates signals in place.

```text
┌──────────────────────────────────────────────────────────────────────┐
│ State  ·  Job  ·  Mode  ·  Line     Station   Alarms   Time   User  │
├──────────────┬───────────────────────────────────────────────────────┤
│ Overview     │ Page title and current instruction                    │
│ Manual tools │                                                       │
│ …            │ Primary evidence           Detail or next decision    │
│ Alarms       │                                                       │
│              ├───────────────────────────────────────────────────────┤
│              │ Control availability or request outcome               │
│              │ Auto   Manual   Start   Stop   Single cycle   Reset   │
├──────────────┴───────────────────────────────────────────────────────┤
│ Connection  ·  context  ·  operator message              OpenWebHMI │
└──────────────────────────────────────────────────────────────────────┘
```

1. **Header.** Anchor operating state at the upper left. Show station identity, data source, local time, alarm access, user and logout where provided. Job, mode and line status require real inputs. The local clock gives browser time. Use a source timestamp for measurement freshness.
2. **Navigation.** Use full-height slate blue below the header on desktop. Center white icons and short labels. The current page has a white inset edge, stronger type and a lighter fill. Preserve order between sessions. A page such as Manual tools opens a view. The Manual command requests a mode change.
3. **Workspace.** Give the primary task the largest region. Read from the current instruction to the process and then the supporting values. Move raw inputs, long records and configuration to their own pages.
4. **Commands.** Keep the same order, equal sizes and consistent separation for the primary actions. Keep feedback immediately above them. The demo adds a simulation action. Exclude fault injection from production controls.
5. **Footer.** Keep connection context and secondary links subordinate. Repeating an alarm count is useful only when it agrees with the header and alarm list.

### Responsive behavior

At desktop widths above 960 px use a vertical rail. At smaller widths move navigation above the workspace. At 760 px and below the eight-page reference uses two rows of four targets. On short screens allow vertical scrolling before compressing the process view or reducing touch targets. Preserve a usable workspace below the navigation. A wide history table may scroll inside its own region. Avoid horizontal page scrolling.

Use responsive CSS for available space. Keep one Compact layout in Designer and the runtime.

## 3. Component specifications

The [complete component catalog](components.md) describes every registered kind, including binding behavior, state changes, fallback values and acceptance checks. The table below highlights common station components.

[Registered components](../../packages/component-library/src/registry.ts) can be serialized as view nodes. [StationHeader and ControlStatus](../../packages/component-library/src/components/Station.tsx) are React helpers composed by the shell. The local demo also contains custom React pages. Check the registry before using any name as a JSON `kind`.

| Component | Structure and content | Behavior and failure state |
| --- | --- | --- |
| [MachineLayout](../../packages/component-library/src/components/MachineLayout.tsx) | Title, optional logo, pages, persistent command child, optional indicator child and one child per page | Keep page names unique. Pair each name with its child. Show connection state and mask unavailable bindings. |
| StationHeader | State block with icon and label, machine identity, clock, optional session and alarm button | Change text, icon and fill together. Enable the alarm shortcut when a unique Alarms destination exists. |
| [CommandBar](../../packages/component-library/src/components/Operations.tsx) and ModeSelector | Labeled action groups. One column per primary command at Full HD. Six connected controls are approximately 282 × 76 px in the Compact reference at 1920 × 1080. | Keep disabled buttons in place. Additional controls change the available width. The selected mode comes from feedback. |
| [MachineCommand](../../packages/component-library/src/components/MachineCommand.tsx) | Icon, verb, action ID, actual and permitted Boolean bindings, blocked reason, optional confirmation | Minimum 48 px height. Disable when disconnected, pending, unauthorized or missing valid feedback or permission. Announce outcomes through control status. |
| [KpiCard](../../packages/component-library/src/components/Industrial.tsx) | Label above one tabular value with unit and precision | Display a real zero. Use the unavailable placeholder for missing or invalid data. Align comparable values. |
| DeviceCard and ResultIndicator | Equipment name with feedback, or part ID with inspection result | Distinguish false from fault using equipment semantics. Open a configured detail page on selection. Keep part and result from the same inspection. |
| [SignalChip and PermissiveList](../../packages/component-library/src/components/SignalChip.tsx) | Named Boolean with two meaningful labels, or a list of conditions and their tag paths | Use Open / Closed or Ready / Waiting when known. Missing quality must remain distinct from a false permissive. |
| OperatorMessage and MachineStatusBar | Short instruction, state, mode and count | Put the affected item first. Present one actionable next step. Preserve alarm attention when switching pages. |
| [AlarmBanner](../../packages/component-library/src/components/AlarmBanner.tsx) and [AlarmTable](../../packages/component-library/src/components/AlarmTable.tsx) | Current attention summary and a project-scoped event list | Configure project ID, state and priority filters. Show acknowledgement only in the authorized flow. The live event list has finite retention. |
| [InspectionTable, IoMonitor and CameraViewer](../../packages/component-library/src/components/Operations.tsx) | Filtered records, tag and label pairs, or image with part context | Preserve the selected filter and identify empty results. Indicate missing signals and images. Mark simulated images explicitly. |
| [Trend](../../packages/component-library/src/components/Trend.tsx) | One time axis, configured tag paths, legend and bounded series | Name the window and units. Verify historical reads and live updates. Check gaps and loss of quality with the target adapter. |

### Interaction states

Use the same anatomy in every state. Avoid resizing or moving neighboring controls as a request progresses.

| State | Visual response | Interaction |
| --- | --- | --- |
| Rest | Legible label and stable outline | A native button can receive keyboard focus and touch. |
| Hover | Slight darkening or rail tint on pointer devices | Hover may supplement a visible explanation. Expose essential information on touch as well. |
| Keyboard focus | High-contrast outline independent of selection | Follow visual order. Return focus to the invoking control after closing a dialog. |
| Pressed | Brief inset edge and darker surface | Provide immediate tactile feedback. Keep the displayed machine state tied to telemetry. |
| Current or selected | Persistent fill and explicit current-page or pressed semantics | Mark a navigation destination with `aria-current`. Mode buttons expose actual feedback through `aria-pressed`. |
| Disabled | Muted surface, readable text and retained footprint | Explain the unmet condition near the controls. A disabled action cannot dispatch. |
| Pending | Request status with affected action | Block repeat requests. Keep observation and authorized independent controls available. |
| Rejected or timed out | Reason or “Check actual state” | Verify actual feedback. Avoid automatic retries. |
| Missing data | Neutral unknown symbol or dash and quality message | Suppress dependent actions. Show current readings only after valid data returns. |

For new forms, group fields by task, label each input and show units, valid ranges and inline errors. Keep invalid edits for correction. Give destructive or consequential actions a specific verb, target and cancel path. Keep dialogs focused on one decision. Confirmations should never obscure an active fault or substitute for an interlock.

## 4. Industrial UX

### Operate from evidence

An operator needs to distinguish **what the machine did**, **what was requested** and **what is allowed next**. Use feedback for state, the command outcome for the request and permissives for availability. Keep production counts, device drawings and process steps on the same time basis. Never animate the machine into a requested position while waiting for feedback.

- **Normal operation.** Keep noise low. Highlight the current step, the latest result and meaningful deviations. Keep a stable page and scroll position during refresh.
- **Blocked operation.** Say “Start unavailable · Select Auto” when that is the cause. Route the user to the specific unmet conditions. “Error” alone leaves the operator guessing.
- **Alarm.** Identify the affected device, code, time, condition and documented response. Preserve the distinction between acknowledgement, return to normal, reset and restart. Keep cleared events distinguishable from active ones. Include the source and time zone when records cross machines.
- **Connection loss.** Separate gateway reachability from signal quality. A connected gateway may be unable to read a device. Show the unavailable state even if the previous state was Running. Re-evaluate feedback, session and permissions on recovery.
- **Access.** Keep a viewer's monitoring path usable. A demo role switch is local. A connected project relies on gateway roles, view access and [machine-command policy](../machine-commands.md). Verify denied actions at the gateway.
- **Safety boundary.** OpenWebHMI provides supervisory controls. A screen Stop is a software request. Machine safety functions, interlocks and emergency stopping belong to independent, validated equipment and controller logic. Never infer a safe condition from a color or an unavailable value.

### Readability checks

Test with touch, keyboard, zoom and the longest expected translated labels. Use color together with a recognizable contour and text. Aim for at least 4.5:1 contrast for normal text and 3:1 for large text and essential non-text cues. Check the actual adjacent colors in both themes, including enabled, focused and selected states. These are design targets. A screenshot or token check alone cannot certify accessibility or industrial standards compliance.

## 5. Screen templates

Use the [reusable screen templates](templates.md) to locate each page in the sample project, copy its structure and verify its bindings.

Use this page map as a starting point. Select the pages that the project can actually support.

| Template | Primary content | Detail and empty state |
| --- | --- | --- |
| Overview | Current state and instruction, step sequence, production totals and latest result | Drill into the component or alarm that needs attention. Show “No completed parts” before a first result. |
| Sequence | Ordered process steps and current step | Show the waiting condition and feedback. Keep future steps neutral. |
| Manual tools | One device per group, actual position, permissible action and blocking condition | Opening the page leaves the current mode unchanged. Where Manual is required, show that requirement before enabling the action. |
| Performance / OEE | Reporting window, availability, speed, quality and composite | Show denominators and data source. Use Pending for undefined ratios. |
| History / Production | Timestamped records with part, mode, model and result where available | Show applied filters, export scope and the difference between no records and a failed read. |
| Camera | Selected part, image, inspection outcome and image provenance | Keep a missing frame explicit. Never attach a previous image to a new result. |
| Diagnostics / I/O | Connection, quality, signal values, permissives and logical paths | Distinguish a broken connection from an unmet condition. Keep monitoring read-only. |
| Configuration | Project identity, validated mappings, review and explicit export | Editing a browser profile leaves the controller unchanged. Show invalid fields before export. |
| Alarms | Active conditions first, then chronology and response | Distinguish “No active alarms” from unavailable alarm data. Keep acknowledgement separate from reset. |

**Offline reference.** [Automated Cell 1](../../apps/runtime-web/src/cell/Cell.tsx) runs a [four-stage browser simulation](../../examples/projects/automated-cell-1/simulation.ts). Session records, simulated camera, local roles and fault injection exist for rehearsal. The demo's A01 alarm history keeps up to 100 local events and resets on reload.

**Gateway reference.** [Cell 1 / Station 01](../../examples/projects/cell1-station/README.md) has a separate six-step process, data contract and permissions. Its [alarm definitions](../../examples/projects/cell1-station/alarms/alarms.json) use fault codes 101 and 202. Check how events and any production recorder are configured before promising history or exports. The loopback snapshot demonstrates data flow. It cannot exercise controller logic. A connected screenshot may still show a simulator.

## 6. Agent instructions

Use the [visual regression guide](visual-testing.md) for browser checks. The reference sizes and semantic roles live in station-tokens.json. Its primitives resolve entries prefixed with `@` from the OpenWebHMI light palette for unthemed fallbacks. Project variables still control themed surfaces. The scales preserve existing component and responsive sizes. Prefer the Compact roles and spacing scale when building a screen.

Run `python scripts/check_station_design.py --write` after changing the token source or palette, then review the generated station-primitives.css. Shared station and cell styles use `--ow-type-14`, `--ow-space-12` and `--ow-radius-8` for reusable sizes. Keep unique layout geometry and media breakpoints local. Run the validator without arguments to check for drift.

Use the [generation brief](AGENTS.md) for authoring or review. Begin with one concrete operator task, a data source, target resolution and role. Record unknowns before writing controls. A screen without confirmed write permissions and feedback can still be designed and tested read-only.

**Example request**

> Build a Compact Overview for Cell 1 at 1920 × 1080 using the station template. Use the existing station view and its logical paths. Make the current step, blocked condition and most recent completed part easy to find. Show a Viewer with bad signal quality, then an Operator with a jam. Keep the existing action policy unchanged. Return the view, binding map, screenshots, checks run and remaining assumptions.

**Review sequence**

1. Compare the proposed nodes with [the registry](../../packages/component-library/src/registry.ts), existing view schema and [binding example](station-example.md). Check every ID, path, data type, unit, quality state and action. Use representative missing, false and zero values.
2. Exercise normal, stopped, faulted, disconnected, read-only and pending states. Check that a request cannot simulate its own feedback. Verify that acknowledgement alone cannot restart a process.
3. From the repository root, run the relevant checks. The static check and browser fixture answer different questions.

```sh
python scripts/check_station_design.py
python scripts/test_component_catalog.py
pnpm --dir packages/component-library typecheck
pnpm --dir packages/component-library test
pnpm --dir apps/runtime-web typecheck
pnpm --dir apps/runtime-web test
pnpm --dir apps/runtime-web exec vite --host 127.0.0.1
```

4. On the Vite address shown in the terminal, open [the browser fixture](../../apps/runtime-web/tests/station.html) using `/tests/station.html`. Check the result. Open `/automated-cell-1.html` separately for the walkthrough. Use the [station setup](../../examples/projects/cell1-station/AGENTS.md) for a gateway session.
5. At 1920 × 1080 compare the Compact reference with the rendered station. Check a short desktop, tablet, phone and landscape view. Verify readable labels, equal command sizes within a row, a visible focus indicator and no overlap between navigation, workspace and controls. Report exact sizes tested. Record untested controller, browser and hardware conditions separately.

## 7. Visual references

These are rendered examples. The token file and active CSS determine measurements. Compare screenshots at the same viewport and zoom. Open each link for a full-size view.

### Connected station on the loopback fixture

[![Compact station with six machine commands and a continuous navigation rail](../../apps/website/public/screenshots/station-compact.png)](../../apps/website/public/screenshots/station-compact.png)

Compare the 96 px rail, the command row and the relative size of the readings. This is a gateway connection to a local simulator. Physical machinery was outside the scope of the capture.

### Offline inspection example

[![Offline Automated Cell 1 overview with operating state, inspection counts and simulation controls](../../apps/website/public/screenshots/automated-cell-1-overview.png)](../../apps/website/public/screenshots/automated-cell-1-overview.png)

Review the [manual device controls](../../apps/website/public/screenshots/automated-cell-1-manual-tools.png), [alarm history](../../apps/website/public/screenshots/automated-cell-1-alarm-history.png), [production report](../../apps/website/public/screenshots/automated-cell-1-performance.png) and [phone layout](../../apps/website/public/screenshots/automated-cell-1-phone.png). The offline scenario control accounts for a seventh button. Keep this distinction when comparing button widths with the six-command gateway example.

## 8. Data visualization

Choose a display for the decision the operator will make. Prefer direct readings and a small number of comparisons. Reserve saturated alert colors for conditions with an approved meaning.

| Question | Recommended display | Design rule |
| --- | --- | --- |
| How many parts passed? | KPI and total | Use integer counts, a named window and aligned digits. Indicate counter resets. |
| Is the process drifting? | Trend | Label units, time range and series. Compare like units on a common axis. Mark missing intervals and avoid implying continuity across gaps. |
| Where are most rejects? | Sorted horizontal bars | Use a common zero baseline, direct labels and counts. Include the sample size for percentages. |
| Is a value inside a limit? | Value with a labeled range or gauge | Use engineering units. Draw only validated limits. Keep the actual value readable at either extreme. |
| Which part failed? | Table plus associated inspection frame | Tie selection to a stable part ID and timestamp. Show an explicit missing-frame state. |

The registered Trend starts with a 300-second window and 600-point limit. Verify sampling, range behavior and gap rendering against the actual series. Use consistent line identity and a readable legend. If an existing chart cannot communicate a missing interval, add a quality indication alongside it. Provide the relevant numbers in text or a table.

### OEE example

[Offline Performance](../../apps/runtime-web/src/cell/Performance.tsx) computes a session example. Availability is running time divided by elapsed time. Speed is four seconds multiplied by completed automatic cycles, divided by running time and capped at 100%. Quality is accepted automatic parts divided by completed automatic parts. Multiply the three fractions and round only for display. Treat an undefined factor as Pending.

For example, 80 running seconds in a 100-second session with 18 automatic parts and 17 accepted gives 80.0% availability, 90.0% speed and 94.4% quality. OEE is **68.0%**. This is a browser-session example. A connected plant may use scheduled time, different ideal cycles, equipment-specific exclusions and different shift boundaries. Establish those definitions with the OEM and operations team. **OEE has no default red, amber or green thresholds.** Display a neutral number until the owner supplies limits and their responses.

## 9. Equipment visualization

Represent physical function and feedback with the simplest recognizable drawing. Keep the same orientation on Overview and the detail page. Show flow direction, identifying label, measured state and relevant interlock near the device. Use restrained outlines, distinct positions and short labels. A drawing with no valid feedback should show an unknown state.

| Device | Useful feedback | Depiction and next decision |
| --- | --- | --- |
| Robot | Home, at pick, in motion, fault | Show the measured pose or named station. Avoid inventing a trajectory from two Boolean endpoints. |
| Clamp or cylinder | Extended and retracted limits | Show jaw position and Open / Closed text. Treat contradictory limits as a condition requiring diagnosis. |
| Servo | Home, indexed, position and units if available | Align the pointer with a known reference. Distinguish target from actual position. |
| Camera | Ready, trigger, completed result and part | Link the last completed result to its frame. A trigger alone says nothing about pass or fail. |
| Conveyor | Motion, zone occupancy and blockage | Show travel direction and occupied zones. Stop motion cues when feedback stops or becomes unreliable. |
| Motor, valve or tank | Running feedback, limit switches or measured level | Use a consistent process symbol and label. Keep a stopped motor, closed valve or empty tank neutral unless it violates a defined condition. |

The [manual example](../../apps/runtime-web/src/cell/ManualTools.tsx) uses line drawings for four simulated devices. [InspectionConveyor](../../packages/component-library/src/components/InspectionConveyor.tsx) is a reusable process component. The table also includes design guidance for future equipment. Check the component registry before assuming that a symbol or faceplate already exists.

A detail panel should group identity, actual position, quality and time, unmet conditions, then available requests. Keep opposing actions distinct and stationary. Selecting the drawing opens details. Restrict motion cues to evidence of change, respect reduced-motion preferences and preserve the text equivalent when animation is off. Validate any manual-control pattern separately against the intended machinery.

## 10. OEM customization

Make the station recognizable to its owner while preserving operator expectations across the fleet.

| Layer | Configure | Preserve |
| --- | --- | --- |
| Identity | Machine title, approved local logo, product and line names | Upper-left state, data source, alarm count and user access |
| Theme | Project surfaces, accent, typography and light/dark variables | Legible contrast, fault semantics, quality states and selected-page cues |
| Layout | Named pages, device details and supported languages | Consistent command positions, touch size, feedback and navigation order |
| Engineering | Logical paths, units, decimal places, documented limits and response text | Controller-owned interlocks, approved permissions and command feedback |
| Records | Shift definitions, time zone, ideal cycle, retention and export format | Source attribution, actual record scope and disclosure of gaps |

For an existing `MachineLayout`, the following **partial props** illustrate an OEM change. Keep existing pages, bindings and children when merging these values. Supply an approved asset at the example path or omit the logo.

```json
{
  "title": "Assembly · Station 04",
  "logo": "/assets/line-logo.svg"
}
```

The default header constrains the logo to 120 × 28 px. Use artwork that remains legible on both surfaces. Follow the [Theme Editor](../theme-editor.md) for the project artifact. Station-specific styles may override project typography, sizes and semantic colors. Other palettes and custom runtime frames can supply their own headers. Verify them independently before rollout.

**Handoff.** Provide the versioned view and project artifacts, palette, approved assets, tag and action map, alarm response list, metric definitions, screenshot matrix and validation results. Keep deployment credentials and machine permissions outside design artifacts. Publishing or writing to a machine requires a separate authorized workflow.
