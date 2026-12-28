import { useCallback, useEffect, useState } from "react";
import type { View } from "@openwebhmi/protocol";
import type { DesignerClient } from "../lib/designerClient";
import { extensionIssue } from "../lib/installedExtensions";

interface Draft {
  base: View | null;
  latest: View;
}

interface Props {
  client: Pick<DesignerClient, "saveView" | "loadProject">;
  projectId: string;
  onSaved: (version: number) => void;
  onDiscard: (id: string, incoming: View | null) => void;
  hasUnfinishedJson?: (id: string) => boolean;
}

/** One independent save queue per screen, including screens no longer selected. */
export function useViewDrafts() {
  const [drafts, setDrafts] = useState<Draft[]>([]);
  const stage = useCallback((base: View | null, latest: View) => {
    setDrafts((current) => {
      const previous = current.find((item) => item.latest.id === latest.id);
      if (!previous) return [...current, { base, latest }];
      return current.map((item) => (item === previous ? { ...item, latest } : item));
    });
  }, []);
  const advance = useCallback((sent: View, discard = false) => {
    setDrafts((current) =>
      current.flatMap((item) => {
        if (item.latest.id !== sent.id) return [item];
        return discard || item.latest === sent ? [] : [{ ...item, base: sent }];
      }),
    );
  }, []);
  function renderSaves(props: Props) {
    return drafts.map((draft) => (
      <PendingView key={draft.latest.id} {...props} draft={draft} advance={advance} retry={stage} />
    ));
  }
  return { stage, renderSaves, pending: drafts.length > 0 };
}

function PendingView({
  client,
  projectId,
  draft,
  advance,
  retry,
  onSaved,
  onDiscard,
  hasUnfinishedJson,
}: Props & {
  draft: Draft;
  advance: (sent: View, discard?: boolean) => void;
  retry: (base: View | null, latest: View) => void;
}) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [incoming, setIncoming] = useState<View | null>();
  const { base, latest } = draft;
  const id = latest.id;
  const unfinished = hasUnfinishedJson?.(id);
  const issue = extensionIssue(latest.root);
  useEffect(() => {
    if (busy || error || issue) return;
    const timer = window.setTimeout(async () => {
      setBusy(true);
      try {
        const version = await client.saveView(projectId, latest, base);
        advance(latest);
        onSaved(version);
      } catch (reason) {
        setError(String(reason));
      } finally {
        setBusy(false);
      }
    }, 300);
    return () => window.clearTimeout(timer);
  }, [client, projectId, base, latest, busy, error, issue, advance, onSaved]);

  async function compare() {
    setBusy(true);
    setIncoming(undefined);
    try {
      const project = await client.loadProject(projectId);
      setIncoming(project.views.find((view) => view.id === id) ?? null);
    } catch (reason) {
      setError(String(reason));
    } finally {
      setBusy(false);
    }
  }
  if (issue && !error) return <p role="alert">Screen {id} has unsaved edits. {issue}</p>;
  if (!error) return null;
  return (
    <section role="alert" style={{ maxHeight: 260, overflow: "auto" }}>
      <p>
        Screen {id} was not saved. {error}
        {issue && ` ${issue}`}
      </p>
      <button disabled={busy} onClick={compare}>
        Compare with gateway
      </button>
      {incoming !== undefined && (
        <>
          <p>
            Review the whole screen. Saving replaces the gateway copy, including unrelated changes.
          </p>
          <details>
            <summary>Original screen</summary>
            <pre>{JSON.stringify(base, null, 2)}</pre>
          </details>
          <details>
            <summary>Local screen</summary>
            <pre>{JSON.stringify(latest, null, 2)}</pre>
          </details>
          <details>
            <summary>Gateway screen</summary>
            <pre>{JSON.stringify(incoming, null, 2)}</pre>
          </details>
          {unfinished && (
            <p>
              Finish or discard the incomplete JSON for this screen before resolving the conflict.
            </p>
          )}
          <button
            disabled={unfinished}
            onClick={() => {
              advance(latest, true);
              onDiscard(id, incoming);
            }}
          >
            Discard local screen edits
          </button>
          <button
            disabled={unfinished || Boolean(issue)}
            onClick={() => {
              advance(latest, true);
              // The reviewed snapshot becomes the guard for the next attempt.
              retry(incoming, latest);
              setIncoming(undefined);
              setError("");
            }}
          >
            {incoming ? "Save reviewed screen" : "Create missing screen"}
          </button>
        </>
      )}
    </section>
  );
}
