import { useEffect, useRef, useState, useReducer } from "react";
import { ViewRenderer, projectPalettes } from "@openwebhmi/component-library";
import {
  initial,
  transition,
  simulationActions,
  values,
  parsePreviewFile,
  type Snapshot,
} from "../lib/agentPreview";
import { paletteStyle } from "./ProjectPalette";
import { LegalSource } from "./LegalSource";
import { LiveInspection } from "./LiveInspection";
import { watchWorkspace, type WorkspaceSession } from "../lib/workspacePreview";
import "./MachineWizard.css";
import "./AgentPreview.css";

interface SimulationProps {
  snapshot: Snapshot;
}
function Simulation({ snapshot }: SimulationProps) {
  const [state, send] = useReducer(transition, initial);
  return (
    <>
      {snapshot.pump ? (
        <div className="mw-row mw-top">
          <strong>PressureBadge · fixed simulation values</strong>
        </div>
      ) : (
        <div className="mw-row mw-top">
          <strong>Local simulation · {snapshot.palette}</strong>
          <button disabled={!state.running} onClick={() => send("tick")}>
            Advance one cycle
          </button>
          <button onClick={() => send(state.fault ? "clear" : "fault")}>
            {state.fault ? "Clear fault" : "Simulate fault"}
          </button>
        </div>
      )}
      <ViewRenderer
        view={snapshot.view}
        projectTheme={snapshot.palette}
        projectId="simulation"
        connected
        simulation
        boundValues={values(snapshot, state)}
        machineActions={snapshot.pump ? undefined : simulationActions(snapshot, state, send)}
        onWriteTag={() => {}}
        onReadHistory={async () => []}
        onSubscribeAlarms={() => () => {}}
        onAckAlarm={() => {}}
      />
    </>
  );
}
type AgentPreviewProps =
  | { close: () => void; workspace?: never }
  | { workspace: WorkspaceSession; close?: never };
interface PreviewHandle {
  getFile(): Promise<File>;
}
const browser = window as Window & {
  showOpenFilePicker?: () => Promise<PreviewHandle[]>;
};
function readPreview(file: File) {
  if (file.size > 1048576) throw Error("Preview exceeds 1 MiB");
  return new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result));
    reader.onerror = () => reject(Error("Unable to read preview"));
    reader.readAsText(file);
  });
}
export function AgentPreview({ close, workspace }: AgentPreviewProps) {
  const [snapshot, setSnapshot] = useState<Snapshot>();
  const [error, setError] = useState("");
  const [instance, setInstance] = useState(0);
  const [loading, setLoading] = useState(false);
  const [handle, setHandle] = useState<PreviewHandle>();
  const [paused, setPaused] = useState(false);
  const [inspecting, setInspecting] = useState(false);
  const accepted = useRef<string | undefined>(undefined);
  const revision = useRef<string | null>(null);
  const refresh = useRef<() => void>(() => {});

  useEffect(() => {
    if (!workspace?.connect || paused) return;
    const watcher = watchWorkspace(
      workspace.connect,
      () => revision.current,
      (next) => {
        revision.current = next.revision ?? null;
        setSnapshot(next);
        setInstance((value) => value + 1);
      },
      setError,
    );
    refresh.current = watcher.check;
    return watcher.stop;
  }, [workspace, paused]);

  async function open(file: File | PreviewHandle, active = () => true) {
    try {
      const source = await readPreview(
        "getFile" in file ? await file.getFile() : file,
      );
      if (!active()) return;
      if ("getFile" in file && accepted.current === source) {
        setError("");
        return;
      }
      const next = await parsePreviewFile(source);
      if (!active()) return;
      accepted.current = source;
      if (next.pump) setInspecting(false);
      setSnapshot(next);
      setInstance((value) => value + 1);
      setError("");
    } catch (reason) {
      if (active())
        setError(reason instanceof Error ? reason.message : "Invalid preview");
    }
  }
  useEffect(() => {
    if (!handle || paused) return;
    let active = true;
    let busy = false;
    const check = () => {
      if (busy) return;
      busy = true;
      void open(handle, () => active).finally(() => {
        busy = false;
      });
    };
    refresh.current = check;
    check();
    window.addEventListener("focus", check);
    const timer = window.setInterval(check, 1500);
    return () => {
      active = false;
      window.clearInterval(timer);
      window.removeEventListener("focus", check);
    };
  }, [handle, paused]);
  async function follow() {
    setLoading(true);
    try {
      if (!browser.showOpenFilePicker) return;
      const [selected] = await browser.showOpenFilePicker();
      setHandle(selected);
    } catch (reason) {
      if (!(reason instanceof DOMException && reason.name === "AbortError"))
        setError("Could not select a local file");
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
        <strong>{workspace ? "Read-only workspace" : "Project preview"}</strong>
        {snapshot?.revision && (
          <code title={snapshot.revision}>
            Revision {snapshot.revision.slice(0, 12)}
          </code>
        )}
        {snapshot?.packageFiles && (
          <span>Offline package · {snapshot.packageFiles} files</span>
        )}
        {snapshot?.target && (
          <span>
            Target · {snapshot.target.name} · generation{" "}
            {snapshot.target.generation}
          </span>
        )}
        {workspace && !workspace.connect ? (
          <span role="alert">
            Open the original workspace link from the local helper.
          </span>
        ) : handle || workspace ? (
          <>
            <button onClick={() => setPaused(!paused)}>
              {paused ? "Resume updates" : "Pause updates"}
            </button>
            {!paused && (
              <button onClick={() => refresh.current()}>Check now</button>
            )}
            {!workspace && (
              <button
                onClick={() => {
                  setHandle(undefined);
                  setPaused(false);
                  setError("");
                }}
              >
                Stop following
              </button>
            )}
          </>
        ) : (
          <>
            {browser.showOpenFilePicker && (
              <button disabled={loading} onClick={follow}>
                Follow file
              </button>
            )}
            <label>
              Preview JSON{" "}
              <input
                disabled={loading}
                type="file"
                accept=".json,.owhmi,application/json"
                onChange={(event) => {
                  const file = event.currentTarget.files?.[0];
                  event.currentTarget.value = "";
                  if (file) {
                    setLoading(true);
                    void open(file).finally(() => setLoading(false));
                  }
                }}
              />
            </label>
          </>
        )}
        {snapshot && !snapshot.pump && !inspecting && (
          <button onClick={() => setInspecting(true)}>
            Inspect live bindings
          </button>
        )}
        {close && <button onClick={close}>Back to Designer</button>}
      </div>
      {error && <p role="alert">Could not open preview. {error}</p>}
      {snapshot?.review && (
        <details className="agent-review" key={"review-" + instance}>
          <summary>Review changes</summary>
          <div>
            <p>
              Base <code>{snapshot.review.base}</code>
            </p>
            <p>
              Candidate <code>{snapshot.revision}</code>
            </p>
            <p>
              Review ID <code>{snapshot.review.id}</code>
            </p>
            <p>
              Compare these IDs with the CLI diff before accepting any changes.
            </p>
            {snapshot.review.changes.map((group) => (
              <section key={group.label}>
                <strong>
                  {group.label} · {group.items.length}
                </strong>
                <ul>
                  {group.items.map((item, index) => (
                    <li key={index}>{item}</li>
                  ))}
                </ul>
              </section>
            ))}
            <strong>Changed files · {snapshot.review.files.length}</strong>
            <ul>
              {snapshot.review.files.map((file) => (
                <li key={file}>{file}</li>
              ))}
            </ul>
          </div>
        </details>
      )}
      {snapshot && !snapshot.pump && inspecting ? (
        <LiveInspection
          snapshot={snapshot}
          instance={instance}
          onExit={() => setInspecting(false)}
        />
      ) : snapshot ? (
        <Simulation key={instance} snapshot={snapshot} />
      ) : workspace ? (
        <section className="mw-shell">
          <h2>Local machine preview</h2>
          {workspace.connect && (
            <p>
              {paused
                ? "Updates paused."
                : "Waiting for a valid workspace snapshot."}
            </p>
          )}
          <p>
            Controls use synthetic feedback. This preview does not run project
            scripts or write to a controller.
          </p>
        </section>
      ) : (
        <section className="mw-shell">
          <h2>Review a generated HMI</h2>
          <p>
            Open a .owhmi package above or run this command from the parent of
            your project and choose the resulting file above.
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
