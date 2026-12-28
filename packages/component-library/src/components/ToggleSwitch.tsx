import type { CSSProperties } from "react";
import type { ComponentDefinition, RenderProps } from "../types";
import {
  accessibleName,
  badQualityStyle,
  baseFont,
  designerStyle,
  entryDisabled,
  writeTarget,
} from "./shared";

export type ToggleSwitchProps = {
  accessibleLabel?: string;
  value?: boolean;
  tagPath?: string;
  onLabel: string;
  offLabel: string;
  onColor: string;
  offColor: string;
};

/** Boolean write-back pill switch. */
export const ToggleSwitch: ComponentDefinition<ToggleSwitchProps> = {
  kind: "ToggleSwitch",
  defaultProps: {
    accessibleLabel: "",
    value: false,
    tagPath: "",
    onLabel: "On",
    offLabel: "Off",
    onColor: "#16a34a",
    offColor: "#9aa5b1",
  },
  propsSchema: {
    accessibleLabel: { type: "string", label: "Accessible label", default: "" },
    value: { type: "boolean", label: "Value", default: false },
    tagPath: { type: "string", label: "Write tag path", default: "" },
    onLabel: { type: "string", label: "On label", default: "On" },
    offLabel: { type: "string", label: "Off label", default: "Off" },
    onColor: { type: "color", label: "On color", default: "#16a34a" },
    offColor: { type: "color", label: "Off color", default: "#9aa5b1" },
  },
  bindableProps: ["value"],
  Render: ToggleField,
};

interface ToggleAppearance {
  className?: string;
  button: CSSProperties;
  knob: CSSProperties;
  label: CSSProperties;
  track: (value: boolean, props: ToggleSwitchProps) => CSSProperties;
  handle: (value: boolean) => CSSProperties;
}

export function ToggleField({
  props,
  bindings,
  context,
  appearance = styles,
}: RenderProps<ToggleSwitchProps> & { appearance?: ToggleAppearance }) {
  const bound = bindings.value;
  const value = bound?.value.type === "bool" ? bound.value.value : props.value ?? false;
  const disabled = entryDisabled(context, bindings, "boolean");

  return (
    <button
      className={appearance.className}
      role="switch"
      aria-checked={value}
      aria-label={accessibleName(props.accessibleLabel, "Toggle switch")}
      type="button"
      disabled={disabled}
      onClick={() => {
        if (context.mode === "runtime" && !disabled && writeTarget(props.tagPath)) {
          context.onWriteTag(props.tagPath, { type: "bool", value: !value });
        }
      }}
      style={{
        ...appearance.button,
        ...appearance.track(value, props),
        opacity: disabled ? 0.55 : 1,
        ...badQualityStyle(bound),
        ...designerStyle(context.mode === "designer" ? context.isSelected : false),
      }}
    >
      <span style={{ ...appearance.knob, ...appearance.handle(value) }} />
      <span style={appearance.label}>{value ? props.onLabel : props.offLabel}</span>
    </button>
  );
}

const styles: ToggleAppearance = {
  track(value: boolean, props: ToggleSwitchProps): CSSProperties {
    const configured = value ? props.onColor : props.offColor;
    const standard = value ? ToggleSwitch.defaultProps.onColor : ToggleSwitch.defaultProps.offColor;
    if (configured && configured !== standard) return { background: configured };
    return value
      ? { background: "var(--primary-color, #16a34a)", color: "var(--on-primary, #ffffff)" }
      : { background: "var(--secondary-color, #9aa5b1)", color: "var(--on-secondary, #ffffff)" };
  },
  handle(value: boolean): CSSProperties {
    return { transform: value ? "translateX(26px)" : "translateX(0)" };
  },
  button: {
    position: "relative" as const,
    display: "inline-grid",
    alignItems: "center",
    minWidth: 86,
    height: 34,
    padding: "0 12px 0 42px",
    border: "1px solid transparent",
    borderRadius: 999,
    color: "#ffffff",
    fontFamily: baseFont,
    fontWeight: 700,
    cursor: "pointer",
  },
  knob: {
    position: "absolute" as const,
    left: 4,
    width: 26,
    height: 26,
    borderRadius: "50%",
    background: "var(--surface, #ffffff)",
    boxShadow: "0 1px 3px rgba(0,0,0,0.25)",
  },
  label: {
    justifySelf: "end",
    whiteSpace: "nowrap" as const,
  },
};
