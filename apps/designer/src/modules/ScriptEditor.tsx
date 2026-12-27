import Editor from "@monaco-editor/react";
import type { ElementType } from "react";
import { useEffect, useRef, useState } from "react";
import type { DesignerClient, DesignerScript } from "../lib/designerClient";
import { systemStubs } from "../lib/systemStubs";

export type ScriptEditorProps = {
  client: DesignerClient;
  projectId: string;
  script: DesignerScript | null;
  goToLine?: number | null;
  drafts?: ScriptDrafts;
  sourceVersion?: number;
  editorComponent?: ElementType<EditorLikeProps>;
};

interface Draft {
  base: string;
  source: string;
  pending?: Promise<void>;
  error?: string;
}

export type ScriptDrafts = Map<string, Draft>;

export function scriptKey(projectId: string, scriptId: string) {
  return JSON.stringify([projectId, scriptId]);
}

/** Keep dirty text across selection changes, but give every selection a fresh Monaco model. */
export function ScriptEditor(props: ScriptEditorProps) {
  const [local] = useState<ScriptDrafts>(() => new Map());
  if (!props.script) return <section style={styles.panel}>Select a script.</section>;
  const id = scriptKey(props.projectId, props.script.id);
  return <SourceEditor key={id} {...props} script={props.script} drafts={props.drafts ?? local} />;
}

function SourceEditor({
  client,
  projectId,
  script,
  goToLine,
  editorComponent,
  drafts,
  sourceVersion,
}: ScriptEditorProps & { script: DesignerScript; drafts: ScriptDrafts }) {
  const EditorComponent = (editorComponent ?? Editor) as ElementType<EditorLikeProps>;
  const [grants, setGrants] = useState<string[]>([]);
  const [draft, setDraft] = useState<Draft>();
  const [incoming, setIncoming] = useState<string>();
  const [error, setError] = useState("");
  const [reload, setReload] = useState(0);
  const [checking, setChecking] = useState(true);
  const [model, setModel] = useState(0);
  const accepted = useRef<string | undefined>(undefined);
  const editorRef = useRef<MinimalEditor | null>(null);
  const id = scriptKey(projectId, script.id);

  useEffect(() => {
    let active = true;
    client
      .loadDatabaseGrants(projectId, script.id)
      .then((result) => {
        if (active) setGrants(result);
      })
      .catch(() => {
        if (active) setGrants(["Cannot read database grants from project.toml"]);
      });
    return () => {
      active = false;
    };
  }, [client, projectId, script.id]);

  useEffect(() => {
    let active = true;
    async function load() {
      setChecking(true);
      const pending = drafts.get(id)?.pending;
      if (pending) await pending;
      if (!active) return;
      try {
        const source = await client.loadScriptSource(projectId, script.id);
        if (!active) return;
        const local = drafts.get(id);
        if (!local && accepted.current !== source) {
          accepted.current = source;
          setModel((value) => value + 1);
        }
        setDraft(local ?? { base: source, source });
        setIncoming(local && local.base !== source ? source : undefined);
        setError(local?.error ?? "");
      } catch (reason) {
        if (!active) return;
        setIncoming(undefined);
        setDraft(drafts.get(id));
        setError(String(reason));
      } finally {
        if (active) setChecking(false);
      }
    }
    void load();
    return () => {
      active = false;
    };
  }, [client, projectId, script.id, drafts, id, reload, sourceVersion]);

  const saveState =
    error || incoming !== undefined
      ? "error"
      : !draft || checking
        ? "loading"
        : draft.pending
          ? "saving"
          : draft.source !== draft.base
            ? "unsaved"
            : "saved";

  useEffect(() => {
    if (!draft || saveState !== "unsaved") return;
    const timer = window.setTimeout(() => {
      const { base, source } = draft;
      const pending = client
        .saveScriptSource(projectId, script.id, source, base)
        .then(() => {
          accepted.current = source;
          const latest = drafts.get(id)?.source ?? source;
          const next = { base: source, source: latest };
          if (latest === source) drafts.delete(id);
          else drafts.set(id, next);
          setDraft(next);
        })
        .catch((reason: unknown) => {
          const next = { base, source: drafts.get(id)?.source ?? source, error: String(reason) };
          drafts.set(id, next);
          setError(next.error);
          setDraft(next);
          setReload((value) => value + 1);
        });
      const saving = { ...draft, pending };
      drafts.set(id, saving);
      setDraft(saving);
    }, 300);
    return () => window.clearTimeout(timer);
  }, [client, projectId, script.id, drafts, id, draft, saveState]);

  function resolve(base: string, source: string) {
    accepted.current = base;
    setModel((value) => value + 1);
    const next = { base, source };
    if (source === base) drafts.delete(id);
    else drafts.set(id, next);
    setDraft(next);
    setIncoming(undefined);
    setError("");
  }

  useEffect(() => {
    if (goToLine && editorRef.current) {
      editorRef.current.revealLineInCenter(goToLine);
      editorRef.current.setPosition({ lineNumber: goToLine, column: 1 });
      editorRef.current.focus();
    }
  }, [goToLine, script.id, Boolean(draft)]);

  const job = script.triggers.find((trigger) => trigger.kind === "scheduled_job");
  return (
    <section style={styles.panel} aria-label="Script editor">
      <header style={styles.header}>
        <div>
          <h2 style={styles.heading}>{script.id}</h2>
          <div style={styles.meta}>{script.path}</div>
          {job && (
            <div style={styles.meta}>
              <div>
                {job.identity} · {job.every_seconds} s delay · {script.handler_timeout_ms} ms
                timeout
              </div>
              <div>
                Missed periods: {job.missed === "run_once" ? "run once" : "skip"} ·{" "}
                {job.retry
                  ? `${job.retry.max_retries} retries at ${job.retry.delay_seconds} s`
                  : "No retries"}
              </div>
              <div>Reads {job.reads.join(", ") || "no tags"} · Tag writes disabled</div>
            </div>
          )}
          {grants.length > 0 && (
            <details aria-label="Database grants" style={styles.meta}>
              <summary>Database grants in project.toml</summary>
              {grants.map((grant) => (
                <div key={grant}>{grant}</div>
              ))}
            </details>
          )}
        </div>
        <div role="status" style={saveState === "error" ? styles.errorState : styles.state}>
          {saveState}
        </div>
      </header>
      <div>
        {incoming !== undefined && draft ? (
          <div role="alert" style={{ ...styles.error, maxHeight: 230, overflow: "auto" }}>
            Script source changed. Review both copies and edit your draft below.
            <details open>
              <summary>Original source</summary>
              <pre>{draft.base}</pre>
            </details>
            <details open>
              <summary>Gateway source</summary>
              <pre>{incoming}</pre>
            </details>
            <button disabled={checking} onClick={() => resolve(incoming, draft.source)}>
              Save reviewed draft
            </button>
            <button disabled={checking} onClick={() => resolve(incoming, incoming)}>
              Discard draft and use gateway source
            </button>
          </div>
        ) : error ? (
          <div role="alert" style={styles.error}>
            {error}
            <button
              onClick={() => {
                const local = drafts.get(id);
                if (local) drafts.set(id, { base: local.base, source: local.source });
                setDraft(undefined);
                setReload((value) => value + 1);
              }}
            >
              Reload and compare
            </button>
          </div>
        ) : null}
      </div>
      {draft && (
        <EditorComponent
          key={model}
          height="520px"
          language="python"
          theme="vs-dark"
          value={draft.source}
          options={{ minimap: { enabled: false }, tabSize: 4, fontSize: 13 }}
          beforeMount={registerCompletions}
          onMount={(editor: MinimalEditor) => {
            editorRef.current = editor;
          }}
          onChange={(value?: string) => {
            const next = { ...draft, source: value ?? "" };
            if (!next.pending && incoming === undefined && !error && next.source === next.base)
              drafts.delete(id);
            else drafts.set(id, next);
            setDraft(next);
          }}
        />
      )}
    </section>
  );
}

type MinimalEditor = {
  revealLineInCenter: (line: number) => void;
  setPosition: (position: { lineNumber: number; column: number }) => void;
  focus: () => void;
};

type EditorLikeProps = {
  height?: string;
  language?: string;
  theme?: string;
  value?: string;
  options?: unknown;
  beforeMount?: (monaco: MonacoLike) => void;
  onMount?: (editor: MinimalEditor) => void;
  onChange?: (value?: string) => void;
};

const registeredEditors = new WeakSet<MonacoLike>();
function registerCompletions(monaco: MonacoLike) {
  if (registeredEditors.has(monaco)) return;
  registeredEditors.add(monaco);
  monaco.languages.registerCompletionItemProvider("python", {
    provideCompletionItems: () => ({
      suggestions: systemStubs.map((stub) => ({
        label: stub.label,
        kind: monaco.languages.CompletionItemKind.Function,
        insertText: stub.insertText,
        insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
        documentation: stub.documentation,
      })),
    }),
  });
}

type MonacoLike = {
  languages: {
    CompletionItemKind: { Function: number };
    CompletionItemInsertTextRule: { InsertAsSnippet: number };
    registerCompletionItemProvider: (
      language: string,
      provider: {
        provideCompletionItems: () => {
          suggestions: Array<{
            label: string;
            kind: number;
            insertText: string;
            insertTextRules: number;
            documentation: string;
          }>;
        };
      },
    ) => void;
  };
};

const styles = {
  panel: {
    minWidth: 0,
    display: "grid",
    gridTemplateRows: "auto auto minmax(0, 1fr)",
    background: "#ffffff",
  },
  header: {
    display: "flex",
    justifyContent: "space-between",
    alignItems: "center",
    gap: 12,
    padding: 12,
    borderBottom: "1px solid #d9e2ec",
  },
  heading: {
    margin: 0,
    fontSize: 18,
  },
  meta: {
    marginTop: 4,
    color: "#697586",
    fontSize: 12,
  },
  state: {
    color: "#00658e",
    fontSize: 12,
    fontWeight: 700,
  },
  errorState: {
    color: "#b42318",
    fontSize: 12,
    fontWeight: 700,
  },
  error: {
    padding: "8px 12px",
    background: "#fff1f0",
    color: "#b42318",
    fontSize: 13,
  },
};
