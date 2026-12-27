import { Reports } from "@openwebhmi/component-library";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { View } from "@openwebhmi/protocol";
import { AlarmConfig } from "./modules/AlarmConfig";
import { ConnectGateway } from "./modules/ConnectGateway";
import { RevisionPanel } from "./modules/RevisionPanel";
import { PreviewPane } from "./modules/PreviewPane";
import { ProjectExplorer } from "./modules/ProjectExplorer";
import { PropertyPanel } from "./modules/PropertyPanel";
import { ScriptEditor, scriptKey, type ScriptDrafts } from "./modules/ScriptEditor";
import { ScriptErrorPane } from "./modules/ScriptErrorPane";
import { ScriptList } from "./modules/ScriptList";
import { LegalSource } from "./modules/LegalSource";
import { TagBrowser } from "./modules/TagBrowser";
import { ThemeEditor } from "./modules/ThemeEditor";
import { UserAdmin } from "./modules/UserAdmin";
import { useViewDrafts } from "./modules/ViewDrafts";
import { ViewEditor } from "./modules/ViewEditor";
import {
  DesignerClient,
  type DesignerAlarm,
  type DesignerProject,
  type DesignerProjectChange,
} from "./lib/designerClient";
import { createComponent, findNode } from "./lib/viewMutations";

const DEFAULT_GATEWAY_URL = "ws://localhost:8080";
const DEFAULT_RUNTIME_URL = "http://localhost:5173/";

type SaveState = "saved" | "saving" | "unsaved" | "error";

/** Root module for the form-based OpenWebHMI designer. */
export function App() {
  const clientRef = useRef<DesignerClient | null>(null);
  const [connection, setConnection] = useState<"disconnected" | "connecting" | "connected">(
    "disconnected",
  );
  const [connectionError, setConnectionError] = useState<string | null>(null);
  const [gatewayUrl, setGatewayUrl] = useState(DEFAULT_GATEWAY_URL);
  const [project, setProject] = useState<DesignerProject | null>(null);
  const [selectedViewId, setSelectedViewId] = useState<string | null>(null);
  const [selectedScriptId, setSelectedScriptId] = useState<string | null>(null);
  const [scriptDrafts] = useState<ScriptDrafts>(() => new Map());
  const { stage, renderSaves, pending } = useViewDrafts();
  const [jsonDrafts] = useState(() => new Map<string, string>());
  const [jsonCount, setJsonCount] = useState(0);
  const [propertyReset, setPropertyReset] = useState(0);
  const [loadingRevisions, setLoadingRevisions] = useState(false);
  const [sourceVersions, setSourceVersions] = useState<Record<string, number>>({});
  useEffect(() => {
    const warn = (event: BeforeUnloadEvent) => {
      if (scriptDrafts.size || jsonDrafts.size || pending) {
        event.preventDefault();
        event.returnValue = true;
      }
    };
    window.addEventListener("beforeunload", warn);
    return () => window.removeEventListener("beforeunload", warn);
  }, [scriptDrafts, jsonDrafts, pending]);
  const [selectedModule, setSelectedModule] = useState<"views" | "alarms" | "scripts" | "theme">(
    "views",
  );
  const [scriptGoToLine, setScriptGoToLine] = useState<number | null>(null);
  const [selectedComponentId, setSelectedComponentId] = useState<string | null>(null);
  const [selectedTag, setSelectedTag] = useState<string | null>(null);
  const [saveState, setSaveState] = useState<SaveState>("saved");
  const [warning, setWarning] = useState<string | null>(null);
  const [reviewing, setReviewing] = useState(false);
  const [previewReload, setPreviewReload] = useState(0);
  const retryConnection = useRef<(password?: string, requireAuthor?: boolean) => void>(() => {});
  const [locked, setLocked] = useState(false);
  const [recovery, setRecovery] = useState(0);
  const projectId = project?.id;
  useEffect(() => {
    const client = clientRef.current;
    if (!client || !projectId) return;
    let active = true;
    let retrying = false;
    let automatic = true;
    async function recover(password?: string, requireAuthor = false) {
      if (!active || retrying || !client || !projectId) return;
      automatic = false;
      retrying = true;
      setConnection("connecting");
      setConnectionError(null);
      try {
        if (password !== undefined) {
          await client.reauthenticate(password, requireAuthor);
          // A previous attempt may have opened a socket but failed to load this project.
          client.disconnect();
        }
        await client.reconnect();
        const snapshot = await client.loadProject(projectId);
        if (!active) return;
        if (snapshot.id !== projectId) throw Error("Gateway returned a different project.");
        // A reconnect can miss broadcasts. Keep all form buffers and let
        // conditional saves check their original bases against the gateway.
        automatic = true;
        setLocked(false);
        setConnection("connected");
        setWarning(
          `Gateway reconnected at version ${snapshot.version}. Local forms are still open. Compare changes before saving.`,
        );
        setPreviewReload((value) => value + 1);
      } catch (reason) {
        if (!active) return;
        setConnection("disconnected");
        setConnectionError(String(reason));
      } finally {
        retrying = false;
      }
    }
    retryConnection.current = (password, requireAuthor) => void recover(password, requireAuthor);
    const unsubscribe = client.onConnectionChange((state) => {
      if (!active) return;
      if (state === "authentication-required") {
        automatic = false;
        setLocked(true);
        setRecovery((value) => value + 1);
        setConnection("disconnected");
        setConnectionError(null);
        return;
      }
      if (retrying) return;
      if (state === "disconnected") setRecovery((value) => value + 1);
      if (state === "disconnected" && automatic) void recover();
      else setConnection(state);
    });
    return () => {
      active = false;
      unsubscribe();
    };
  }, [projectId]);

  const selectedView = useMemo(
    () => project?.views.find((view) => view.id === selectedViewId) ?? null,
    [project, selectedViewId],
  );
  const tagPaths = useMemo(() => project?.tags.map((tag) => tag.path).sort() ?? [], [project]);
  const selectedScript = useMemo(
    () => project?.scripts.find((script) => script.id === selectedScriptId) ?? null,
    [project, selectedScriptId],
  );

  const connect = async (url: string, username: string, password: string, projectId: string) => {
    setConnection("connecting");
    setConnectionError(null);
    setGatewayUrl(url);
    const client = new DesignerClient(url);
    try {
      await client.login(username, password);
      await client.connect();
      client.subscribeProject(projectId, (change) => handleProjectChange(change, projectId));
      const loaded = await client.loadProject(projectId);
      clientRef.current = client;
      setProject(loaded);
      setSelectedViewId(loaded.views[0]?.id ?? null);
      setSelectedScriptId(loaded.scripts[0]?.id ?? null);
      setSelectedComponentId(loaded.views[0]?.root.id ?? null);
      setConnection("connected");
      setSaveState("saved");
    } catch (error) {
      client.disconnect();
      setConnection("disconnected");
      setConnectionError(error instanceof Error ? error.message : String(error));
    }
  };

  const handleProjectChange = useCallback((change: DesignerProjectChange, projectId: string) => {
    if (change.project_id === projectId && change.artifact.kind === "script_source") {
      const key = scriptKey(projectId, change.artifact.id);
      setSourceVersions((current) => ({ ...current, [key]: change.version }));
    }
    if (
      change.project_id === projectId &&
      (change.artifact.kind === "view" ||
        change.artifact.kind === "alarms" ||
        change.artifact.kind === "theme")
    ) {
      setPreviewReload((current) => current + 1);
      setWarning(
        `Project changed at version ${change.version}. Reload before editing or reviewing revisions.`,
      );
    }
  }, []);

  const saveView = useCallback(
    (nextView: View) => {
      for (const key of jsonDrafts.keys()) {
        const [screenId, componentId, field] = JSON.parse(key) as string[];
        if (screenId === nextView.id && !findNode(nextView, componentId)) {
          setWarning(`Finish or discard ${field} on ${componentId} before deleting it.`);
          return;
        }
      }
      const base = project?.views.find((item) => item.id === nextView.id) ?? null;
      stage(base, nextView);
      setProject((current) =>
        current ? { ...current, views: upsertView(current.views, nextView) } : current,
      );
    },
    [project?.views, stage, jsonDrafts],
  );

  const changeProperty = useCallback(
    (view: View) => {
      setSelectedComponentId((current) =>
        current && findNode(view, current) ? current : view.root.id,
      );
      saveView(view);
    },
    [saveView],
  );

  const onViewSaved = useCallback((version: number) => {
    // A receipt acknowledges the submitted version. The editor may already be newer.
    setProject((current) =>
      current ? { ...current, version: Math.max(version, current.version) } : current,
    );
    setPreviewReload((value) => value + 1);
  }, []);

  const discardView = (id: string, incoming: View | null) => {
    setProject((current) =>
      current
        ? {
            ...current,
            views: incoming
              ? upsertView(current.views, incoming)
              : current.views.filter((view) => view.id !== id),
          }
        : current,
    );
    for (const key of jsonDrafts.keys()) {
      if (JSON.parse(key)[0] === id) jsonDrafts.delete(key);
    }
    setJsonCount(jsonDrafts.size);
    if (selectedViewId === id) {
      setPropertyReset((value) => value + 1);
      setSelectedComponentId(incoming?.root.id ?? null);
    }
  };

  const saveAlarms = useCallback(
    async (nextAlarms: DesignerAlarm[]) => {
      const client = clientRef.current;
      if (!client || !project) {
        return;
      }
      setSaveState("saving");
      setProject({
        ...project,
        alarms: nextAlarms,
      });
      try {
        const version = await client.saveAlarms(project.id, nextAlarms);
        setProject((current) =>
          current
            ? {
                ...current,
                version,
                alarms: nextAlarms,
              }
            : current,
        );
        setSaveState("saved");
        setPreviewReload((current) => current + 1);
      } catch (error) {
        setSaveState("error");
        setWarning(error instanceof Error ? error.message : String(error));
      }
    },
    [project],
  );

  const saveTheme = useCallback(
    async (theme: NonNullable<DesignerProject["theme"]>) => {
      const client = clientRef.current;
      if (!client || !project) {
        return;
      }
      setSaveState("saving");
      setProject({ ...project, theme });
      try {
        const version = await client.saveTheme(project.id, theme);
        setProject((current) => (current ? { ...current, version, theme } : current));
        setSaveState("saved");
        setPreviewReload((current) => current + 1);
      } catch (error) {
        setSaveState("error");
        setWarning(error instanceof Error ? error.message : String(error));
      }
    },
    [project],
  );

  const addView = () => {
    if (!project) {
      return;
    }
    const id = window.prompt("New view id", `view-${project.views.length + 1}`);
    if (!id) {
      return;
    }
    const view: View = {
      id,
      title: id,
      schema_version: 1,
      root: createComponent("Container", "root"),
    };
    if (project.views.some((item) => item.id.toLowerCase() === id.toLowerCase())) {
      setWarning("This screen ID is already in use.");
      return;
    }
    setSelectedModule("views");
    setSelectedViewId(id);
    setSelectedComponentId(view.root.id);
    saveView(view);
  };

  const renameView = (viewId: string) => {
    const view = project?.views.find((item) => item.id === viewId);
    if (!view) {
      return;
    }
    const title = window.prompt("View title", view.title);
    if (!title) {
      return;
    }
    saveView({ ...view, title });
  };

  if (!project) {
    return (
      <ConnectGateway
        defaultUrl={gatewayUrl}
        connecting={connection === "connecting"}
        error={connectionError}
        onConnect={connect}
      />
    );
  }

  const connectionNotice = locked ? (
    <form
      style={styles.warning}
      onSubmit={(event) => {
        event.preventDefault();
        const form = event.currentTarget;
        const password = new FormData(form).get("password");
        form.reset();
        if (typeof password === "string" && password) retryConnection.current(password, reviewing);
      }}
    >
      <span>Session expired or access changed. Sign in with the original account to resume.</span>
      <label>
        Password{" "}
        <input
          type="password"
          name="password"
          autoComplete="current-password"
          required
          disabled={connection === "connecting"}
        />
      </label>
      <button type="submit" disabled={connection === "connecting"}>
        Sign in again
      </button>
      {connectionError && <span role="alert">{connectionError}</span>}
    </form>
  ) : connection === "connected" ? null : (
    <div role="alert" style={styles.warning}>
      {connection === "connecting" ? (
        "Reconnecting to gateway…"
      ) : (
        <>
          <span>Gateway unavailable. Keep this tab open to retain drafts. {connectionError}</span>
          <button onClick={() => retryConnection.current()}>Reconnect</button>
        </>
      )}
    </div>
  );
  if (reviewing && clientRef.current) {
    const client = clientRef.current;
    return (
      <>
        {connectionNotice}
        <RevisionPanel
          connected={connection === "connected"}
          recovery={recovery}
          locked={locked}
          project={project}
          revise={(action, state, views) => client.revise(project.id, action, state, views)}
          close={() => setReviewing(false)}
          activated={(views, version) => {
            setProject({ ...project, views, version });
            setPreviewReload((value) => value + 1);
            setWarning(null);
          }}
        />
      </>
    );
  }

  if (locked) return connectionNotice;

  return (
    <main style={styles.shell} inert={loadingRevisions}>
      <ProjectExplorer
        project={project}
        selectedViewId={selectedViewId}
        selectedModule={selectedModule}
        onOpenView={(viewId) => {
          const view = project.views.find((item) => item.id === viewId);
          setSelectedModule("views");
          setSelectedViewId(viewId);
          setSelectedComponentId(view?.root.id ?? null);
        }}
        onOpenAlarms={() => setSelectedModule("alarms")}
        onOpenScripts={() => {
          setSelectedModule("scripts");
          setSelectedScriptId((current) => current ?? project.scripts[0]?.id ?? null);
        }}
        onOpenTheme={() => setSelectedModule("theme")}
        onAddView={addView}
        onRenameView={renameView}
      />
      <section style={styles.workbench}>
        <header style={styles.topBar}>
          {clientRef.current && <Reports client={clientRef.current.reports} project={project.id} />}
          <div>
            <h1 style={styles.title}>Designer</h1>
            <div style={styles.meta}>
              {gatewayUrl} - {project.id} v{project.version}
            </div>
          </div>
          <button
            disabled={
              connection !== "connected" ||
              saveState !== "saved" ||
              pending ||
              jsonCount > 0 ||
              loadingRevisions
            }
            onClick={async () => {
              try {
                setLoadingRevisions(true);
                const loaded = await clientRef.current?.loadProject(project.id);
                if (loaded) {
                  setProject(loaded);
                  setSaveState("saved");
                  setWarning(null);
                  setReviewing(true);
                }
              } catch (error) {
                setWarning(String(error));
              } finally {
                setLoadingRevisions(false);
              }
            }}
          >
            Screen revisions
          </button>
          <div
            role="status"
            style={{
              ...styles.savePill,
              ...(saveState === "error" ? styles.saveError : null),
            }}
          >
            {jsonCount ? "Unfinished JSON" : pending ? "Unsaved screen" : saveState}
          </div>
        </header>
        <div>
          {connectionNotice}
          {jsonCount > 0 &&
            [...jsonDrafts.keys()].map((key) => {
              const [screenId, componentId, field] = JSON.parse(key) as string[];
              return (
                <button
                  key={key}
                  onClick={() => {
                    if (!jsonDrafts.has(key)) return;
                    setSelectedModule("views");
                    setSelectedViewId(screenId);
                    setSelectedComponentId(componentId);
                  }}
                >
                  Resume {screenId} / {componentId} / {field}
                </button>
              );
            })}
          {clientRef.current &&
            renderSaves({
              client: clientRef.current,
              projectId: project.id,
              onSaved: onViewSaved,
              onDiscard: discardView,
              hasUnfinishedJson: (id) =>
                [...jsonDrafts.keys()].some((key) => JSON.parse(key)[0] === id),
            })}
          {warning ? (
            <div role="alert" style={styles.warning}>
              <span>{warning}</span>
              <button type="button" onClick={() => setWarning(null)} style={styles.dismiss}>
                Dismiss
              </button>
            </div>
          ) : null}
        </div>
        <div
          style={
            selectedModule === "alarms" || selectedModule === "theme"
              ? styles.moduleGrid
              : styles.editorGrid
          }
        >
          {selectedModule === "alarms" ? (
            <AlarmConfig
              alarms={project.alarms}
              tags={project.tags}
              saving={saveState === "saving"}
              onSave={saveAlarms}
            />
          ) : selectedModule === "theme" ? (
            <ThemeEditor
              theme={project.theme}
              saving={saveState === "saving"}
              onSave={saveTheme}
              onCancel={() => setPreviewReload((current) => current + 1)}
            />
          ) : selectedModule === "scripts" ? (
            <>
              <ScriptList
                hasDraft={(id) => scriptDrafts.has(scriptKey(project.id, id))}
                client={clientRef.current!}
                projectId={project.id}
                scripts={project.scripts}
                selectedScriptId={selectedScriptId}
                onSelect={(scriptId) => {
                  setSelectedScriptId(scriptId);
                  setScriptGoToLine(null);
                }}
                onScriptsChanged={(scripts) =>
                  setProject((current) => (current ? { ...current, scripts } : current))
                }
              />
              <ScriptEditor
                sourceVersion={
                  selectedScript
                    ? sourceVersions[scriptKey(project.id, selectedScript.id)]
                    : undefined
                }
                drafts={scriptDrafts}
                client={clientRef.current!}
                projectId={project.id}
                script={selectedScript}
                goToLine={scriptGoToLine}
              />
            </>
          ) : selectedView ? (
            <>
              <ViewEditor
                view={selectedView}
                selectedComponentId={selectedComponentId}
                tagPaths={tagPaths}
                onSelectComponent={setSelectedComponentId}
                onWarning={setWarning}
                onChange={saveView}
              />
              <PropertyPanel
                view={selectedView}
                selectedComponentId={selectedComponentId}
                selectedTag={selectedTag}
                tagPaths={tagPaths}
                key={propertyReset}
                debounceMs={0}
                jsonDrafts={jsonDrafts}
                onDraftChange={() => setJsonCount(jsonDrafts.size)}
                onChange={changeProperty}
              />
            </>
          ) : (
            <div style={styles.empty}>Open or add a view.</div>
          )}
        </div>
        <PreviewPane
          runtimeUrl={DEFAULT_RUNTIME_URL}
          projectId={project.id}
          viewId={selectedViewId}
          reloadKey={previewReload}
        />
        {selectedModule === "scripts" ? (
          <ScriptErrorPane
            client={clientRef.current!}
            projectId={project.id}
            selectedScriptId={selectedScriptId}
            onOpenScript={(scriptId, line) => {
              setSelectedModule("scripts");
              setSelectedScriptId(scriptId);
              setScriptGoToLine(line ?? null);
            }}
          />
        ) : null}
        <LegalSource />
      </section>
      <TagBrowser tags={project.tags} selectedTag={selectedTag} onSelectTag={setSelectedTag} />
      <UserAdmin client={clientRef.current!} />
    </main>
  );
}

const styles = {
  shell: {
    minHeight: "100vh",
    display: "grid",
    gridTemplateColumns: "280px minmax(0, 1fr) 280px 320px",
    background: "#f4f6f8",
    color: "#1f2933",
    fontFamily:
      'Inter, ui-sans-serif, system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif',
  },
  workbench: {
    minWidth: 0,
    display: "grid",
    gridTemplateRows: "auto auto minmax(0, 1fr) auto auto auto",
  },
  topBar: {
    display: "flex",
    justifyContent: "space-between",
    gap: 16,
    alignItems: "center",
    padding: "14px 16px",
    borderBottom: "1px solid #d9e2ec",
    background: "#ffffff",
  },
  title: {
    margin: 0,
    fontSize: 20,
  },
  meta: {
    marginTop: 3,
    color: "#697586",
    fontSize: 12,
  },
  savePill: {
    minWidth: 82,
    padding: "5px 8px",
    border: "1px solid #86efac",
    borderRadius: 6,
    background: "#ecfdf3",
    color: "#166534",
    textAlign: "center" as const,
    fontSize: 12,
    fontWeight: 700,
  },
  saveError: {
    borderColor: "#fca5a5",
    background: "#fef2f2",
    color: "#991b1b",
  },
  warning: {
    display: "flex",
    justifyContent: "space-between",
    gap: 12,
    padding: "8px 16px",
    borderBottom: "1px solid #fdba74",
    background: "#fff7ed",
    color: "#9a3412",
    fontSize: 13,
  },
  dismiss: {
    border: "1px solid #fdba74",
    borderRadius: 6,
    background: "#ffffff",
  },
  editorGrid: {
    minHeight: 0,
    display: "grid",
    gridTemplateColumns: "minmax(0, 1fr) 320px",
  },
  moduleGrid: {
    minHeight: 0,
    display: "grid",
  },
  empty: {
    padding: 24,
    color: "#697586",
  },
};

function upsertView(views: View[], nextView: View): View[] {
  return views.some((view) => view.id === nextView.id)
    ? views.map((view) => (view.id === nextView.id ? nextView : view))
    : [...views, nextView];
}
