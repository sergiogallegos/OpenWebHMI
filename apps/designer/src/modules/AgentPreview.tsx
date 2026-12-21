import { useState, useReducer } from "react";
import { ViewRenderer, projectPalettes } from "@openwebhmi/component-library";
import {
  initial,
  transition,
  values,
  parseSnapshot,
  type Snapshot,
} from "../lib/agentPreview";
import { paletteStyle } from "./ProjectPalette";
import { LegalSource } from "./LegalSource";
import "./MachineWizard.css";
import "./AgentPreview.css";

interface SimulationProps {
  snapshot: Snapshot;
}
function Simulation({ snapshot }: SimulationProps) {
  const [state, send] = useReducer(transition, initial);
  return (
    <>
      <div className="mw-row mw-top">
        <strong>Local simulation · {snapshot.palette}</strong>
        <button disabled={!state.running} onClick={() => send("tick")}>
          Advance one cycle
        </button>
        <button onClick={() => send(state.fault ? "clear" : "fault")}>
          {state.fault ? "Clear fault" : "Simulate fault"}
        </button>
      </div>
      <ViewRenderer
        view={snapshot.view}
        projectId="simulation"
        connected
        simulation
        boundValues={values(snapshot, state)}
        machineActions={
          new Map([
            ["simulation.auto", { request: () => send("auto") }],
            ["simulation.manual", { request: () => send("manual") }],
            ["simulation.single", { request: () => send("single") }],
            ["simulation.start", { request: () => send("start") }],
            ["simulation.stop", { request: () => send("stop") }],
          ])
        }
        onWriteTag={() => {}}
        onReadHistory={async () => []}
        onSubscribeAlarms={() => () => {}}
        onAckAlarm={() => {}}
      />
    </>
  );
}
interface AgentPreviewProps {
  close: () => void;
}
export function AgentPreview({ close }: AgentPreviewProps) {
  const [snapshot, setSnapshot] = useState<Snapshot>();
  const [error, setError] = useState("");
  const [revision, setRevision] = useState(0);
  const [loading, setLoading] = useState(false);
  async function open(file: File) {
    setLoading(true);
    try {
      if (file.size > 1048576) throw Error("Preview exceeds 1 MiB");
      const source = await new Promise<string>((resolve, reject) => {
        const reader = new FileReader();
        reader.onload = () => resolve(String(reader.result));
        reader.onerror = () => reject(Error("Unable to read preview"));
        reader.readAsText(file);
      });
      setSnapshot(parseSnapshot(source));
      setRevision((value) => value + 1);
      setError("");
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : "Invalid preview");
    } finally {
      setLoading(false);
    }
  }
  return (
    <main
      className="mw agent-preview"
      data-project-theme={snapshot?.palette}
      data-theme={snapshot?.mode}
      style={{
        height: "100dvh",
        ...(snapshot
          ? paletteStyle({
              ...projectPalettes[snapshot.palette],
              mode: snapshot.mode,
            })
          : {}),
      }}
    >
      <div className="mw-row mw-top">
        <strong>Project preview</strong>
        <label>
          Preview JSON{" "}
          <input
            disabled={loading}
            type="file"
            accept=".json,application/json"
            onChange={(event) => {
              const file = event.currentTarget.files?.[0];
              event.currentTarget.value = "";
              if (file) void open(file);
            }}
          />
        </label>
        <button onClick={close}>Back to Designer</button>
      </div>
      {error && <p role="alert">Could not open preview. {error}</p>}
      {snapshot ? (
        <Simulation key={revision} snapshot={snapshot} />
      ) : (
        <section className="mw-shell">
          <h2>Review a generated HMI</h2>
          <p>
            Run this command from the parent of your project, then choose the
            resulting file above.
          </p>
          <pre>owhmi project preview assembly &gt; preview.json</pre>
          <p>
            Controls use synthetic feedback in this tab. No controller, gateway
            or Python process is required.
          </p>
        </section>
      )}
      <LegalSource />
    </main>
  );
}
