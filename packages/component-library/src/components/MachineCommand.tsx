import type { ComponentDefinition, MachineAction } from "../types";
import { useContext, useEffect, useState } from "react";
import { observedDecision, stationCommandIcons, StationControls, uncertainCommandDetail } from "./Station";

export interface MachineCommandProps {
  label: string;
  action: string;
  appearance: "normal" | "mode" | "start" | "stop";
  blockedReason: string;
  confirmation: string;
  permitted?: boolean;
  actual?: boolean | number;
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
    actual: { type: "boolean", label: "Actual state or raw Real feedback (binding required)" },
  },
  bindableProps: ["permitted", "actual"],
  Render({ props, context, bindings }) {
    const station = useContext(StationControls);
    const action =
      context.mode === "runtime"
        ? context.machineActions?.get(props.action)
        : undefined;
    const { actual, permitted } = bindings;
    const spec = action?.setpoint;
    const raw = actual?.quality === "good" && actual.value.type === "real"
      ? actual.value.value : undefined;
    const engineering = raw === undefined || !spec ? undefined : (raw - spec.offset) / spec.scale;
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
      if (spec ? !Number.isFinite(engineering) : feedback === undefined) return "Feedback unavailable";
      if (permitted?.quality !== "good" || permitted.value.type !== "bool")
        return "Permissive unavailable";
      if (!permitted.value.value)
        return props.blockedReason?.trim() || "Conditions unmet";
      return "";
    }
    const reason = disabledReason();
    const result = action?.result;
    // Compact command bars reserve only two lines before clipping the status.
    const outcome = [
      (result === "timeout" || result === "unknown") && uncertainCommandDetail(action?.detail),
      result && `Request ${result}`,
      result === "rejected" && action?.detail?.replace(/_/g, " "),
      action?.requestId,
      action?.observed && observedDecision(action.observed),
    ].filter(Boolean).join(" · ");
    const blocked = result === "pending" ? "" : reason;
    const description = [outcome, blocked].filter(Boolean).join(" · ");
    if (action && (spec || action.unit || action.observed?.unit || (raw !== undefined && action.unavailable))) {
      const unit = action.unit ?? spec?.unit;
      return (
        <section aria-label={props.label} style={{ display: "grid", gap: 6, padding: 8, overflowWrap: "anywhere" }}>
          <strong>{props.label}</strong>
          <span>{spec && engineering !== undefined && Number.isFinite(engineering)
            ? `Actual ${Number(engineering.toPrecision(12))} ${spec.unit}`
            : raw !== undefined && !spec ? `Actual ${raw} raw` : "Actual unavailable"}</span>
          {spec && (
            <SetpointInput key={JSON.stringify([props.action, action.offerId])}
              action={action} label={props.label} confirmation={props.confirmation} reason={reason} />
          )}
          {action.requested !== undefined && <span>Requested {action.requested} {unit}</span>}
          {action.accepted !== undefined && <span>Accepted {action.accepted} {unit}</span>}
          <small role="status">{description}</small>
        </section>
      );
    }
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

function SetpointInput({ action, label, confirmation, reason }: {
  action: MachineAction;
  label: string;
  confirmation: string;
  reason: string;
}) {
  const [draft, setDraft] = useState("");
  const [reviewing, setReviewing] = useState(false);
  useEffect(() => {
    if (reason) setReviewing(false);
  }, [reason]);
  const spec = action.setpoint;
  if (!spec) return null;
  const { unit, min, max } = spec;
  const value = Number(draft);
  const valid = draft !== "" && Number.isFinite(value) && value >= min && value <= max &&
    Number.isFinite(value * spec.scale + spec.offset);
  return reviewing && valid && !reason ? (
    <>
      <span>{confirmation || `Change ${label}?`}</span>
      <button type="button" style={{ minHeight: 44 }} onClick={() => {
        setReviewing(false);
        action.request(value, true);
      }}>Confirm {value} {unit}</button>
      <button type="button" style={{ minHeight: 44 }} onClick={() => setReviewing(false)}>Cancel</button>
    </>
  ) : (
    <>
      <label>
        {label} ({min}–{max} {unit})
        <input type="number" min={min} max={max} step="any" disabled={!!reason}
          value={draft} onChange={(event) => setDraft(event.currentTarget.value)}
          aria-invalid={!!draft && !valid} style={{ width: "100%", minHeight: 44, boxSizing: "border-box" }} />
      </label>
      <button type="button" disabled={!!reason || !valid} style={{ minHeight: 44 }}
        onClick={() => setReviewing(true)}>Review {label}</button>
    </>
  );
}
