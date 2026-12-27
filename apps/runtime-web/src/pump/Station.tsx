import { useState } from "react";
import { ViewRenderer, type BoundValue } from "@openwebhmi/component-library";
import type { View } from "@openwebhmi/protocol";
import { LegalSource } from "../modules/LegalSource";
import {
  advance,
  alarms,
  command,
  flow,
  initial,
  pressure,
  type State,
  type Specification,
} from "./model";

export interface Snapshot {
  pump: Specification;
  view: View;
  revision: string;
}
const display = (value: number | null) =>
  value === null ? "—" : Number(value.toFixed(2)).toString();

function diagnostics(state: State) {
  const values: Record<string, BoundValue> = {};
  function add(path: string, value: number | boolean) {
    values[path] = {
      quality: state.loss ? "stale" : "good",
      ts: 0,
      value:
        typeof value === "boolean"
          ? { type: "bool", value }
          : { type: "real", value },
    };
  }
  add("tank/0/level", 100 - state.service / 10);
  add("tank/1/level", state.service / 10);
  add(state.spec.pressure_binding, pressure(state) ?? 0);
  add("header/flow", flow(state) ?? 0);
  state.faults.forEach((fault, index) => {
    add("pump/" + index + "/running", state.active === index);
    add("pump/" + index + "/fault", fault);
  });
  return values;
}

function Process({ state }: { state: State }) {
  return (
    <div className="process">
      {state.spec.tanks.map((label, index) => {
        const level =
          index === 0 ? 100 - state.service / 10 : state.service / 10;
        return (
          <div
            className="vessel"
            key={label}
            style={{ gridColumn: index === 0 ? 1 : 3 }}
          >
            <small>TK-10{index + 1}</small>
            <b>{label}</b>
            <div className="tank">
              <div style={{ height: state.loss ? 0 : level + "%" }} />
            </div>
            <strong>{state.loss ? "—" : display(level)} %</strong>
          </div>
        );
      })}
      <div className="pipes">
        {state.spec.pumps.map((name, index) => {
          const status = state.loss
            ? "Unknown"
            : state.faults[index]
              ? "Fault"
              : state.active === index
                ? "Running"
                : "Standby";
          return (
            <div key={name} data-state={status}>
              <i />
              <span>
                <b>{name}</b>
                {status}
              </span>
            </div>
          );
        })}
      </div>
    </div>
  );
}

function Trend({ state }: { state: State }) {
  const limit = state.spec.pressure_limit_kpa;
  const height = (value: number) => 120 - value / 5;
  return (
    <section className="panel">
      <h2>
        Header pressure <small>kPa · last 60 min</small>
      </h2>
      <svg
        viewBox="-45 -12 650 150"
        role="img"
        aria-label="Pressure history with high limit"
      >
        {[0, 100, 200, 300, 400, 500, 600].map((value) => (
          <line
            key={value}
            x1="0"
            x2="600"
            y1={height(value)}
            y2={height(value)}
            stroke="#e3eaf0"
          />
        ))}
        {[0, 200, 400, 600].map((value) => (
          <text
            key={value}
            x="-7"
            y={height(value) + 5}
            textAnchor="end"
            fontSize="16"
            fill="#536a7b"
          >
            {value}
          </text>
        ))}
        <line
          y1={height(limit)}
          y2={height(limit)}
          x1="0"
          x2="600"
          stroke="#bd411c"
          strokeDasharray="6 4"
        />
        {state.history.map((sample, index) => {
          const prior = state.history[index - 1];
          if (sample.pressure === null) return null;
          const x = 596 - (state.minute - sample.minute) * 9.85;
          return (
            <g key={sample.minute}>
              {prior?.pressure != null && (
                <line
                  x1={x - 9.85}
                  x2={x}
                  y1={height(prior.pressure)}
                  y2={height(sample.pressure)}
                  stroke="#087777"
                  strokeWidth="3"
                />
              )}
              <circle
                cx={x}
                cy={height(sample.pressure)}
                r="3"
                fill={sample.pressure > limit ? "#bf360d" : "#087777"}
              >
                <title>
                  {sample.minute} min · {sample.pressure} kPa
                </title>
              </circle>
            </g>
          );
        })}
      </svg>
      <div className="between">
        <small>−60 min</small>
        <small className="threshold">High above {limit} kPa</small>
        <small>Now</small>
      </div>
    </section>
  );
}

export function Station({ snapshot }: { snapshot: Snapshot }) {
  const [state, setState] = useState(() => initial(snapshot.pump));
  const [maintenance, showMaintenance] = useState(false);
  const send = (action: Parameters<typeof command>[1]) =>
    setState((current) => command(current, action));
  const active = alarms(state);
  return (
    <main data-revision={snapshot.revision}>
      <header>
        <div>
          <small>OPENWEBHMI / WATER SYSTEMS</small>
          <h1>{state.spec.name}</h1>
        </div>
        <span className="badge">Simulation only</span>
      </header>
      <nav>
        <button
          aria-pressed={!maintenance}
          onClick={() => showMaintenance(false)}
        >
          Overview
        </button>
        <button
          aria-pressed={maintenance}
          onClick={() => showMaintenance(true)}
        >
          Maintenance
        </button>
        <b data-minute={state.minute}>{state.minute} min</b>
        {[1, 15, 60].map((count) => (
          <button
            key={count}
            onClick={() => setState((current) => advance(current, count))}
          >
            +{count} min
          </button>
        ))}
        <button onClick={() => setState(initial(snapshot.pump))}>
          Reset simulation
        </button>
      </nav>
      <div role="status" className={active.length ? "alarm" : "healthy"}>
        {active.length ? active.join(" · ") : "Normal · No active alarms"}
      </div>
      {maintenance ? (
        <section className="panel">
          <h2>
            Service diagnostics <small>Simulated run time</small>
          </h2>
          <div className="totals">
            {state.spec.pumps.map((name, index) => (
              <div key={name}>
                <small>{name}</small>
                <strong>{state.minutes[index]} min</strong>
              </div>
            ))}
          </div>
          <ViewRenderer
            projectId="pump"
            view={snapshot.view}
            connected
            simulation
            boundValues={diagnostics(state)}
            onWriteTag={() => {}}
            onSubscribeAlarms={() => () => {}}
            onAckAlarm={() => {}}
            onReadHistory={async () => []}
          />
        </section>
      ) : (
        <div className="workspace">
          <div>
            <section className="panel">
              <h2>
                Transfer loop <small>1,000 L per vessel</small>
              </h2>
              <Process state={state} />
              <div className="totals">
                <div>
                  <small>Pressure</small>
                  <strong data-reading="pressure">
                    {display(pressure(state))} kPa
                  </strong>
                </div>
                <div>
                  <small>Flow</small>
                  <strong>{display(flow(state))} L/min</strong>
                </div>
                <div>
                  <small>Transferred</small>
                  <strong data-reading="total">
                    {display(state.transferred)} L
                  </strong>
                </div>
              </div>
            </section>
            <Trend state={state} />
          </div>
          <div>
            <section className="panel">
              <h2>Operation</h2>
              <div className="row">
                {(["Auto", "Manual"] as const).map((mode) => (
                  <button
                    key={mode}
                    disabled={state.loss}
                    aria-pressed={state.automatic === (mode === "Auto")}
                    onClick={() =>
                      send({ type: mode === "Auto" ? "auto" : "manual" })
                    }
                  >
                    {mode}
                  </button>
                ))}
              </div>
              <label>
                Speed setpoint <b>{state.speed}%</b>
                <input
                  type="range"
                  min="40"
                  max="100"
                  disabled={state.loss}
                  value={state.speed}
                  onChange={(event) =>
                    send({ type: "speed", value: Number(event.target.value) })
                  }
                />
              </label>
              {state.automatic ? (
                <p>
                  Start at 35% or lower. Stop at 75%. The available pump with
                  the least run time starts first.
                </p>
              ) : (
                <div className="row">
                  {state.spec.pumps.map((name, index) => (
                    <button
                      key={name}
                      disabled={
                        state.loss ||
                        state.active !== null ||
                        state.faults[index] ||
                        state.service >= 900
                      }
                      onClick={() => send({ type: "start", index })}
                    >
                      Start {name}
                    </button>
                  ))}
                  <button
                    disabled={state.active === null}
                    onClick={() => send({ type: "stop" })}
                  >
                    Stop
                  </button>
                </div>
              )}
            </section>
            <section className="panel">
              <h2>Test conditions</h2>
              <div className="row">
                {state.spec.pumps.map((name, index) => (
                  <button
                    key={name}
                    aria-pressed={state.faults[index]}
                    disabled={state.loss}
                    onClick={() => send({ type: "fault", index })}
                  >
                    {state.faults[index] ? "Restore " : "Trip "}
                    {name}
                  </button>
                ))}
              </div>
              <div className="row">
                <button
                  disabled={state.loss}
                  aria-pressed={state.surge}
                  onClick={() => send({ type: "pressure" })}
                >
                  {state.surge ? "Normalize pressure" : "High pressure"}
                </button>
                <button
                  aria-pressed={state.loss}
                  onClick={() => send({ type: "loss" })}
                >
                  {state.loss ? "Restore signal" : "Lose signal"}
                </button>
              </div>
            </section>
            <section className="panel">
              <h2>
                Event journal <small>Latest 40</small>
              </h2>
              <div className="events">
                {state.events.length ? (
                  state.events.map((event, index) => (
                    <p key={index}>
                      <b>{event.minute} min</b> {event.text}
                    </p>
                  ))
                ) : (
                  <p>No transitions recorded.</p>
                )}
              </div>
            </section>
          </div>
        </div>
      )}
      <p className="revision">Offline · Revision {snapshot.revision}</p>
      <LegalSource />
    </main>
  );
}
