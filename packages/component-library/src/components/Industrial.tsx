import {
  type ReactElement,
  Children,
  cloneElement,
  createContext,
  isValidElement,
  useContext,
} from "react";
import type {
  ComponentDefinition,
  RenderProps,
  RuntimeContext,
  DesignerContext,
  BoundValue,
} from "../types";
import { MachineCommand, type MachineCommandProps } from "./MachineCommand";
import "./Industrial.css";

type Context = RuntimeContext | DesignerContext;
function live(binding: BoundValue | undefined, context: Context) {
  if (
    context.mode !== "runtime" ||
    context.connected === false ||
    binding?.quality !== "good"
  )
    return undefined;
  return binding.value.value;
}
function text(binding: BoundValue | undefined, context: Context) {
  const value = live(binding, context);
  return typeof value === "string" ? value.trim() : undefined;
}
const unavailable = "Unavailable";
const valueField = {
  type: "string",
  label: "Value (binding required)",
} as const;

interface KpiProps {
  label: string;
  decimals: number;
  unit: string;
  accent: string;
  value?: number;
}
export const KpiCard: ComponentDefinition<KpiProps> = {
  kind: "KpiCard",
  defaultProps: {
    label: "Inspected",
    decimals: 0,
    unit: "",
    accent: "#2872da",
  },
  propsSchema: {
    label: { type: "string", label: "Metric" },
    decimals: { type: "number", label: "Decimal places" },
    unit: { type: "string", label: "Unit" },
    accent: { type: "color", label: "Accent" },
    value: { type: "number", label: "Value (binding required)" },
  },
  bindableProps: ["value"],
  Render({ props, context, bindings }) {
    const value = live(bindings.value, context);
    const number =
      typeof value === "number" && Number.isFinite(value)
        ? value.toFixed(Math.min(8, Math.max(0, props.decimals)))
        : undefined;
    const accent = props.accent === "#2872da" ? "var(--accent, #2872da)" : props.accent;
    return (
      <div
        className="ow-kpi"
        data-quality={bindings.value?.quality}
        style={{ borderTopColor: number ? `var(--kpi-line, ${accent})` : "var(--text-secondary, #8997a6)" }}
      >
        <span>{props.label}</span>
        <output aria-label={props.label}>
          {number ?? unavailable}
          {number && props.unit && <span>{props.unit}</span>}
        </output>
      </div>
    );
  },
};

interface StatusProps {
  state?: string;
  mode?: string;
  alarms?: number;
}
export const MachineStatusBar: ComponentDefinition<StatusProps> = {
  kind: "MachineStatusBar",
  defaultProps: {},
  propsSchema: {
    state: { type: "string", label: "Machine state (binding required)" },
    mode: { type: "string", label: "Operating mode" },
    alarms: { type: "number", label: "Active alarm count" },
  },
  bindableProps: ["state", "mode", "alarms"],
  Render({ bindings, context }) {
    const state = text(bindings.state, context);
    const alarms = live(bindings.alarms, context);
    const tone =
      state === "Running" ? "good" : state === "Faulted" ? "fault" : "neutral";
    return (
      <div className="ow-state" aria-label="Machine status">
        <strong className="ow-badge" data-tone={tone}>
          {state || unavailable}
        </strong>
        {"mode" in bindings && (
          <span>Mode · {text(bindings.mode, context) || unavailable}</span>
        )}
        {"alarms" in bindings && (
          <span>
            Alarms ·{" "}
            {typeof alarms === "number" &&
            Number.isSafeInteger(alarms) &&
            alarms >= 0
              ? alarms
              : unavailable}
          </span>
        )}
      </div>
    );
  },
};

interface MessageProps {
  message?: string;
  alarm?: string;
}
export const OperatorMessage: ComponentDefinition<MessageProps> = {
  kind: "OperatorMessage",
  defaultProps: {},
  propsSchema: {
    message: { type: "string", label: "Normal instruction" },
    alarm: { type: "string", label: "Priority instruction (empty when clear)" },
  },
  bindableProps: ["message", "alarm"],
  Render({ bindings, context }) {
    const alarm = "alarm" in bindings ? text(bindings.alarm, context) : "";
    const message =
      alarm === undefined
        ? "Alarm status unavailable"
        : alarm || text(bindings.message, context) || "Instruction unavailable";
    return (
      <span className="ow-message" role={alarm ? "alert" : "status"}>
        {message}
      </span>
    );
  },
};

export const MachineNavigation = createContext<
  ReadonlyMap<string, () => void> | undefined
>(undefined);
interface DeviceProps {
  label: string;
  healthyText: string;
  faultText: string;
  detailPage: string;
  simulationTag?: string;
  neutralWhenFalse: boolean;
  healthy?: boolean;
  hz?: number;
}
export const DeviceCard: ComponentDefinition<DeviceProps> = {
  kind: "DeviceCard",
  defaultProps: {
    label: "Device",
    healthyText: "Online",
    faultText: "Fault",
    detailPage: "",
    simulationTag: "",
    neutralWhenFalse: false,
  },
  propsSchema: {
    label: { type: "string", label: "Device name" },
    healthyText: { type: "string", label: "True text" },
    faultText: { type: "string", label: "False text" },
    neutralWhenFalse: { type: "boolean", label: "Neutral when false" },
    simulationTag: { type: "string", label: "Simulation faceplate tag" },
    detailPage: { type: "string", label: "Detail page name" },
    healthy: { type: "boolean", label: "Healthy (binding required)" },
    hz: { type: "number", label: "Drive frequency in Hz (binding required)" },
  },
  bindableProps: ["healthy", "hz"],
  Render({ props, context, bindings, children }) {
    const navigate = useContext(MachineNavigation)?.get(props.detailPage);
    const healthy = live(bindings.healthy, context);
    const hz = live(bindings.hz, context);
    const frequency = typeof hz === "number" && Number.isFinite(hz) ? hz : undefined;
    const hasFrequency = "hz" in bindings;
    const tone =
      typeof healthy !== "boolean"
        ? "neutral"
        : healthy
          ? "good"
          : props.neutralWhenFalse
            ? "neutral"
            : "fault";
    const state =
      typeof healthy !== "boolean"
        ? unavailable
        : healthy
          ? props.healthyText
          : props.faultText;
    const content = (
      <>
        <span>{props.label}</span>
        {hasFrequency && (
          <output aria-label={props.label + " frequency"}>
            {frequency === undefined ? unavailable : frequency + " Hz"}
          </output>
        )}
        <strong className="ow-badge" data-tone={tone}>
          {state}
        </strong>
      </>
    );
    if (
      props.simulationTag &&
      context.mode === "runtime" &&
      context.simulation === true
    ) {
      const commands = Children.toArray(children).filter(
        (child) =>
          isValidElement(child) && child.type === MachineCommand.Render,
      );
      return (
        <details className="ow-faceplate">
          <summary className="ow-device">{content}</summary>
          <div
            className="ow-faceplate-body"
            role="group"
            aria-label={props.label + " controls"}
          >
            <div>
              <small>Simulated feedback · BOOL</small>
              <code>{props.simulationTag}</code>
            </div>
            {context.connected !== true || typeof healthy !== "boolean" || (hasFrequency && frequency === undefined) ? (
              <span>Feedback unavailable</span>
            ) : commands.length ? (
              commands
            ) : (
              <span>Feedback only</span>
            )}
          </div>
        </details>
      );
    }
    return props.detailPage && navigate && context.mode === "runtime" ? (
      <button
        aria-label={props.label + " " + state}
        className="ow-device"
        type="button"
        onClick={navigate}
        title={"Open " + props.detailPage}
      >
        {content}
      </button>
    ) : (
      <div className="ow-device">{content}</div>
    );
  },
};

interface ResultProps {
  label: string;
  value?: string;
  part?: string;
}
export const ResultIndicator: ComponentDefinition<ResultProps> = {
  kind: "ResultIndicator",
  defaultProps: { label: "Last inspection" },
  propsSchema: {
    label: { type: "string", label: "Caption" },
    value: valueField,
    part: { type: "string", label: "Part ID" },
  },
  bindableProps: ["value", "part"],
  Render({ context, bindings, props }) {
    const part = text(bindings.part, context);
    const result = text(bindings.value, context);
    const valid =
      (!("part" in bindings) || part) &&
      result &&
      ["Pass", "Reject", "Fail", "Pending"].includes(result);
    const tone =
      !valid || result === "Pending"
        ? "neutral"
        : result === "Pass"
          ? "good"
          : "fault";
    return (
      <div className="ow-result">
        {props.label}
        {"part" in bindings && <strong>{part || "—"}</strong>}
        <b className="ow-badge" data-tone={tone}>
          {valid ? result : unavailable}
        </b>
      </div>
    );
  },
};

interface SelectorProps {
  label: string;
}
export const ModeSelector: ComponentDefinition<SelectorProps> = {
  kind: "ModeSelector",
  defaultProps: { label: "Operating mode" },
  propsSchema: { label: { type: "string", label: "Mode group name" } },
  bindableProps: [],
  Render({ props, children, context }) {
    const items = Children.toArray(children);
    const commands = items.filter(
      (child): child is ReactElement<RenderProps<MachineCommandProps>> =>
        isValidElement(child) && child.type === MachineCommand.Render,
    );
    if (commands.length < 2 || commands.length !== items.length)
      return <span>Add one MachineCommand per mode (at least two).</span>;
    const states = commands.map((child) =>
      live(child.props.bindings.actual, context),
    );
    const valid =
      states.every((state) => typeof state === "boolean") &&
      states.filter(Boolean).length === 1;
    const pending = commands.some(
      (child) =>
        context.mode === "runtime" &&
        context.machineActions?.get(child.props.props.action)?.result ===
          "pending",
    );
    return (
      <div className="ow-modes" role="group" aria-label={props.label}>
        {commands.map((child, index) => {
          const { props: command, bindings } = child.props;
          const blocked = pending || states[index] === true;
          const denied: BoundValue = {
            value: { type: "bool", value: false },
            quality: "good",
            ts: 0,
          };
          return cloneElement(child, {
            props: {
              ...command,
              appearance: "mode",
              blockedReason: pending
                ? "Request pending"
                : blocked
                  ? "Mode selected"
                  : command.blockedReason,
            },
            bindings: {
              ...bindings,
              actual: valid ? bindings.actual : undefined,
              permitted: blocked ? denied : bindings.permitted,
            },
          });
        })}
        {!valid && (
          <span role="status">Mode feedback unavailable or inconsistent</span>
        )}
      </div>
    );
  },
};
