import { useState, useEffect } from "react";
import type {
  ComponentNode,
  RevisionAction,
  RevisionState,
  View,
} from "@openwebhmi/protocol";
import type { DesignerProject } from "../lib/designerClient";

interface Props {
  connected?: boolean;
  recovery?: number;
  locked?: boolean;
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

interface Field {
  name: string;
  value: string;
  write: (value: string) => void;
}

function fields(views: View[]) {
  const result = new Map<string, Field>();
  for (const view of views) {
    result.set(JSON.stringify([view.id]), {
      name: "Title · " + view.id,
      value: view.title,
      write: (text) => {
        view.title = text;
      },
    });
    for (const node of labels(view.root)) {
      result.set(JSON.stringify([view.id, node.id]), {
        name: "Label · " + view.id + " / " + node.id,
        value: (node.props as { text: string }).text,
        write: (text) => {
          node.props = { ...(node.props as object), text };
        },
      });
    }
  }
  return result;
}

type Choice = "local" | "incoming";
interface Difference {
  key: string;
  name: string;
  original: string;
  local: string;
  incoming: string;
  overlap: boolean;
}
interface Comparison {
  next: RevisionState;
  differences: Difference[];
  choices: Record<string, Choice>;
}

function compare(
  original: View[],
  local: View[],
  incoming: View[],
): Difference[] {
  const base = fields(original);
  const edits = fields(local);
  const proposed = fields(incoming);
  if (base.size !== edits.size || base.size !== proposed.size)
    throw Error("Screen fields changed. Reload the project before editing.");
  const differences: Difference[] = [];
  for (const [key, field] of base) {
    const own = edits.get(key);
    const other = proposed.get(key);
    if (!own || !other)
      throw Error("Screen fields changed. Reload the project before editing.");
    if (field.value === own.value && field.value === other.value) continue;
    differences.push({
      key,
      name: field.name,
      original: field.value,
      local: own.value,
      incoming: other.value,
      overlap:
        own.value !== field.value &&
        other.value !== field.value &&
        own.value !== other.value,
    });
  }
  return differences;
}

interface ReviewProps {
  comparison: Comparison;
  generation: number;
  choose: (comparison: Comparison) => void;
  resolve: (keepEdits: boolean) => void;
}

function Review({ comparison, generation, choose, resolve }: ReviewProps) {
  return (
    <section aria-label="Draft comparison">
      <h2>Incoming generation {comparison.next.generation}</h2>
      {!comparison.next.draft && (
        <p>
          The gateway draft was discarded. Incoming values are the published
          text.
        </p>
      )}
      <p>
        Compare your edits against generation {generation}. Separate changes are
        kept together. Choose which text to keep when both copies changed.
      </p>
      <table
        style={{
          width: "100%",
          tableLayout: "fixed",
          overflowWrap: "anywhere",
          textAlign: "left",
        }}
      >
        <thead>
          <tr>
            <th>Field</th>
            <th>Original</th>
            <th>Local</th>
            <th>Incoming</th>
          </tr>
        </thead>
        <tbody>
          {comparison.differences.map((row) => {
            const selected = comparison.choices[row.key];
            const retained = row.overlap
              ? selected
              : row.local !== row.original
                ? "local"
                : "incoming";
            return (
              <tr key={row.key}>
                <th scope="row">{row.name}</th>
                <td style={{ whiteSpace: "pre-wrap" }}>{row.original}</td>
                {(["local", "incoming"] as const).map((choice) => (
                  <td key={choice}>
                    <div style={{ whiteSpace: "pre-wrap" }}>{row[choice]}</div>
                    {retained === choice && (
                      <strong style={{ color: "#176642" }}>Keep</strong>
                    )}
                    {row.overlap && (
                      <button
                        style={{ display: "block" }}
                        aria-pressed={selected === choice}
                        onClick={() =>
                          choose({
                            ...comparison,
                            choices: {
                              ...comparison.choices,
                              [row.key]: choice,
                            },
                          })
                        }
                      >
                        {choice === "local" ? "Use local" : "Use incoming"}
                      </button>
                    )}
                  </td>
                ))}
              </tr>
            );
          })}
        </tbody>
      </table>
      <p>
        Apply the reviewed edits locally before staging, or use the latest draft
        to drop all local edits.
      </p>
      <button
        disabled={comparison.differences.some(
          (row) => row.overlap && !comparison.choices[row.key],
        )}
        onClick={() => resolve(true)}
      >
        Apply reviewed edits
      </button>{" "}
      <button onClick={() => resolve(false)}>Use latest draft</button>
    </section>
  );
}
export function RevisionPanel({
  project,
  revise,
  close,
  activated,
  connected = true,
  recovery = 0,
  locked = false,
}: Props) {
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

  const [comparison, setComparison] = useState<Comparison>();
  const [leaving, setLeaving] = useState(false);
  const base = state.draft ?? project.views;
  const dirty =
    views.length > 0 && JSON.stringify(views) !== JSON.stringify(base);
  const [reviewedConnection, setReviewedConnection] = useState(recovery);
  const needsReview = reviewedConnection !== recovery;
  const blocked = !connected || needsReview || !!error || !!comparison;
  const published = fields(project.views);
  const previous = fields(state.previous ?? []);
  useEffect(() => {
    if (!dirty) return;
    function warn(event: BeforeUnloadEvent) {
      event.preventDefault();
      event.returnValue = true;
    }
    window.addEventListener("beforeunload", warn);
    return () => window.removeEventListener("beforeunload", warn);
  }, [dirty]);

  function resolve(keepEdits: boolean) {
    if (!comparison || error || needsReview || !connected) return;
    const merged = structuredClone(comparison.next.draft ?? project.views);
    if (keepEdits) {
      const targets = fields(merged);
      for (const row of comparison.differences) {
        if (row.overlap && !comparison.choices[row.key]) return;
        if (
          row.local !== row.original &&
          comparison.choices[row.key] !== "incoming"
        )
          targets.get(row.key)?.write(row.local);
      }
    }
    setViews(merged);
    setState(comparison.next);
    setComparison(undefined);
    setMessage(
      keepEdits
        ? "Comparison applied locally. Gateway unchanged."
        : "Latest revision loaded",
    );
  }
  async function run(action: RevisionAction) {
    if (busy || !connected || (blocked && action !== "review")) return;
    setLeaving(false);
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
          "The published version changed. Copy your local edits before closing and reopening Screen revisions.",
        );
      if (action === "review") {
        if (
          result.generation < (comparison?.next.generation ?? state.generation)
        )
          throw Error(
            "Received an older generation. Review again before saving.",
          );
        const differences = compare(
          base,
          dirty ? views : base,
          result.draft ?? project.views,
        );
        setReviewedConnection(recovery);
        if (dirty) {
          if (
            result.generation === state.generation &&
            differences.every((row) => row.original === row.incoming)
          ) {
            setMessage("No newer draft. Local edits preserved.");
            return;
          }
          const unchanged =
            comparison?.next.generation === result.generation &&
            JSON.stringify(comparison.differences) ===
              JSON.stringify(differences);
          setComparison({
            next: result,
            differences,
            choices: unchanged ? comparison.choices : {},
          });
          return;
        }
      }
      setComparison(undefined);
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
  if (locked) return null;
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
      <button
        disabled={busy}
        onClick={() => (dirty ? setLeaving(true) : close())}
      >
        Back to Designer
      </button>
      {leaving && dirty && (
        <p>
          Leaving discards the edits in this tab. The gateway draft stays
          unchanged.{" "}
          <button onClick={close}>Leave and discard local edits</button>{" "}
          <button onClick={() => setLeaving(false)}>Keep editing</button>
        </p>
      )}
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
      {error && <p role="alert">{error}</p>}
      {needsReview && connected && (
        <p role="status">Review latest before changing revisions.</p>
      )}
      <fieldset disabled={busy} style={{ border: 0, padding: 0 }}>
        <button disabled={!connected} onClick={() => void run("review")}>
          Review latest
        </button>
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

            {comparison ? (
              <fieldset
                disabled={!!error || needsReview || !connected}
                style={{ border: 0, padding: 0 }}
              >
                <Review
                  comparison={comparison}
                  generation={state.generation}
                  choose={setComparison}
                  resolve={resolve}
                />
              </fieldset>
            ) : (
              <p>
                Review latest checks for incoming changes and preserves unsaved
                text. This page has no live controls.
              </p>
            )}
            {Array.from(fields(views), ([key, field]) => {
              const prior = previous.get(key)?.value;
              return (
                <label
                  key={key}
                  style={{
                    display: "grid",
                    gridTemplateColumns: "1fr 2fr",
                    gap: 12,
                    margin: "12px 0",
                    borderTop: "1px solid #cad8e4",
                    paddingTop: 12,
                    overflowWrap: "anywhere",
                  }}
                >
                  <strong>{field.name}</strong>
                  <span>
                    Published · {published.get(key)?.value}
                    {prior !== undefined && (
                      <>
                        <br />
                        Rollback · {prior}
                      </>
                    )}
                  </span>
                  <input
                    aria-label={field.name}
                    style={{ gridColumn: 2, padding: 8 }}
                    value={field.value}
                    readOnly={!!comparison}
                    onChange={(event) => {
                      const next = structuredClone(views);
                      fields(next).get(key)?.write(event.currentTarget.value);
                      setViews(next);
                    }}
                  />
                </label>
              );
            })}
            <div style={{ display: "flex", gap: 12, marginTop: 20 }}>
              <button
                disabled={!dirty || blocked}
                onClick={() => void run("stage")}
              >
                Stage draft
              </button>
              {state.draft ? (
                <>
                  <button
                    disabled={dirty || blocked}
                    onClick={() => void run("publish")}
                  >
                    Publish draft
                  </button>
                  <button
                    disabled={dirty || blocked}
                    onClick={() => void run("discard")}
                  >
                    Discard draft
                  </button>
                </>
              ) : (
                state.previous && (
                  <button
                    disabled={dirty || blocked}
                    onClick={() => void run("rollback")}
                  >
                    Restore previous screens
                  </button>
                )
              )}
            </div>
          </>
        )}
      </fieldset>
      {message && !needsReview && (
        <p role="status">
          {message} · v{state.version}
        </p>
      )}
    </main>
  );
}
