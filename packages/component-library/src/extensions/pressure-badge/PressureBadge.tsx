import type { ComponentNode } from "@openwebhmi/protocol";
import type { ComponentDefinition } from "../../types";
import manifest from "./manifest.json";
import "./styles.css";

type PressureProps = {
  packageVersion: string;
  label: string;
  value?: number;
};

/** Validate authored nodes before applying defaults or collecting subscriptions. */
export function pressureBadgeIssue(node: ComponentNode): string | undefined {
  if (node.kind !== manifest.kind) return;
  const props = node.props;
  if (
    !props || typeof props !== "object" || Array.isArray(props) ||
    !("packageVersion" in props) || props.packageVersion !== manifest.version
  ) {
    return `PressureBadge requires packageVersion ${manifest.version}.`;
  }
  if (Object.keys(props).some((key) => !Object.prototype.hasOwnProperty.call(manifest.props, key))) {
    return "PressureBadge has unsupported properties.";
  }
  if (
    !("label" in props) || typeof props.label !== "string" ||
    !props.label || /\p{Cc}|^\p{White_Space}|\p{White_Space}$/u.test(props.label) ||
    Array.from(props.label).length > manifest.props.label.maxLength
  ) {
    return "PressureBadge requires a trimmed label of 1–48 characters without control characters.";
  }
  if ("value" in props && !Number.isFinite(props.value)) {
    return "PressureBadge requires a finite numeric value.";
  }
  if (node.children.length) return "PressureBadge accepts no children.";
  const [binding] = node.bindings;
  if (binding && (
    node.bindings.length !== 1 || binding.prop !== "value" ||
    binding.source.kind !== "tag" || !binding.source.path.trim() ||
    Object.keys(binding).length !== 2 || Object.keys(binding.source).length !== 2
  )) {
    return "PressureBadge accepts one optional tag binding on value.";
  }
}

const states = {
  good: "Good", bad: "Bad", stale: "Stale", uncertain: "Uncertain",
  unavailable: "Unavailable", static: "Static",
};

/** A read-only numeric pressure in kPa with explicit feedback quality. */
export const PressureBadge: ComponentDefinition<PressureProps> = {
  kind: manifest.kind,
  defaultProps: { packageVersion: manifest.version, label: "Header pressure" },
  propsSchema: {
    packageVersion: { type: "select", label: "Package version", options: [manifest.version], default: manifest.version },
    label: { type: "string", label: "Label", default: "Header pressure" },
    value: { type: "number", label: "Static pressure (kPa)" },
  },
  bindableProps: ["value"],
  Render({ props, bindings }) {
    const sample = bindings.value;
    // Missing feedback must never look like a configured static reading.
    const value = "value" in bindings ? sample?.value.value : props.value;
    const quality = sample && sample.quality !== "good" ? sample.quality
      : !Number.isFinite(value) ? "unavailable"
      : sample ? "good" : "static";
    const reading = typeof value === "number" && (quality === "good" || quality === "static")
      ? value.toFixed(1) : "—";
    return (
      <div className={manifest.style_scope} role="group" aria-label={props.label} data-quality={quality}>
        <span>{props.label}</span>
        <strong>{reading} kPa</strong>
        <small>{states[quality]}</small>
      </div>
    );
  },
};
