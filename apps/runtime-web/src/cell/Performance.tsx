import { useState, useEffect } from "react";
import {
  cycleSeconds,
  type initial,
} from "../../../../examples/projects/automated-cell-1/simulation";
import "./performance.css";

type State = typeof initial;
type Cycle = State["records"][number] & { completed: string };
export interface Run {
  started: number;
  changed: number;
  active: number;
  cycles: Cycle[];
}

export function startRun(time: number): Run {
  return { started: time, changed: time, active: 0, cycles: [] };
}

export function trackRun(
  run: Run,
  before: State,
  after: State,
  time: number,
): Run {
  if (before.running === after.running && before.total === after.total)
    return run;
  return {
    ...run,
    changed: time,
    active: run.active + (before.running ? Math.max(0, time - run.changed) : 0),
    cycles:
      before.total === after.total
        ? run.cycles
        : [
            { ...after.records[0], completed: new Date(time).toISOString() },
            ...run.cycles,
          ],
  };
}

export function Performance({ run, running }: { run: Run; running: boolean }) {
  const [, refresh] = useState(0);
  useEffect(() => {
    const timer = window.setInterval(() => refresh((value) => value + 1), 1000);
    return () => window.clearInterval(timer);
  }, []);
  const now = Date.now();
  const elapsed = Math.max(0, now - run.started);
  const active = run.active + (running ? Math.max(0, now - run.changed) : 0);
  const automatic = run.cycles.filter((row) => row.mode === "Auto");
  const accepted = automatic.filter((row) => row.result === "Pass").length;
  const availability = active / elapsed;
  const speed = Math.min(1, (automatic.length * cycleSeconds * 1000) / active);
  const quality = accepted / automatic.length;
  const percent = (value: number) =>
    Number.isFinite(value) ? (100 * value).toFixed(1) + "%" : "Pending";
  const csv = [
    "Completed UTC,Part ID,Model,Mode,Result",
    ...run.cycles.map((row) =>
      [row.completed, row.part, row.model, row.mode, row.result].join(","),
    ),
  ].join("\r\n");
  return (
    <section className="run-report">
      <header>
        <div>
          <h3>Production report</h3>Session from{" "}
          {new Date(run.started).toLocaleString()} · Simulated
        </div>
        <a
          download="cell-1-production.csv"
          href={"data:text/csv;charset=utf-8," + encodeURIComponent(csv)}
        >
          Download CSV
        </a>
        <button type="button" onClick={() => window.print()}>
          Print / Save PDF
        </button>
      </header>
      <div className="run-metrics">
        {[
          [
            "Overall equipment effectiveness",
            percent(availability * speed * quality),
            "Availability × speed × quality",
          ],
          [
            "Availability",
            percent(availability),
            (active / 1000).toFixed(1) +
              " s running / " +
              (elapsed / 1000).toFixed(1) +
              " s elapsed",
          ],
          [
            "Speed",
            percent(speed),
            cycleSeconds +
              " s target · " +
              automatic.length +
              (automatic.length === 1
                ? " automatic cycle"
                : " automatic cycles"),
          ],
          [
            "Quality",
            percent(quality),
            accepted +
              " accepted · " +
              (automatic.length - accepted) +
              " rejected",
          ],
        ].map(([label, value, detail]) => (
          <article key={label} aria-label={label}>
            <span>{label}</span>
            <strong>{value}</strong>
            {detail}
          </article>
        ))}
      </div>
      <p>
        KPIs use automatic production since opening this demo. Stops count as
        downtime. Manual cycles appear only in the log. Reloading clears this
        session.
      </p>
      <article>
        <h3>
          Completed parts <small>{run.cycles.length} cycles</small>
        </h3>
        {!run.cycles.length ? (
          <p>
            Start production or run a single cycle to record the first part.
          </p>
        ) : (
          <div className="cycle-log">
            <table>
              <thead>
                <tr>
                  <th>Completed (UTC)</th>
                  <th>Part ID</th>
                  <th>Model</th>
                  <th>Mode</th>
                  <th>Result</th>
                </tr>
              </thead>
              <tbody>
                {run.cycles.map((row) => (
                  <tr key={row.part}>
                    <td>{row.completed.replace("T", " ").slice(0, 19)}</td>
                    <td>{row.part}</td>
                    <td>{row.model}</td>
                    <td>{row.mode}</td>
                    <td>{row.result}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </article>
    </section>
  );
}
