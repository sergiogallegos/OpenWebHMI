# Component specifications

[Design system](README.md) · [Screen templates](templates.md) · [Component registry](../../packages/component-library/src/registry.ts) · [Graphics index](../../packages/component-library/src/graphics.json)

The heading for each component is its exact JSON `kind` in the default pack. **Behavior** and **States** describe the renderer. **Acceptance** describes checks to perform before using it in a station. A check may require surrounding UI or a project-specific guard. It is not a claim that the renderer enforces the requirement. Find the implementation under [components](../../packages/component-library/src/components) using the kind name unless a shared file is linked.

For every kind, verify the longest label, keyboard order, light surfaces, the intended role and the smallest supported screen. Require 48 × 48 px station touch targets. Several general-purpose inputs have smaller intrinsic sizes, so measure actual hit boxes. Verify missing, stale, zero and false separately. A quality style can leave an old value visible. Pair it with explicit freshness information when a decision depends on it.

## Layout and navigation

### Container

**Behavior** Arranges child nodes in a flex row or column with configured gap and padding.

**States** Empty containers retain a minimum footprint. Designer selection adds an outline.

**Acceptance** Resize with the longest expected children. Verify order, spacing and that the final child remains reachable.

### Card

**Behavior** Groups children below an optional title and subtitle. The header supports neutral, primary, warning and danger treatments.

**States** Either title or subtitle creates a header. Omitting both leaves only the content.

**Acceptance** Check a subtitle-only card and a card without a header. Reserve warning and danger for a meaningful condition.

### Divider

**Behavior** Places a line on each side of an optional label. Orientation selects a horizontal or vertical rule.

**States** The thickness applies to line height horizontally and line width vertically.

**Acceptance** Check both orientations with and without a label. Keep the divider visually subordinate to readings.

### Tabs

**Behavior** Pairs tab definitions and children by index. Supports top or left placement and local selection by click, arrows, Home and End.

**States** A bound `activeTab` controls selection. Bad quality selects the first tab. A missing child shows “No content”.

**Acceptance** Check wraparound and first/last selection without a binding. With a binding, change the source and verify the matching panel. Tab activation sends no tag write.

### Modal

**Behavior** A Boolean `open` drives a runtime dialog. Confirm and Cancel close it locally and can each write Boolean true to their own configured paths.

**States** Designer shows the body inline. Escape and a backdrop click invoke the cancel path. The danger style changes the confirm button.

**Acceptance** Test each exit separately with a write spy. Cancel, Escape and backdrop must never write the confirm path. Check focus on open and return, and a fresh false-to-true transition.

## Text, images and status

### Label

**Behavior** Displays static text or the textual form of the bound `text` value.

**States** Empty text falls back to “Label”. Bad quality adds styling while retaining text.

**Acceptance** Test long text, zero, an empty source and a stale source. Use an explicit empty-state message if the generic fallback would mislead.

### ValueDisplay

**Behavior** Formats a reading as text or a number with decimals and an optional unit. The bound title contains quality and an ISO timestamp.

**States** Missing values show `--`. Non-good bindings retain the formatted value and add a visible uppercase quality label.

**Acceptance** Compare zero with missing data. Check rounding, negative values, unit placement and visible quality without hovering.

### PressureBadge

**Behavior** Displays a labeled, read-only pressure in kPa to one decimal place. The packaged component accepts a static number or a single numeric tag binding on `value`.

**States** Good and Static show a reading. Uncertain, Stale, Bad and Unavailable show a dash with the quality in text. A configured binding takes precedence over the static value even when the sample is missing.

**Acceptance** Confirm that zero displays as `0.0 kPa`. Disconnect the binding with a static value configured and verify the badge shows Unavailable without substituting that value. Check each degraded quality and recovery.

### Indicator

**Behavior** Shows a colored dot with the state. Boolean inputs use on/off colors, mapped strings use their configured colors and other values use truthiness.

**States** A non-good binding displays a question mark while its underlying state can still influence color.

**Acceptance** Exercise both Boolean states, a known string, an unknown string and bad quality. Verify a correct interpretation without relying on color.

### MultiState

**Behavior** Looks up a primitive using strict equality in the configured state list and renders a labeled chip.

**States** An unmatched value uses the default label. Non-good quality changes styling while the label may remain.

**Acceptance** Test numeric `1` and string `"1"` separately. Use a neutral, explicit unknown fallback.

### Image

**Behavior** Renders a static or bound `src` using the configured alternative text and dimensions.

**States** An empty source shows “No image”. A nonempty broken URL follows browser image behavior. Bad binding quality changes styling.

**Acceptance** Test a valid image, an empty source and a failed load. Provide meaningful alternative text and verify aspect ratio.

### Spinner

**Behavior** Shows a rotating SVG and optional label while `loading` is true. Sizes are 20, 30 and 44 px.

**States** A Boolean binding overrides the configured flag. False leaves a hidden placeholder. A visible spinner can carry bad-quality styling.

**Acceptance** Test loading to success and failure. The host must end indefinite loading, display any error and provide a readable text cue.

### Stepper

**Behavior** Matches `currentStep` against ordered IDs. Numbered markers distinguish completed, current and pending steps horizontally or vertically.

**States** Invalid step entries are filtered. An unmatched current ID selects index zero. Bad quality adds styling.

**Acceptance** Check first, middle and final steps. Detect unknown IDs upstream so the fallback cannot be mistaken for evidence that the machine returned home.

## General input and direct writes

These controls use the runtime write callback. Test with a mock callback and explicit destinations. A visible or editable field establishes no permission to write. Validate connection, authorization and feedback separately. The [machine command profile](../machine-commands.md) rejects direct tag writes while enabled. Use MachineCommand for supervisory requests.

### Button

**Behavior** Sends a configured typed value to `target`. A bound string can supply the target. An optional browser confirmation precedes dispatch.

**States** Disabled in Designer, when disconnected, with an empty destination or with an invalid target binding quality.

**Acceptance** Cancel must produce zero writes. Confirm must write the intended value once to the exact destination. Verify a stale target blocks use.

### NumericInput

**Behavior** Edits a numeric draft and commits on Enter or blur. Finite values are clamped to configured bounds. A source change replaces the draft.

**States** Disabled or Designer mode prevents dispatch. Bad quality adds styling without disabling the field. An empty draft converts to zero before clamping.

**Acceptance** Check both bounds, blank input, incoming updates and Enter followed by blur. Guard against unwanted zero or repeated writes. Supply a real `tagPath` and an explicit disable condition.

### Slider

**Behavior** Displays a bounded draft with optional units. Mouse or touch release commits the draft. Live mode also permits writes during change at intervals of at least 33 ms.

**States** Non-good bound quality disables the input. A maximum at or below the minimum becomes minimum plus one.

**Acceptance** Compare release and live modes with a write spy. Check limits and final value. Test keyboard-only editing separately because release handlers are pointer-specific.

### Dropdown

**Behavior** Selects a labeled option by typed primitive value and writes the selected value to `tagPath` in runtime.

**States** Unknown values show the disabled placeholder. A non-good binding disables the select.

**Acceptance** Verify integer, string and Boolean option identity, placeholder behavior and zero writes in Designer.

### ToggleSwitch

**Behavior** Displays the current Boolean using knob position and configured labels. Activation requests the inverse Boolean at `tagPath`.

**States** Non-Boolean input falls back to the configured value or false. Non-good quality disables the switch. Feedback drives the displayed position.

**Acceptance** Test both directions, delayed or rejected feedback and a stale binding. Prevent repeated activations from being interpreted as confirmed changes.

## Charts and tabular data

BarChart and PieChart accept arrays of labeled finite values with optional colors. The bound transport is a JSON string. Malformed JSON can fall back to configured sample data. Clear sample arrays for connected views and show source failures alongside the chart.

### Gauge

**Behavior** Displays a clamped numeric reading with a needle, units and optional low/high warning and alarm segments.

**States** Invalid ranges expand to one unit. Missing numbers can fall back to a configured value or minimum. Bad quality uses a dashed needle.

**Acceptance** Check min, midpoint, max and both out-of-range cases. Provide an independent raw reading for excursions. Validate thresholds with the owner.

### ProgressBar

**Behavior** Maps a number into a bounded horizontal or vertical fill with an optional rounded percentage.

**States** Values clamp to the configured range. An invalid range expands to one unit. Bad quality changes the fill treatment.

**Acceptance** Verify 0%, 50% and 100% with a nonzero minimum. Show unavailable feedback separately from 0% completion.

### BarChart

**Behavior** Compares categories vertically or horizontally using a configured minimum, optional maximum and optional values.

**States** Empty data displays “No data”. A non-good binding renders muted bars with dashed edges.

**Acceptance** Check the largest value and longest label at the target size. Validate range and data upstream since values outside the axis can distort geometry.

### PieChart

**Behavior** Shows a pie or donut from nonnegative contributions. Negative values contribute zero. Optional percentage labels require a sector larger than 22 degrees.

**States** A nonpositive total shows “No data”. Bad quality mutes the slices.

**Acceptance** Test a single category, tiny slices and a zero total. Supply readable category values outside the chart so omitted labels do not hide results.

### Trend

**Behavior** Requests numeric history when available, appends live points and limits the series by time and point count. The optional legend toggles series visibility.

**States** Historical loading has a status message. A failed history request clears series. Good and non-good points use separate paths, which may connect samples across interruptions.

**Acceptance** Exercise history failure, live recovery, hidden series and a bad-quality interval. Provide a separate gap or outage cue where continuity matters. Check window, timestamps and units.

### DataGrid

**Behavior** Maps configured columns to static rows or a JSON string binding. Supports page navigation and header sorting. Numbers sort numerically when both values are numbers.

**States** Sorting returns to page one. Empty visible rows show “No data”. Invalid JSON can fall back to static rows. Non-good input adds quality styling.

**Acceptance** Sort 2 and 10 as numbers. Verify the last page, a shrinking dataset and invalid input. Remove misleading static rows from bound deployments.

## Alarms and supervision

### AlarmBanner

**Behavior** Counts active and acknowledged alarms by priority. Priorities 1–2 are critical, 3 warning and 4–5 informational. An optional action scrolls to the Alarms target.

**States** Explicit events replace the runtime subscription. Zero bands may be hidden. With no bands remaining, the banner reads “No active alarms”.

**Acceptance** Inject an activation, acknowledgement and clearing for one ID. The count should remain one until clear. Confirm the scroll destination and show subscription loss separately.

### AlarmTable

**Behavior** Displays provided events or subscribes by project. Supports priority and state filters, sorting, pinning and acknowledgement with an optional note.

**States** The active filter includes acknowledged alarms. Unpinned cleared rows age out with positive retention. No matches gives an empty message. Ack is disabled without a callback or for a cleared selection.

**Acceptance** Check filtering, pinning, note submission and permission denial. Confirm acknowledgement from the source before marking it successful. Use a separate journal for durable event history.

### MachineLayout

**Behavior** Reserves the first child for persistent commands, an optional second child for custom indicators, and subsequent children for named pages. The runtime can append Production.

**States** Missing page labels get numbered fallbacks. A disconnected runtime masks bound readings. The default station resolves an alarm shortcut only for one uniquely named Alarms page.

**Acceptance** Visit every page, verify command position and test lost connection. Check the named region, the current navigation item and the header alarm destination together.

### MachineCommand

**Behavior** Sends a named request through a runtime action after optional confirmation. Good Boolean `actual` supplies pressed state and `permitted` allows a request.

**States** Designer, disconnected, unavailable, pending, invalid feedback, invalid permission and false permission block dispatch. Outcomes include rejection and timeout. The station can present shared control status.

**Acceptance** Use the [worked command](station-example.md). Verify no duplicate while pending, no dispatch on cancel and no inferred state change on timeout.

### SignalChip

**Behavior** Maps a Boolean `value` to configured active and inactive labels alongside a signal name.

**States** Designer, disconnected, missing, non-Boolean or non-good feedback is unavailable. False is a valid reading.

**Acceptance** Confirm distinct text for true, false and unknown. Check that a disconnected true reading cannot appear as confirmed.

### PermissiveList

**Behavior** Reads ordered `tagPaths` from live values. Labels fall back to paths. Counts only confirmed true conditions as met.

**States** Conditions show Met, Blocked or unavailable. An empty list reports “No conditions configured”.

**Acceptance** One true, one false and one missing signal must produce 1 / 3 met. Verify the path and label correspondence. Never derive permission to write from this display alone.

## Industrial feedback

See [Industrial.tsx](../../packages/component-library/src/components/Industrial.tsx) for these shared definitions.

### MachineStatusBar

**Behavior** Shows the state and optional bound mode and alarm count. Running and Faulted receive distinct tones.

**States** Other states are neutral. Missing or unusable readings show Unavailable. Counts must be nonnegative safe integers.

**Acceptance** Verify that zero displays as zero, negative or fractional counts show unavailable and unbound optional fields are omitted.

### OperatorMessage

**Behavior** Prioritizes a nonempty alarm string over the normal instruction and exposes it as an alert.

**States** An empty alarm permits the normal message. An unreadable configured alarm reports “Alarm status unavailable”. Missing instructions have their own fallback.

**Acceptance** Trigger, clear and then invalidate the alarm binding. Confirm a normal instruction cannot obscure missing alarm status.

### ModeSelector

**Behavior** Groups at least two MachineCommand children. Exactly one good Boolean actual must be true. The selected mode cannot be requested again.

**States** An invalid child shows configuration guidance. Inconsistent feedback disables mode changes and shows a status. A pending mode request blocks the group.

**Acceptance** Check all-false, two-true, missing and valid feedback. Verify that the alternative still needs its own permissive.

### DeviceCard

**Behavior** Pairs a label with Boolean `healthy` feedback and configured true/false text. A resolvable detail page provides navigation. A simulation tag can expose a simulated faceplate.

**States** False can be neutral or faulted. Unknown feedback is neutral and unavailable. Simulation controls require simulation context.

**Acceptance** Test both positions, unknown quality and the detail destination. Make expected rest positions neutral. Confirm simulation controls are absent in a connected production view.

### KpiCard

**Behavior** Formats one finite numeric reading with a label, optional unit and decimal places limited to 0–8.

**States** Invalid or unavailable values display Unavailable without a unit. The station may override the card accent.

**Acceptance** Compare actual zero, rounded decimals and stale data. Align related values and keep units clear at the largest expected reading.

### ResultIndicator

**Behavior** Shows a labeled inspection result and an optional part ID. Accepts Pass, Reject, Fail and Pending.

**States** Pass uses a good tone, Reject and Fail use fault, Pending is neutral. Unknown results or an invalid configured part suppress the result.

**Acceptance** Test each result and a missing part. Ensure the host supplies result and part from the same inspection.

## Operations, inspection and diagnostics

See [Operations.tsx](../../packages/component-library/src/components/Operations.tsx) and [InspectionConveyor.tsx](../../packages/component-library/src/components/InspectionConveyor.tsx).

### CommandBar

**Behavior** Places MachineCommand and ModeSelector children in a labeled group with a nonnegative gap. The connected layout uses a command grid.

**States** Empty groups or other child types produce configuration guidance in place of the controls.

**Acceptance** Reject a mixed group containing a generic Button. Check the configured order, equal touch targets and lack of overlap on every page.

### OperatorSession

**Behavior** Shows the connected runtime identity and optionally a list of roles. Simulation adds an explicit prefix.

**States** Designer, disconnected or missing session shows “Session unavailable”.

**Acceptance** Switch roles and log out. Verify that the previous identity disappears. Enforce actual permissions independently.

### IoMonitor

**Behavior** Lists configured tag paths with signal label, value, quality and age in seconds. Blank paths are excluded.

**States** An empty configuration prompts for paths. Missing or bad readings suppress the value. Invalid or future timestamps suppress age.

**Acceptance** Check good zero, stale, missing and disconnected rows. Confirm labels align with the filtered path order and that age refreshes.

### CameraViewer

**Behavior** Reads a frame from the runtime camera map by source. Shows part, age and device result. Refresh appears when the source provides it.

**States** Missing or future frames and invalid age limits are unavailable. At the age limit the frame is stale. An optional part binding can suppress the image for missing or mismatched identity.

**Acceptance** Test the exact age boundary, a wrong part, missing result and refresh. A stale or mismatched image must not appear as current evidence.

### InspectionTable

**Behavior** Parses a good JSON string binding of records with nonempty string fields `time`, `part`, `model`, `mode` and `result`. Optional part and result filters update counts and paged rows.

**States** Results accept Pass, Reject, Fail and Pending. One malformed record invalidates the set. A valid empty array differs from unavailable records.

**Acceptance** Test matching and unmatched filters, malformed JSON and a missing field. Compare displayed counts with the filtered records.

### InspectionConveyor

**Behavior** Uses connected Boolean feedback for `running`, `outfeedClear` and `vision`. The drawing receives the inverse of outfeed clear as its blocked state.

**States** Any missing, invalid or non-good input replaces the drawing with “Conveyor feedback unavailable”. Designer preview also lacks live feedback.

**Acceptance** Verify stopped, running, blocked, vision offline and each missing input independently. The drawing must disappear when the connection drops.
