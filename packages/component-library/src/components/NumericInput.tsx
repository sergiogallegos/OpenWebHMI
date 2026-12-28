import { useEffect, useState, type CSSProperties } from "react";
import type { ComponentDefinition, RenderProps } from "../types";
import {
  accessibleName,
  badQualityStyle,
  baseFont,
  designerStyle,
  entryDisabled,
  tagValueFromNumber,
  tagValueToNumber,
  writeTarget,
} from "./shared";

export type NumericInputProps = {
  accessibleLabel?: string;
  value?: number;
  tagPath?: string;
  min?: number;
  max?: number;
  step: number;
  disabled: boolean;
};

/** Operator-editable numeric input that writes a validated value on Enter or blur. */
export const NumericInput: ComponentDefinition<NumericInputProps> = {
  kind: "NumericInput",
  defaultProps: {
    accessibleLabel: "",
    value: 0,
    tagPath: "",
    step: 1,
    disabled: false,
  },
  propsSchema: {
    accessibleLabel: { type: "string", label: "Accessible label", default: "" },
    value: { type: "number", label: "Value", default: 0 },
    tagPath: { type: "string", label: "Write tag path", default: "" },
    min: { type: "number", label: "Minimum" },
    max: { type: "number", label: "Maximum" },
    step: { type: "number", label: "Step", default: 1 },
    disabled: { type: "boolean", label: "Disabled", default: false },
  },
  bindableProps: ["value"],
  Render(model) {
    return <NumericField key={model.props.tagPath} {...model} />;
  },
};

export function NumericField({
  props,
  bindings,
  context,
  style,
}: RenderProps<NumericInputProps> & { style?: CSSProperties }) {
  const bound = bindings.value;
  const disabled = props.disabled || (context.mode === "runtime" && entryDisabled(context, bindings, "number"));
  const feedback = String(tagValueToNumber(bound?.value) ?? props.value ?? 0);
  const [draft, setDraft] = useState<{ text: string; dirty: boolean }>();
  useEffect(() => {
    if (disabled) setDraft(undefined);
  }, [disabled]);

  const commit = () => {
    if (!draft?.dirty || context.mode !== "runtime" || disabled || !writeTarget(props.tagPath)) return;
    const parsed = Number(draft.text);
    if (!draft.text.trim() || !Number.isFinite(parsed)) {
      setDraft(undefined);
      return;
    }
    const clamped = clamp(parsed, props.min, props.max);
    context.onWriteTag(props.tagPath, tagValueFromNumber(clamped));
    setDraft({ text: String(clamped), dirty: false });
  };

  return (
    <input
      aria-label={accessibleName(props.accessibleLabel, "Numeric input")}
      disabled={disabled}
      min={props.min}
      max={props.max}
      step={props.step}
      type="number"
      value={draft?.text ?? feedback}
      onFocus={() => setDraft({ text: feedback, dirty: false })}
      onBlur={() => {
        commit();
        setDraft(undefined);
      }}
      onChange={(event) => setDraft({ text: event.currentTarget.value, dirty: true })}
      onKeyDown={(event) => {
        if (event.key === "Enter") commit();
      }}
      style={{
        ...(style ?? {
          width: 120,
          minHeight: 34,
          boxSizing: "border-box",
          padding: "6px 8px",
          border: "1px solid var(--secondary-color, #9aa5b1)",
          borderRadius: 6,
          background: disabled ? "var(--background, #f5f7fa)" : "var(--surface, #ffffff)",
          color: "var(--text-primary, #1f2933)",
          fontFamily: baseFont,
          fontVariantNumeric: "tabular-nums",
        }),
        ...badQualityStyle(bound),
        ...designerStyle(context.mode === "designer" ? context.isSelected : false),
      }}
    />
  );
}

function clamp(value: number, min: number | undefined, max: number | undefined): number {
  if (min !== undefined && value < min) {
    return min;
  }
  if (max !== undefined && value > max) {
    return max;
  }
  return value;
}
