import type { CSSProperties } from "react";
import type { ComponentDefinition, RenderProps } from "../types";
import {
  accessibleName,
  badQualityStyle,
  baseFont,
  designerStyle,
  entryDisabled,
  primitiveToTagValue,
  tagValueToPrimitive,
  writeTarget,
} from "./shared";

export type DropdownOption = {
  value: string | number | boolean;
  label: string;
};

export type DropdownProps = {
  accessibleLabel?: string;
  value?: string | number | boolean;
  tagPath?: string;
  options: DropdownOption[];
  placeholder: string;
};

/** Operator selection input that writes the selected primitive value. */
export const Dropdown: ComponentDefinition<DropdownProps> = {
  kind: "Dropdown",
  defaultProps: {
    accessibleLabel: "",
    value: "",
    tagPath: "",
    options: [
      { value: "auto", label: "Auto" },
      { value: "manual", label: "Manual" },
    ],
    placeholder: "Select...",
  },
  propsSchema: {
    accessibleLabel: { type: "string", label: "Accessible label", default: "" },
    value: { type: "string", label: "Value", default: "" },
    tagPath: { type: "string", label: "Write tag path", default: "" },
    options: {
      type: "objectList",
      label: "Options",
      default: [
        { value: "auto", label: "Auto" },
        { value: "manual", label: "Manual" },
      ],
    },
    placeholder: { type: "string", label: "Placeholder", default: "Select..." },
  },
  bindableProps: ["value"],
  Render: DropdownField,
};

export function DropdownField({
  props,
  bindings,
  context,
  className,
  style = styles.select,
}: RenderProps<DropdownProps> & {
  className?: string;
  style?: CSSProperties;
}) {
  const bound = bindings.value;
  const options = normalizeOptions(props.options);
  const current = tagValueToPrimitive(bound?.value) ?? props.value ?? "";
  const selected = options.find((option) => option.value === current);
  const disabled = entryDisabled(context, bindings, "option");

  return (
    <select
      className={className}
      aria-label={accessibleName(props.accessibleLabel, "Dropdown")}
      disabled={disabled}
      value={selected ? encodeValue(selected.value) : ""}
      onChange={(event) => {
        if (context.mode !== "runtime" || disabled || !writeTarget(props.tagPath)) {
          return;
        }
        const option = options.find((item) => encodeValue(item.value) === event.currentTarget.value);
        if (option) {
          context.onWriteTag(props.tagPath, primitiveToTagValue(option.value));
        }
      }}
      style={{
        ...style,
        ...badQualityStyle(bound),
        ...designerStyle(context.mode === "designer" ? context.isSelected : false),
      }}
    >
      <option value="" disabled>
        {props.placeholder}
      </option>
      {options.map((option) => (
        <option key={encodeValue(option.value)} value={encodeValue(option.value)}>
          {option.label}
        </option>
      ))}
    </select>
  );
}

function normalizeOptions(options: DropdownOption[] | undefined): DropdownOption[] {
  return Array.isArray(options)
    ? options.filter((option) => "value" in option && typeof option.label === "string")
    : [];
}

function encodeValue(value: string | number | boolean): string {
  return `${typeof value}:${String(value)}`;
}

const styles = {
  select: {
    minWidth: 160,
    minHeight: 34,
    padding: "6px 8px",
    border: "1px solid var(--secondary-color, #9aa5b1)",
    borderRadius: "var(--border-radius, 6px)",
    background: "var(--surface, #ffffff)",
    color: "var(--text-primary, #1f2933)",
    fontFamily: baseFont,
  },
};
