import type { ComponentDefinition } from "../types";
import { useContext } from "react";
import { stationCommandIcons, StationControls } from "./Station";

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
    const station = useContext(StationControls);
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
    const result = action?.result;
    const detail =
      result === "timeout"
        ? "Check actual state"
        : result === "rejected"
          ? action?.detail?.replace(/_/g, " ")
          : undefined;
    const outcome = result
      ? [`Request ${result}`, detail].filter(Boolean).join(" · ")
      : "";
    const blocked = result === "pending" ? "" : reason;
    const description = [outcome, blocked].filter(Boolean).join(" · ");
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
        title={description || undefined}
        aria-description={description || undefined}
        disabled={Boolean(reason)}
        style={{ minHeight: 48 }}
        onClick={() => {
          if (reason || !action) return;
          if (!props.confirmation || window.confirm(props.confirmation))
            action.request();
        }}
      >
        <span className="ow-command-label">
          {props.appearance === "start" || props.appearance === "stop" ? (
            <svg
              aria-hidden="true"
              width="18"
              height="18"
              viewBox="0 0 20 20"
              fill="currentColor"
            >
              {props.appearance === "start" ? (
                <path d="M4 2 18 10 4 18Z" />
              ) : (
                <rect x="3" y="3" width="14" height="14" rx="2" />
              )}
            </svg>
          ) : context.mode === "runtime" ? (
            (
              context.machineFrame?.commandIcons ??
              (station ? stationCommandIcons : undefined)
            )?.get(props.action)
          ) : null}
          {props.label}
        </span>
        {!station &&
          !(
            context.mode === "runtime" && context.machineFrame?.commandStatus
          ) && (
            <small className="ow-command-status" style={{ display: "block" }}>
              {outcome}
              {blocked && (
                <span className="command-reason">
                  {outcome && " · "}
                  {blocked}
                </span>
              )}
            </small>
          )}
      </button>
    );
  },
};
