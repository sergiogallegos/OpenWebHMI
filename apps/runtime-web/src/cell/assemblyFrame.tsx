import { StationAlarmHistory, StationProduction } from "./StationProduction";
import {
  ControlStatus,
  StationHeader,
  stationCommandIcons,
  stationIcons,
  type BoundValue,
  type MachineAction,
  type SessionIdentity,
} from "@openwebhmi/component-library";

export function assemblyFrame(
  values: Record<string, BoundValue | undefined>,
  connected: boolean,
  session: SessionIdentity | undefined,
  logout: () => void,
  actions: ReadonlyMap<string, MachineAction>,
  protocol: "OPC UA" | "Modbus TCP" | "EtherNet/IP" = "EtherNet/IP",
  projectId = "cell1",
) {
  function read(key: string) {
    const tag = values["cell/" + key];
    return connected && tag?.quality === "good" ? String(tag.value.value) : "—";
  }
  function percentage(key: string) {
    const value = Number(read(key));
    return Number.isFinite(value) ? value.toFixed(1) + "%" : "—";
  }
  const readOnly = protocol !== "EtherNet/IP";
  const state = read("state");
  return {
    icons: { ...stationIcons, Production: "M5 3h14v18H5zM8 8h8M8 12h8M8 16h5" },
    overviewDetail:
      projectId === "cell1-station" ? (
        <div className="station-efficiency" aria-label="OEE factors">
          <span>
            Availability <b>{percentage("availability")}</b>
          </span>
          <span>
            Performance <b>{percentage("performance")}</b>
          </span>
          <span>
            Quality <b>{percentage("yield")}</b>
          </span>
        </div>
      ) : undefined,
    alarmHistory:
      projectId === "cell1-station" ? (
        <StationAlarmHistory
          connected={connected}
          faultCode={read("faultCode")}
        />
      ) : undefined,
    production:
      projectId === "cell1-station" ? (
        <StationProduction
          total={read("total")}
          part={read("part")}
          result={read("result")}
          uptime={read("runSeconds")}
          elapsed={read("plannedSeconds")}
        />
      ) : undefined,
    commandIcons: stationCommandIcons,
    footerDetail: <>Elapsed · {read("clock")}</>,
    commandStatus: readOnly ? undefined : (
      <ControlStatus connected={connected} actions={actions} />
    ),
    renderHeader: (navigate: (page: string) => void) => (
      <StationHeader
        state={state}
        title={
          projectId === "cell1-station"
            ? "Station 01 · EtherNet/IP"
            : readOnly
              ? `${protocol} · Read only`
              : "EtherNet/IP · Simulation"
        }
        job="Cell 1 assembly"
        mode={read("mode")}
        alarms={read("alarms")}
        session={session}
        logout={logout}
        line={
          state === "Faulted"
            ? readOnly
              ? "Auto recovery"
              : "Reset required"
            : read("operation").replace(/^\d+\s+/, "")
        }
        onAlarms={() => navigate("Alarms")}
      />
    ),
  };
}
