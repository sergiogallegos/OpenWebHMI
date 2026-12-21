import type { ComponentDefinition } from "../types";

export interface MachineCommandProps {
  label: string;
  action: string;
  appearance: "normal" | "mode" | "start" | "stop";
  blockedReason: string;
  confirmation: string;
  permitted?: boolean;
  actual?: boolean;
}

export const MachineCommand: ComponentDefinition<MachineCommandProps> = {
  kind: "MachineCommand",
  defaultProps: {
    appearance: "normal",
    label: "Start",
    action: "machine.start",
    blockedReason: "Start conditions unmet",
    confirmation: "",
  },
  propsSchema: {
    appearance: {
      type: "select",
      label: "Appearance",
      options: ["normal", "mode", "start", "stop"],
    },
    label: { type: "string", label: "Button label" },
    action: { type: "string", label: "Action ID" },
    blockedReason: { type: "string", label: "Blocked reason" },
    confirmation: { type: "string", label: "Confirmation prompt" },
    permitted: { type: "boolean", label: "Permissive (binding required)" },
    actual: { type: "boolean", label: "Actual state (binding required)" },
  },
  bindableProps: ["permitted", "actual"],
  Render({ props, context, bindings }) {
    const action =
      context.mode === "runtime"
        ? context.machineActions?.get(props.action)
        : undefined;
    const { actual, permitted } = bindings;
    const feedback =
      actual?.quality === "good" && actual.value.type === "bool"
        ? actual.value.value
        : undefined;
    function disabledReason() {
      if (context.mode === "designer") return "Design preview";
      if (context.connected !== true) return "Connection unavailable";
      if (!action) return "Action unavailable";
      if (action.unavailable) return action.unavailable;
      if (action.result === "pending") return "Request pending";
      if (feedback === undefined) return "Feedback unavailable";
      if (permitted?.quality !== "good" || permitted.value.type !== "bool")
        return "Permissive unavailable";
      if (!permitted.value.value)
        return props.blockedReason?.trim() || "Conditions unmet";
      return "";
    }
    const reason = disabledReason();
    return (
      <button
        type="button"
        className={
          feedback && props.appearance === "mode"
            ? "selected"
            : "command-" + props.appearance
        }
        aria-label={props.label}
        aria-pressed={feedback}
        title={reason || undefined}
        aria-description={reason || undefined}
        disabled={Boolean(reason)}
        style={{ minHeight: 48 }}
        onClick={() => {
          if (reason || !action) return;
          if (!props.confirmation || window.confirm(props.confirmation))
            action.request();
        }}
      >
        {props.label}
        {action?.result && (
          <small style={{ display: "block" }}>
            Request {action.result}
            {action.result === "rejected" &&
              action.detail &&
              " · " + action.detail.replace(/_/g, " ")}
            {action.result === "timeout" && " · Check actual state"}
          </small>
        )}
        {reason && action?.result !== "pending" && (
          <small className="command-reason" style={{ display: "block" }}>
            {reason}
          </small>
        )}
      </button>
    );
  },
};
