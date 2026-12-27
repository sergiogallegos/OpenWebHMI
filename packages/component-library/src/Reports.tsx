import { useEffect, useRef, useState } from "react";
import type {
  JobInputs,
  ClientMessage,
  ServerMessage,
  ReportSnapshot,
  ReportCommand,
} from "@openwebhmi/protocol";

export class ReportRequests {
  private pending?: {
    project: string;
    id: string;
    resolve: (value: ReportSnapshot) => void;
    reject: (error: Error) => void;
  };
  private readonly send: (message: ClientMessage) => void;
  constructor(send: (message: ClientMessage) => void) {
    this.send = send;
  }
  request(project: string, command: ReportCommand, jobId?: string) {
    return new Promise<ReportSnapshot>((resolve, reject) => {
      if (this.pending) throw Error("Another report request is pending");
      const id = crypto.randomUUID();
      this.pending = { project, id, resolve, reject };
      try {
        this.send({
          kind: "report.request",
          project_id: project,
          ...(jobId ? { job_id: jobId } : {}),
          request_id: id,
          command,
        });
      } catch (error) {
        this.pending = undefined;
        reject(error);
      }
    });
  }
  receive(message: Extract<ServerMessage, { kind: "report.result" }>) {
    const pending = this.pending;
    if (
      !pending ||
      message.request_id !== pending.id ||
      message.project_id !== pending.project
    )
      return;
    this.pending = undefined;
    if (message.report) pending.resolve(message.report);
    else pending.reject(Error(message.error ?? "Report unavailable"));
  }
  close() {
    this.pending?.reject(Error("Disconnected. Refresh to check job status."));
    this.pending = undefined;
  }
}

export function Reports({
  client,
  project,
}: {
  client: ReportRequests;
  project: string;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [snapshot, setSnapshot] = useState<ReportSnapshot>();
  const [application, setApplication] = useState(false);
  const [history, setHistory] = useState(false);
  const [query, setQuery] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  async function request(
    command: ReportCommand,
    selected: string | null = snapshot?.job_id ?? null,
  ) {
    setBusy(true);
    setError("");
    try {
      const result = await client.request(
        project,
        command,
        selected ?? undefined,
      );
      if (selected && result.job_id !== selected)
        throw Error("Unexpected job response");
      if (dialog.current?.open) setSnapshot({ ...result, data: null });
      if (command.action === "download" && result.data) {
        const link = document.createElement("a");
        link.href = URL.createObjectURL(
          new Blob([result.data], {
            type: command.format === "csv" ? "text/csv" : "application/pdf",
          }),
        );
        link.download = "report-" + command.id + "." + command.format;
        link.click();
        URL.revokeObjectURL(link.href);
      }
    } catch (reason) {
      setSnapshot(undefined);
      setError(String(reason));
    } finally {
      setBusy(false);
    }
  }
  const refresh = () => request({ action: application ? "job_list" : "list" });
  const active =
    application &&
    !history &&
    snapshot?.jobs.some(
      (job) => job.state === "queued" || job.state === "running",
    );
  useEffect(() => {
    if (!active || busy || !dialog.current?.open) return;
    const timer = window.setInterval(() => {
      if (dialog.current?.open) void request({ action: "job_list" });
    }, 1000);
    return () => window.clearInterval(timer);
  }, [active, busy, snapshot, client, project]);

  function open(jobs: boolean) {
    if (busy) return;
    setApplication(jobs);
    setHistory(false);
    setQuery("");
    setSnapshot(undefined);
    dialog.current?.showModal();
    void request({ action: jobs ? "job_list" : "list" }, null);
  }
  const resources = snapshot?.resources;
  const fields = snapshot?.catalog?.find(
    (item) => item.id === snapshot.job_id,
  )?.parameters;
  const title = application ? "Jobs" : "Reports";
  return (
    <>
      <button type="button" disabled={busy} onClick={() => open(false)}>
        Reports
      </button>
      <button type="button" disabled={busy} onClick={() => open(true)}>
        Jobs
      </button>
      <dialog
        ref={dialog}
        onClose={(event) => {
          // A queued close event can arrive after another panel has already opened.
          if (!event.currentTarget.open) setSnapshot(undefined);
        }}
        aria-label={title}
        style={{
          width: 540,
          maxWidth: "88vw",
          border: "1px solid #64748b",
          borderRadius: 10,
          padding: 24,
          color: "#152639",
          background: "#f8fafc",
        }}
      >
        <button
          style={{ float: "right" }}
          onClick={() => dialog.current?.close()}
        >
          Close
        </button>
        <h2 style={{ marginTop: 0 }}>
          {history ? "Job history" : (snapshot?.name ?? title)}
        </h2>
        {application && snapshot?.catalog && (
          <label style={{ display: "block", marginBottom: 12 }}>
            Application job{" "}
            <select
              aria-label="Application job"
              disabled={busy}
              value={snapshot.job_id}
              onChange={(event) => {
                const selected = event.currentTarget.value;
                setHistory(false);
                setQuery("");
                setSnapshot(undefined);
                void request({ action: "job_list" }, selected);
              }}
            >
              {snapshot.catalog.map((item) => (
                <option key={item.id} value={item.id}>
                  {item.name} · {item.id}
                </option>
              ))}
            </select>
          </label>
        )}
        {application && (
          <button
            type="button"
            disabled={busy}
            onClick={() => {
              setHistory(!history);
              setSnapshot(undefined);
              setQuery("");
              void request(
                history
                  ? { action: "job_list" }
                  : { action: "job_history", query: "" },
              );
            }}
          >
            {history ? "Current jobs" : "History"}
          </button>
        )}{" "}
        {history ? (
          <form
            style={{ display: "flex", gap: 8, marginTop: 12 }}
            onSubmit={(event) => {
              event.preventDefault();
              if (!busy) void request({ action: "job_history", query });
            }}
          >
            <input
              type="search"
              aria-label="Search job history"
              placeholder="Run ID, release, state, result or log"
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              style={{ flex: 1, minWidth: 0 }}
            />
            <button type="submit" disabled={busy}>
              Search
            </button>
          </form>
        ) : (
          <>
            <form
              key={JSON.stringify([
                project,
                snapshot?.revision,
                snapshot?.job_id,
              ])}
              onSubmit={(event) => event.preventDefault()}
              style={{ display: "inline" }}
            >
              {fields && (
                <fieldset
                  style={{
                    margin: "12px 0",
                    border: "1px solid #94a3b8",
                    borderRadius: 6,
                  }}
                >
                  <legend>Job inputs</legend>
                  {Object.entries(fields).map(([key, field]) => (
                    <label
                      key={key}
                      style={{
                        display: "grid",
                        gridTemplateColumns: "1fr 1fr",
                        alignItems: "center",
                        gap: 8,
                        margin: "8px 0",
                        overflowWrap: "anywhere",
                      }}
                    >
                      <span>
                        {key.replace(/_/g, " ")}
                        {field.type === "number"
                          ? " (" + field.min + "–" + field.max + ")"
                          : field.type === "text"
                            ? " (up to " + field.max_length + ")"
                            : ""}
                      </span>
                      {field.type === "boolean" ? (
                        <input
                          name={"input_" + key}
                          type="checkbox"
                          style={{ justifySelf: "start" }}
                        />
                      ) : field.type === "choice" ? (
                        <select
                          name={"input_" + key}
                          required
                          defaultValue=""
                          style={{ minWidth: 0 }}
                        >
                          <option value="" disabled>
                            Choose…
                          </option>
                          {field.options.map((option) => (
                            <option key={option} value={option}>
                              {option}
                            </option>
                          ))}
                        </select>
                      ) : field.type === "number" ? (
                        <input
                          name={"input_" + key}
                          type="number"
                          required
                          min={field.min}
                          max={field.max}
                          step="any"
                          style={{ minWidth: 0 }}
                        />
                      ) : (
                        <input
                          name={"input_" + key}
                          type="text"
                          required
                          style={{ minWidth: 0 }}
                          onInput={(event) => {
                            const input = event.currentTarget;
                            input.setCustomValidity(
                              input.value.trim() &&
                                [...input.value].length <= field.max_length
                                ? ""
                                : "Enter nonblank text up to " +
                                    field.max_length +
                                    " characters.",
                            );
                          }}
                        />
                      )}
                    </label>
                  ))}
                </fieldset>
              )}
              <button
                type="button"
                disabled={busy || !snapshot}
                onClick={(event) => {
                  const form = event.currentTarget.form;
                  if (!snapshot || !form?.reportValidity()) return;
                  if (!application) return void request({ action: "start" });
                  const data = new FormData(form);
                  const parameters: JobInputs = {};
                  for (const [key, field] of Object.entries(fields ?? {})) {
                    const value = data.get("input_" + key);
                    parameters[key] =
                      field.type === "boolean"
                        ? value !== null
                        : field.type === "number"
                          ? Number(value)
                          : String(value);
                  }
                  void request({
                    action: "job_start",
                    revision: snapshot.revision,
                    ...(fields ? { parameters } : {}),
                  });
                }}
              >
                {application ? "Run job" : "Run report"}
              </button>
            </form>{" "}
            <button disabled={busy} onClick={refresh}>
              Refresh
            </button>
          </>
        )}
        {error && <p role="alert">{error}</p>}
        {snapshot && (
          <>
            {history ? (
              <p>Up to 50 matching runs across releases</p>
            ) : (
              <p>
                Release {snapshot.revision.slice(0, 12)} ·{" "}
                {active
                  ? "Updating automatically"
                  : "Refresh to check progress"}
              </p>
            )}
            {resources && (
              <section
                aria-label="Project calculation capacity"
                style={{ background: "#e2e8f0", borderRadius: 6, padding: 12 }}
              >
                <b>Project capacity</b>
                <div>
                  {resources.active}/{resources.limits.max_workers} workers busy
                  · {resources.queued} queued · {resources.rejected} rejected
                  since activation
                </div>
                <small>
                  Per queue: {resources.limits.queue_depth} waiting · Per
                  worker: {resources.limits.memory_mib} MiB virtual memory,{" "}
                  {resources.limits.cpu_seconds} CPU seconds
                </small>
              </section>
            )}
            {!snapshot.jobs.length && (
              <p>{history ? "No matching runs" : "No recent runs"}</p>
            )}
            {snapshot.jobs.map((job) => (
              <div
                key={job.id}
                style={{ padding: "10px 0", borderTop: "1px solid #cbd5e1" }}
              >
                {job.origin && (
                  <div>
                    <b>{job.origin.name}</b> · Release{" "}
                    <code title={job.origin.revision}>
                      {job.origin.revision.slice(0, 12)}
                    </code>
                    <div>
                      Finished{" "}
                      {new Date(job.origin.finished_at * 1000).toLocaleString()}
                    </div>
                  </div>
                )}
                <small>
                  {job.origin && "Queued "}
                  {new Date(job.queued_at * 1000).toLocaleString()}
                </small>{" "}
                <code title={job.id}>
                  {job.origin ? job.id : job.id.slice(0, 8)}
                </code>{" "}
                · {job.scheduled ? "Scheduled" : "Manual"} ·{" "}
                <strong>{job.state}</strong>{" "}
                {job.progress !== undefined && (
                  <div>
                    <progress
                      aria-label="Job progress"
                      max={100}
                      value={job.progress}
                    />{" "}
                    {job.progress}%
                  </div>
                )}
                {job.result && (
                  <output
                    style={{
                      display: "block",
                      whiteSpace: "pre-wrap",
                      overflowWrap: "anywhere",
                    }}
                  >
                    {job.result}
                  </output>
                )}
                {job.error && <p role="alert">{job.error}</p>}
                {job.log && (
                  <details>
                    <summary>Run log</summary>
                    <pre
                      style={{
                        whiteSpace: "pre-wrap",
                        overflowWrap: "anywhere",
                      }}
                    >
                      {job.log}
                    </pre>
                  </details>
                )}
                {["queued", "running"].includes(job.state) && (
                  <button
                    disabled={busy}
                    onClick={() =>
                      request({
                        action: application ? "job_cancel" : "cancel",
                        id: job.id,
                      })
                    }
                  >
                    Cancel
                  </button>
                )}
                {!application &&
                  job.state === "complete" &&
                  (["csv", "pdf"] as const).map((format) => (
                    <button
                      key={format}
                      disabled={busy}
                      onClick={() =>
                        request({ action: "download", id: job.id, format })
                      }
                    >
                      {format.toUpperCase()}
                    </button>
                  ))}
              </div>
            ))}
          </>
        )}
      </dialog>
    </>
  );
}
