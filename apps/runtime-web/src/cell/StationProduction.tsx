import { useEffect, useState } from "react";
import "./station-production.css";

interface Archive {
  count: number;
  passes: number;
  missing: number;
  rows: {
    cycle: number;
    part: string;
    result: string;
    observed_utc: string;
    passed: number;
    failed: number;
  }[];
}
interface ProductionProps {
  total: string;
  part: string;
  result: string;
  uptime: string;
  elapsed: string;
}

async function report(
  format: "json" | "pdf" | "csv" | "alarms",
  signal?: AbortSignal,
) {
  const response = await fetch("/station-production/" + format, {
    headers: {
      Authorization:
        "Bearer " + localStorage.getItem("openwebhmi.sessionToken"),
    },
    cache: "no-store",
    signal,
    redirect: "error",
  });
  const expected = format === "alarms" ? "json" : format;
  if (!response.ok || !response.headers.get("content-type")?.includes(expected))
    throw Error("Report unavailable");
  return response;
}

interface JournalEntry {
  alarm_id: string;
  ts_ms: number;
  from_state: string;
  to_state: string;
  who: string | null;
  note: string | null;
}

interface AlarmHistoryProps {
  connected: boolean;
  faultCode: string;
}

const eventLabels: Record<string, string> = {
  active: "Activated",
  acked: "Acknowledged",
  cleared: "Cleared",
};

export function StationAlarmHistory({
  connected,
  faultCode,
}: AlarmHistoryProps) {
  const [events, setEvents] = useState<JournalEntry[]>();
  const [failed, setFailed] = useState(false);
  const [revision, refresh] = useState(0);
  useEffect(() => {
    if (!connected) {
      setEvents(undefined);
      return;
    }
    const controller = new AbortController();
    let pending = false;
    async function read() {
      if (pending) return;
      pending = true;
      try {
        const result = await (await report("alarms", controller.signal)).json();
        if (!Array.isArray(result.rows)) throw Error("Invalid journal");
        if (!controller.signal.aborted) {
          setEvents(result.rows);
          setFailed(false);
        }
      } catch {
        if (!controller.signal.aborted) {
          setEvents(undefined);
          setFailed(true);
        }
      } finally {
        pending = false;
      }
    }
    void read();
    // An acknowledgement need not change the PLC code.
    const timer = window.setInterval(() => void read(), 10000);
    return () => {
      controller.abort();
      window.clearInterval(timer);
    };
  }, [connected, faultCode, revision]);
  return (
    <section
      className="station-production station-history"
      aria-label="Alarm history"
    >
      <div className="report-actions">
        <div>
          <strong>Alarm history</strong>
          <span>Gateway journal · Latest 100 transitions · Local time</span>
        </div>
        <button
          disabled={!connected}
          onClick={() => refresh((value) => value + 1)}
        >
          Refresh history
        </button>
      </div>
      {!connected || failed ? (
        <p role="alert">
          Alarm history unavailable. Check the gateway, journal and sign-in.
        </p>
      ) : !events ? (
        <p role="status">Reading history…</p>
      ) : !events.length ? (
        <p role="status">No recorded Station 01 alarms.</p>
      ) : (
        <div className="report-table">
          <table aria-label="Station 01 alarm transitions">
            <thead>
              <tr>
                <th>Time</th>
                <th>Alarm</th>
                <th>Event</th>
                <th>User</th>
                <th>Note</th>
              </tr>
            </thead>
            <tbody>
              {events.map((event, index) => (
                <tr key={index}>
                  <td>{new Date(event.ts_ms).toLocaleString()}</td>
                  <td>
                    {event.alarm_id === "station01-jam"
                      ? "101 · Outfeed jam"
                      : "202 · Low air pressure"}
                  </td>
                  <td>{eventLabels[event.to_state] ?? event.to_state}</td>
                  <td>{event.who ?? "—"}</td>
                  <td>{event.note ?? "—"}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </section>
  );
}

export function StationProduction({
  total,
  part,
  result,
  uptime,
  elapsed,
}: ProductionProps) {
  const [saved, setSaved] = useState<Archive>();
  const [failed, setFailed] = useState(false);
  const [busy, setBusy] = useState(false);
  const [downloadError, setDownloadError] = useState(false);
  const [revision, refresh] = useState(0);
  useEffect(() => {
    const controller = new AbortController();
    let pending = false;
    async function read() {
      if (pending) return;
      pending = true;
      try {
        const data: Archive = await (
          await report("json", controller.signal)
        ).json();
        if (!controller.signal.aborted) {
          setSaved(data);
          setFailed(false);
          // The PLC count can arrive before the recorder confirms its second scan.
          if ((data.rows[0]?.cycle ?? 0) >= Number(total) || total === "—")
            window.clearInterval(timer);
        }
      } catch {
        if (!controller.signal.aborted) setFailed(true);
      } finally {
        pending = false;
      }
    }
    void read();
    const timer = window.setInterval(() => void read(), 3000);
    return () => {
      controller.abort();
      window.clearInterval(timer);
    };
  }, [revision, total]);
  async function download(format: "pdf" | "csv") {
    setBusy(true);
    setDownloadError(false);
    try {
      const blob = await (await report(format)).blob();
      const link = document.createElement("a");
      link.href = URL.createObjectURL(blob);
      link.download = "Station-01-production." + format;
      link.click();
      URL.revokeObjectURL(link.href);
    } catch {
      setDownloadError(true);
    } finally {
      setBusy(false);
    }
  }
  const last = saved?.rows[0]?.cycle ?? 0;
  return (
    <section className="station-production">
      <div className="report-actions">
        <div>
          <strong>Station 01 · Part records</strong>
          <span>SQLite · Current recording</span>
        </div>
        <button onClick={() => refresh((value) => value + 1)}>Refresh</button>
        {(["csv", "pdf"] as const).map((format) => (
          <button
            key={format}
            disabled={busy || failed || !saved?.count}
            onClick={() => void download(format)}
          >
            Download {format.toUpperCase()}
          </button>
        ))}
      </div>
      <div className="report-summary">
        <div>
          PLC assembled<strong>{total}</strong>
        </div>
        <div>
          Last inspection
          <strong>
            {part} · {result}
          </strong>
        </div>
        <div>
          Saved parts<strong>{saved?.count ?? "—"}</strong>
        </div>
        <div>
          Saved rejects
          <strong>{saved ? saved.count - saved.passes : "—"}</strong>
        </div>
      </div>
      <p>
        Run time {uptime} s of {elapsed} s planned. Time stopped lowers
        availability and OEE.
      </p>
      {failed ? (
        <p role="alert">
          Archive unavailable. Check the local recorder and sign-in, then
          refresh.
        </p>
      ) : !saved ? (
        <p role="status">Reading the archive…</p>
      ) : (
        <p role="status">
          {total === "—"
            ? "PLC count unavailable. Showing saved records."
            : last > Number(total)
              ? "PLC counter reset. Start a new recording."
              : last < Number(total)
                ? "Waiting for the latest completed part to be saved."
                : last
                  ? "Latest PLC count recorded."
                  : "Waiting for the first completed part."}{" "}
          {saved.missing > 0 &&
            saved.missing + " missing between saved cycles."}{" "}
          Earlier PLC totals are not backfilled.
        </p>
      )}
      {downloadError && <p role="alert">Export failed. Refresh and retry.</p>}
      {saved && saved.count > 0 && (
        <div className="report-table">
          <table>
            <caption>
              Latest {saved.rows.length} saved parts · CSV includes all recorded
              parts · PDF summarizes the run
            </caption>
            <thead>
              <tr>
                <th>Saved locally</th>
                <th>Cycle</th>
                <th>Part ID</th>
                <th>Result</th>
                <th>PLC good</th>
                <th>PLC rejects</th>
              </tr>
            </thead>
            <tbody>
              {saved.rows.map((row) => (
                <tr key={row.cycle}>
                  <td>{new Date(row.observed_utc).toLocaleString()}</td>
                  <td>{row.cycle}</td>
                  <td>{row.part}</td>
                  <td>
                    <span
                      className="ow-badge"
                      data-tone={row.result === "Pass" ? "good" : "fault"}
                    >
                      {row.result}
                    </span>
                  </td>
                  <td>{row.passed}</td>
                  <td>{row.failed}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </section>
  );
}
