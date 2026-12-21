import "./Industrial.css";
import type { ComponentDefinition } from "../types";

interface ConveyorProps {
  running: boolean;
  blocked: boolean;
  online?: boolean;
}
export function Conveyor({ running, blocked, online = true }: ConveyorProps) {
  return (
    <dl className="ow-line-status" aria-label="Inspection line feedback">
      <div>
        <dt>Drive</dt>
        <dd className="ow-badge" data-tone={running ? "good" : "neutral"}>
          {running ? "Running" : "Stopped"}
        </dd>
      </div>
      <div>
        <dt>Inspection head</dt>
        <dd className="ow-badge" data-tone={online ? "good" : "fault"}>
          {online ? "Online" : "Offline"}
        </dd>
      </div>
      <div>
        <dt>Outfeed</dt>
        <dd className="ow-badge" data-tone={blocked ? "fault" : "good"}>
          {blocked ? "Blocked" : "Clear"}
        </dd>
      </div>
    </dl>
  );
}

interface LineProps {
  running?: boolean;
  outfeedClear?: boolean;
  vision?: boolean;
}
export const InspectionConveyor: ComponentDefinition<LineProps> = {
  kind: "InspectionConveyor",
  defaultProps: {},
  propsSchema: {
    running: { type: "boolean", label: "Drive running feedback" },
    outfeedClear: { type: "boolean", label: "Outfeed clear" },
    vision: { type: "boolean", label: "Inspection head online" },
  },
  bindableProps: ["running", "outfeedClear", "vision"],
  Render({ context, bindings }) {
    function read(key: string) {
      const signal = bindings[key];
      return context.mode === "runtime" &&
        context.connected === true &&
        signal?.quality === "good" &&
        signal.value.type === "bool"
        ? signal.value.value
        : undefined;
    }
    const running = read("running"),
      clear = read("outfeedClear"),
      online = read("vision");
    if (running === undefined || clear === undefined || online === undefined)
      return <div role="status">Conveyor feedback unavailable</div>;
    return <Conveyor running={running} blocked={!clear} online={online} />;
  },
};
