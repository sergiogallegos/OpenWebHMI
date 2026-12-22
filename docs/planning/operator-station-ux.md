# Touch-first operator station

See the [Compact design system](../design/README.md) for the implemented sizes and the [agent brief](../design/AGENTS.md) for screen generation.

The design target is a 1920 x 1080 industrial panel with a mouse or touch input. The primary actions stay in the same positions when a command is blocked. Manual tools opens a view. Only a separate Manual command requests a mode change.

## What to borrow

- [Apple buttons](https://developer.apple.com/design/human-interface-guidelines/buttons) and [Android touch guidance](https://developer.android.com/guide/topics/ui/accessibility/apps) give useful target sizes in platform units. Use the larger 76 CSS pixel command height from the panel reference. Keep icon and label inside one target, retain a gap between adjacent actions and show immediate pressed feedback. A gloved operator should be able to find Stop without reading every label.
- [Fluent typography](https://fluent2.microsoft.design/typography) and [Apple HIG](https://developer.apple.com/design/human-interface-guidelines/) support a clear hierarchy. Use system fonts, steady digit widths and short sentence-case labels. Keep the four drawings simple enough to compare feedback at a glance. Avoid floating glass surfaces, decorative gradients and motion that delays a command.
- Apply [Fitts and Hick](https://lawsofux.com/) by grouping related actions. Show current step and device feedback on Overview. Put the four individual requests on Manual tools with a shared explanation of their availability. Never require hover to learn the next step.
- The [ISA-101 overview](https://www.isa.org/standards/isa-101-series-of-standards) and the [HMIx](https://hmix.tech/guides/hmi-scada-ui-ux-design-isa-101) and [AutomateXLab](https://automatexlab.com/hmi-design-standards/) articles inform the hierarchy. Keep the blue rail stable as navigation. Reserve strong state colors for the operating tile, abnormal conditions and Stop. Pair color with icon and text, including unavailable data. This design has no ISA compliance assessment.
- Use [Nielsen's visibility of system status](https://www.nngroup.com/articles/ten-usability-heuristics/) to distinguish the requested action from observed device feedback. Preserve separate fault clearing, reset and restart steps.

## Panel acceptance

At 1920 x 1080 Chrome measured six equal controls around 282 x 76 CSS pixels in the connected station and seven around 243 x 78 in the offline browser simulation. The offline preview scales the frame by 1.03 at this resolution. At 1440 x 900 the overview and manual controls also fit. Short screens can require scrolling. On the target hardware measure physical dimensions at the actual OS scaling and browser zoom. Check with gloves, glare and the expected viewing distance. Screen resolution alone cannot establish touch comfort.

Test a mode change, a rejected request, an alarm, loss of feedback and reconnection. Check that labels and symbols remain readable without color and that a reconnect cannot repeat a device request. The demo models devices in memory. Any real motion application needs a separate controls and safety review.
