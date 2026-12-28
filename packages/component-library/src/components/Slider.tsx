import { useEffect, useRef, useState, type CSSProperties } from "react";
import type { ComponentDefinition, RenderProps } from "../types";
import {
  badQualityStyle,
  baseFont,
  clampNumber,
  designerStyle,
  entryDisabled,
  tagValueFromNumber,
  tagValueToNumber,
} from "./shared";

export type SliderProps = {
  value?: number;
  tagPath?: string;
  min: number;
  max: number;
  step: number;
  commitMode: "release" | "live";
  units: string;
};

/** Operator slider that writes numeric values on release or live drag. */
export const Slider: ComponentDefinition<SliderProps> = {
  kind: "Slider",
  defaultProps: {
    value: 50,
    tagPath: "",
    min: 0,
    max: 100,
    step: 1,
    commitMode: "release",
    units: "",
  },
  propsSchema: {
    value: { type: "number", label: "Value", default: 50 },
    tagPath: { type: "string", label: "Write tag path", default: "" },
    min: { type: "number", label: "Minimum", default: 0 },
    max: { type: "number", label: "Maximum", default: 100 },
    step: { type: "number", label: "Step", default: 1 },
    commitMode: {
      type: "select",
      label: "Commit mode",
      options: ["release", "live"],
      default: "release",
    },
    units: { type: "string", label: "Units", default: "" },
  },
  bindableProps: ["value"],
  Render(model) {
    return <SliderField key={model.props.tagPath} {...model} />;
  },
};

interface SliderAppearance {
  className?: string;
  shell: CSSProperties;
  input: CSSProperties;
  value: CSSProperties;
}

export function SliderField({
  props,
  bindings,
  context,
  appearance = styles,
}: RenderProps<SliderProps> & { appearance?: SliderAppearance }) {
  const bound = bindings.value;
  const max = props.max > props.min ? props.max : props.min + 1;
  const feedback = clampNumber(
    tagValueToNumber(bound?.value) ?? props.value ?? props.min,
    props.min,
    max,
  );
  const [draft, setDraft] = useState<{ value: number; dirty: boolean }>();
  const lastLiveWrite = useRef(0);
  const disabled = entryDisabled(context, bindings, "number");
  const value = draft?.value ?? feedback;

  useEffect(() => {
    if (disabled) setDraft(undefined);
  }, [disabled]);

  const commit = (next: number) => {
    if (context.mode !== "runtime" || disabled) return;
    context.onWriteTag(
      props.tagPath || "value",
      tagValueFromNumber(clampNumber(next, props.min, max)),
    );
  };
  const begin = () => setDraft((current) => current ?? { value: feedback, dirty: false });
  const cancel = () => setDraft(undefined);
  const release = () => {
    if (draft?.dirty) commit(draft.value);
    cancel();
  };

  return (
    <label
      className={appearance.className}
      aria-label="Slider"
      style={{
        ...appearance.shell,
        ...badQualityStyle(bound),
        ...designerStyle(context.mode === "designer" ? context.isSelected : false),
      }}
    >
      <input
        aria-label="Slider input"
        type="range"
        min={props.min}
        max={max}
        step={props.step}
        value={value}
        disabled={disabled}
        onChange={(event) => {
          const next = Number(event.currentTarget.value);
          setDraft({ value: next, dirty: true });
          if (props.commitMode === "live") {
            const now = Date.now();
            if (now - lastLiveWrite.current >= 33) {
              lastLiveWrite.current = now;
              commit(next);
            }
          }
        }}
        onPointerDown={begin}
        onMouseDown={begin}
        onTouchStart={begin}
        onPointerUp={release}
        onMouseUp={release}
        onTouchEnd={release}
        onPointerCancel={cancel}
        onTouchCancel={cancel}
        onBlur={cancel}
        style={appearance.input}
      />
      <span style={appearance.value}>
        {formatNumber(value)}
        {props.units ? ` ${props.units}` : ""}
      </span>
    </label>
  );
}

function formatNumber(value: number) {
  return Number.isInteger(value) ? String(value) : value.toFixed(2);
}

const styles = {
  shell: {
    display: "grid",
    gridTemplateColumns: "minmax(120px, 1fr) auto",
    gap: 10,
    alignItems: "center",
    minWidth: 220,
    padding: 8,
    border: "1px solid #cbd2d9",
    borderRadius: 8,
    background: "var(--surface, #ffffff)",
    fontFamily: baseFont,
  },
  input: {
    width: "100%",
  },
  value: {
    minWidth: 58,
    textAlign: "right" as const,
    color: "var(--text-primary, #1f2933)",
    fontVariantNumeric: "tabular-nums" as const,
  },
};
