import { useState } from "react";
import type {
  ComponentNode,
  RevisionAction,
  RevisionState,
  View,
} from "@openwebhmi/protocol";
import type { DesignerProject } from "../lib/designerClient";

interface Props {
  project: DesignerProject;
  revise: (
    action: RevisionAction,
    state: RevisionState,
    views: View[] | null,
  ) => Promise<RevisionState>;
  close: () => void;
  activated: (views: View[], version: number) => void;
}

function labels(root: ComponentNode): ComponentNode[] {
  const props = root.props;
  const editable =
    root.kind === "Label" &&
    props &&
    typeof props === "object" &&
    "text" in props &&
    typeof props.text === "string" &&
    !root.bindings.some((binding) => binding.prop === "text");
  return [...(editable ? [root] : []), ...root.children.flatMap(labels)];
}
function textOf(node: ComponentNode) {
  return (node.props as { text: string }).text;
}

export function RevisionPanel({ project, revise, close, activated }: Props) {
  const [state, setState] = useState<RevisionState>({
    version: project.version,
    generation: 0,
    draft: null,
    previous: null,
    managed: false,
  });
  const [views, setViews] = useState<View[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [message, setMessage] = useState("");
  const dirty =
    JSON.stringify(views) !== JSON.stringify(state.draft ?? project.views);
  async function run(action: RevisionAction) {
    setBusy(true);
    setError("");
    setMessage("");
    try {
      const result = await revise(
        action,
        state,
        action === "stage" ? views : null,
      );
      const active =
        action === "publish"
          ? state.draft
          : action === "rollback"
            ? state.previous
            : null;
      if (active) activated(active, result.version);
      else if (result.version !== project.version)
        throw Error(
          "The published version changed. Close and reopen Screen revisions to reload.",
        );
      setState(result);
      setViews(result.draft ?? active ?? project.views);
      setMessage(
        {
          review: "Latest revision loaded",
          stage: "Draft staged. Runtime unchanged.",
          discard: "Draft discarded",
          publish: "Draft published",
          rollback: "Previous screens restored",
        }[action],
      );
    } catch (reason) {
      setError(
        reason instanceof Error ? reason.message : "Revision request failed",
      );
    } finally {
      setBusy(false);
    }
  }
  return (
    <main
      style={{
        maxWidth: 900,
        margin: "3rem auto",
        padding: "0 24px",
        fontFamily: "system-ui",
        color: "#17324d",
      }}
    >
      <button disabled={busy} onClick={close}>
        Back to Designer
      </button>
      <h1>Screen revisions</h1>
      <p>
        {project.name} · Published v{project.version} · Read-only comparison
        with local text editing
      </p>
      <p>
        Staging pauses ordinary saves for this project. The first publication
        puts the project under revision control permanently in this store.
        Export a backup first. Only view titles and static label text are
        supported.
      </p>
      <fieldset disabled={busy} style={{ border: 0, padding: 0 }}>
        <button onClick={() => void run("review")}>Review latest</button>
        {views.length > 0 && (
          <>
            <span>
              {" "}
              · Generation {state.generation} ·{" "}
              {state.draft
                ? "Draft pending"
                : state.managed
                  ? "Published"
                  : "Legacy project"}
            </span>
            <p>
              Review latest replaces local edits. Each field shows the published
              value and the proposed value. This page has no live controls.
            </p>
            {views.map((view, index) => {
              const current = project.views[index];
              const previous = state.previous?.[index];
              const oldLabels = labels(current.root);
              const previousLabels = previous ? labels(previous.root) : [];
              function field(
                name: string,
                value: string,
                before: string,
                prior: string | undefined,
                edit: (target: View, text: string) => void,
              ) {
                return (
                  <label
                    key={name}
                    style={{
                      display: "grid",
                      gridTemplateColumns: "1fr 2fr",
                      gap: 12,
                      margin: "12px 0",
                    }}
                  >
                    <strong>{name}</strong>
                    <span>
                      Published · {before}
                      {prior !== undefined && (
                        <>
                          <br />
                          Rollback · {prior}
                        </>
                      )}
                    </span>
                    <input
                      aria-label={name}
                      style={{ gridColumn: 2, padding: 8 }}
                      value={value}
                      onChange={(event) => {
                        const next = structuredClone(views);
                        edit(next[index], event.target.value);
                        setViews(next);
                      }}
                    />
                  </label>
                );
              }
              return (
                <section
                  key={view.id}
                  style={{ borderTop: "1px solid #cad8e4", marginTop: 14 }}
                >
                  {field(
                    "Title · " + view.id,
                    view.title,
                    current.title,
                    previous?.title,
                    (target, text) => {
                      target.title = text;
                    },
                  )}
                  {labels(view.root).map((node, i) =>
                    field(
                      "Label · " + node.id,
                      textOf(node),
                      textOf(oldLabels[i]),
                      previousLabels[i] ? textOf(previousLabels[i]) : undefined,
                      (target, text) => {
                        const label = labels(target.root)[i];
                        label.props = { ...(label.props as object), text };
                      },
                    ),
                  )}
                </section>
              );
            })}
            <div style={{ display: "flex", gap: 12, marginTop: 20 }}>
              <button disabled={!dirty} onClick={() => void run("stage")}>
                Stage draft
              </button>
              {state.draft ? (
                <>
                  <button disabled={dirty} onClick={() => void run("publish")}>
                    Publish draft
                  </button>
                  <button disabled={dirty} onClick={() => void run("discard")}>
                    Discard draft
                  </button>
                </>
              ) : (
                state.previous && (
                  <button disabled={dirty} onClick={() => void run("rollback")}>
                    Restore previous screens
                  </button>
                )
              )}
            </div>
          </>
        )}
      </fieldset>
      {message && (
        <p role="status">
          {message} · v{state.version}
        </p>
      )}
      {error && <p role="alert">{error}</p>}
    </main>
  );
}
