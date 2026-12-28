import { useEffect, useRef, useState, type CSSProperties } from "react";
import type { ComponentDefinition, RenderProps } from "../types";
import {
  accessibleName,
  badQualityStyle,
  baseFont,
  clampNumber,
  designerStyle,
  entryDisabled,
  tagValueFromNumber,
  tagValueToNumber,
  writeTarget,
} from "./shared";

export type SliderProps = {
  accessibleLabel?: string;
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
    accessibleLabel: "",
    value: 50,
    tagPath: "",
    min: 0,
    max: 100,
    step: 1,
    commitMode: "release",
    units: "",
  },
  propsSchema: {
    accessibleLabel: { type: "string", label: "Accessible label", default: "" },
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

const adjustmentKeys = new Set([
  "ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Home", "End", "PageUp", "PageDown",
]);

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
  const lastLiveWrite = useRef<{ time: number; value: number } | undefined>(undefined);
  const disabled = entryDisabled(context, bindings, "number");
  const value = draft?.value ?? feedback;

  const cancel = () => {
    lastLiveWrite.current = undefined;
    setDraft(undefined);
  };
  useEffect(() => {
    if (disabled) cancel();
  }, [disabled]);

  const commit = (next: number) => {
    if (context.mode !== "runtime" || disabled || !writeTarget(props.tagPath)) return;
    context.onWriteTag(
      props.tagPath,
      tagValueFromNumber(clampNumber(next, props.min, max)),
    );
  };
  const begin = () => setDraft((current) => current ?? { value: feedback, dirty: false });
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
        aria-label={accessibleName(props.accessibleLabel, "Slider input")}
        type="range"
        min={props.min}
        max={max}
        step={props.step}
        value={value}
        disabled={disabled}
        onChange={(event) => {
          const next = Number(event.currentTarget.value);
          if (props.commitMode === "live") {
            const now = Date.now();
            const last = lastLiveWrite.current;
            if (!last || (last.value !== next && now - last.time >= 33)) {
              lastLiveWrite.current = { time: now, value: next };
              commit(next);
            }
          }
          // Flush the throttled tail on release, never a value already sent during this edit.
          setDraft({ value: next, dirty: next !== lastLiveWrite.current?.value });
        }}
        onPointerDown={begin}
        onMouseDown={begin}
        onTouchStart={begin}
        onPointerUp={release}
        onMouseUp={release}
        onTouchEnd={release}
        onPointerCancel={cancel}
        onTouchCancel={cancel}
        onKeyUp={(event) => {
          if (adjustmentKeys.has(event.key)) release();
        }}
        onBlur={release}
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
    border: "1px solid var(--secondary-color, #cbd2d9)",
    borderRadius: 8,
    background: "var(--surface, #ffffff)",
    fontFamily: baseFont,
  },
  input: {
    accentColor: "var(--primary-color, auto)",
    width: "100%",
  },
  value: {
    minWidth: 58,
    textAlign: "right" as const,
    color: "var(--text-primary, #1f2933)",
    fontVariantNumeric: "tabular-nums" as const,
  },
};
