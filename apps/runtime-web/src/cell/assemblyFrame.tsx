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
) {
  function read(key: string) {
    const tag = values["cell/" + key];
    return connected && tag?.quality === "good" ? String(tag.value.value) : "—";
  }
  const readOnly = protocol !== "EtherNet/IP";
  const state = read("state");
  return {
    icons: stationIcons,
    commandIcons: stationCommandIcons,
    footerDetail: <>Elapsed · {read("clock")}</>,
    commandStatus: readOnly ? undefined : <ControlStatus connected={connected} actions={actions} />,
    renderHeader: (navigate: (page: string) => void) => (
      <StationHeader
        state={state}
        title={readOnly ? `${protocol} · Read only` : "EtherNet/IP · Simulation"}
        job="Cell 1 assembly"
        mode={read("mode")}
        alarms={read("alarms")}
        session={session}
        logout={logout}
        line={
          state === "Faulted"
            ? (readOnly ? "Auto recovery" : "Reset required")
            : read("operation").replace(/^\d+\s+/, "")
        }
        onAlarms={() => navigate("Alarms")}
      />
    ),
  };
}
