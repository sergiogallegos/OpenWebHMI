import type { ComponentDefinition } from "../types";
import { badQualityStyle, baseFont, designerStyle, displayFeedback } from "./shared";

export type IndicatorProps = {
  state?: boolean | string;
  onColor: string;
  offColor: string;
  mapping: Record<string, string>;
};

/** Status badge that maps boolean or string tag state into a color-coded indicator. */
export const Indicator: ComponentDefinition<IndicatorProps> = {
  kind: "Indicator",
  defaultProps: {
    state: false,
    onColor: "#16a34a",
    offColor: "#9aa5b1",
    mapping: {},
  },
  propsSchema: {
    state: { type: "string", label: "State" },
    onColor: { type: "color", label: "On color", default: "#16a34a" },
    offColor: { type: "color", label: "Off color", default: "#9aa5b1" },
    mapping: { type: "string", label: "String color mapping", default: "{}" },
  },
  bindableProps: ["state"],
  Render({ props, bindings, context }) {
    const bound = bindings.state;
    const { quality, issue } = displayFeedback(context, bindings, "state");
    const state = bound?.value.value ?? props.state;
    const stateText = issue ?? String(state ?? false);
    const color = issue ? "var(--error, #d64545)" : colorForState(state, props);

    return (
      <span
        aria-label={`Indicator ${stateText}`}
        data-quality={quality}
        role="status"
        tabIndex={0}
        style={{
          display: "inline-flex",
          alignItems: "center",
          gap: 8,
          minHeight: 28,
          padding: "4px 8px",
          border: "1px solid var(--secondary-color, #cbd2d9)",
          borderRadius: 999,
          background: "var(--surface, #ffffff)",
          color: "var(--text-primary, #1f2933)",
          fontFamily: baseFont,
          ...badQualityStyle(bound),
          ...designerStyle(context.mode === "designer" ? context.isSelected : false),
        }}
      >
        <span
          aria-hidden="true"
          style={{
            width: 12,
            height: 12,
            borderRadius: "50%",
            background: color,
            boxShadow: issue ? undefined : `0 0 0 2px ${color}22`,
          }}
        />
        <span>{stateText}</span>
      </span>
    );
  },
};

function colorForState(state: unknown, props: IndicatorProps): string {
  if (typeof state === "boolean") {
    return state ? props.onColor : props.offColor;
  }

  if (typeof state === "string" && props.mapping[state]) {
    return props.mapping[state];
  }

  return state ? props.onColor : props.offColor;
}
