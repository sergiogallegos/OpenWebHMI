import { useRef, useState } from "react";
import type {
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
  request(project: string, command: ReportCommand) {
    return new Promise<ReportSnapshot>((resolve, reject) => {
      if (this.pending) throw Error("Another report request is pending");
      const id = crypto.randomUUID();
      this.pending = { project, id, resolve, reject };
      try {
        this.send({
          kind: "report.request",
          project_id: project,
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
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  async function request(command: ReportCommand) {
    setBusy(true);
    setError("");
    try {
      const result = await client.request(project, command);
      setSnapshot({ ...result, data: null });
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
  function open(jobs: boolean) {
    if (busy) return;
    setApplication(jobs);
    setSnapshot(undefined);
    dialog.current?.showModal();
    void request({ action: jobs ? "job_list" : "list" });
  }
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
        <h2 style={{ marginTop: 0 }}>{snapshot?.name ?? title}</h2>
        <button
          disabled={busy || !snapshot}
          onClick={() =>
            snapshot &&
            request(
              application
                ? { action: "job_start", revision: snapshot.revision }
                : { action: "start" },
            )
          }
        >
          {application ? "Run job" : "Run report"}
        </button>{" "}
        <button disabled={busy} onClick={refresh}>
          Refresh
        </button>
        {error && <p role="alert">{error}</p>}
        {snapshot && (
          <>
            <p>
              Release {snapshot.revision.slice(0, 12)} · Refresh to check
              progress
            </p>
            {!snapshot.jobs.length && <p>No recent runs</p>}
            {snapshot.jobs.map((job) => (
              <div
                key={job.id}
                style={{ padding: "10px 0", borderTop: "1px solid #cbd5e1" }}
              >
                <small>{new Date(job.queued_at * 1000).toLocaleString()}</small>{" "}
                <code>{job.id.slice(0, 8)}</code> ·{" "}
                {job.scheduled ? "Scheduled" : "Manual"} ·{" "}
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
