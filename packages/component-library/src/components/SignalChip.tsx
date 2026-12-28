import type { BoundValue, ComponentDefinition, RenderProps } from "../types";
import { baseFont } from "./shared";

interface SignalProps {
  label: string;
  active: string;
  inactive: string;
  value?: boolean;
}

function readBoolean(
  value: BoundValue | undefined,
  context: RenderProps<SignalProps>["context"],
) {
  if (
    context.mode !== "runtime" ||
    context.connected === false ||
    value?.quality !== "good" ||
    value.value.type !== "bool"
  )
    return undefined;
  return value.value.value;
}

export const SignalChip: ComponentDefinition<SignalProps> = {
  kind: "SignalChip",
  defaultProps: { label: "Signal", active: "On", inactive: "Off" },
  propsSchema: {
    label: { type: "string", label: "Signal name" },
    active: { type: "string", label: "True text" },
    inactive: { type: "string", label: "False text" },
    value: { type: "boolean", label: "Value (binding required)" },
  },
  bindableProps: ["value"],
  Render({ props, bindings, context }) {
    const state = readBoolean(bindings.value, context);
    const text =
      state === undefined
        ? "Unavailable"
        : state
          ? props.active
          : props.inactive;
    const appearance = state === undefined
      ? { color: "var(--text-secondary, #52647a)", background: "var(--background, #edf1f5)" }
      : state
        ? {
            color: "var(--text-primary, #08674e)",
            background: "var(--surface, #def6ec)",
            boxShadow: "inset 4px 0 var(--accent, transparent)",
          }
        : {
            color: "var(--text-primary, #92430d)",
            background: "var(--surface, #fff0dc)",
            boxShadow: "inset 4px 0 var(--warning, transparent)",
          };
    return (
      <span
        style={{
          display: "inline-flex",
          alignItems: "center",
          gap: 10,
          fontFamily: baseFont,
          ...appearance,
          padding: "9px 14px",
          borderRadius: 8,
        }}
      >
        {props.label} <strong>{text}</strong>
      </span>
    );
  },
};

interface PermissiveProps {
  title: string;
  tagPaths: string[];
  labels: string[];
}

export const PermissiveList: ComponentDefinition<PermissiveProps> = {
  kind: "PermissiveList",
  defaultProps: { title: "Start conditions", tagPaths: [], labels: [] },
  propsSchema: {
    title: { type: "string", label: "Heading" },
    tagPaths: { type: "stringList", label: "Boolean tag paths (true permits)" },
    labels: { type: "stringList", label: "Condition names in tag order" },
  },
  bindableProps: [],
  Render({ props, context }) {
    const paths = Array.isArray(props.tagPaths) ? props.tagPaths : [];
    const rows = paths.map((path, index) => {
      const value =
        context.mode === "runtime" && typeof path === "string"
          ? context.liveValues?.[path]
          : undefined;
      const label = Array.isArray(props.labels)
        ? props.labels[index]
        : undefined;
      return {
        value,
        label: typeof label === "string" && label ? label : String(path),
      };
    });
    const satisfied = rows.filter(
      (row) => readBoolean(row.value, context) === true,
    ).length;
    return (
      <section
        aria-label={props.title}
        style={{
          fontFamily: baseFont,
          background: "var(--surface, #fff)",
          color: "var(--text-primary, #122942)",
          padding: 18,
          borderRadius: 10,
        }}
      >
        <strong>
          {props.title} ·{" "}
          {rows.length
            ? satisfied + " / " + rows.length + " met"
            : "No conditions configured"}
        </strong>
        <div
          style={{ display: "flex", flexWrap: "wrap", gap: 10, marginTop: 12 }}
        >
          {rows.map(({ value, label }, index) => (
            <SignalChip.Render
              key={index}
              props={{ label, active: "Met", inactive: "Blocked" }}
              bindings={{ value }}
              context={context}
            />
          ))}
        </div>
      </section>
    );
  },
};
