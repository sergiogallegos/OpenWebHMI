import { DemoHome } from "../kits/DemoHome";
import {
  useEffect,
  useRef,
  useState,
  type Dispatch,
  type SetStateAction,
  type ReactNode,
} from "react";
import { blocks, type Frame } from "./motion";
import {
  advance,
  initial,
  manual,
  reset,
  start,
  display,
  mdi,
  type Controller,
} from "./controller";
import { Mill } from "./Mill";

type Change = Dispatch<SetStateAction<Controller>>;
interface MonitorProps {
  frame: Frame | null;
  source: string;
  children?: ReactNode;
  controls?: { state: Controller; change: Change };
}
const axes = ["X", "Y", "Z"] as const;

export function Preview() {
  const [state, change] = useState({ ...initial, phase: 6500 });
  useEffect(() => {
    let last = performance.now();
    const timer = window.setInterval(() => {
      const now = performance.now(),
        elapsed = Math.min(200, now - last);
      last = now;
      change((current) => advance(current, elapsed));
    }, 50);
    return () => window.clearInterval(timer);
  }, []);
  return (
    <Monitor
      source="Browser simulation"
      frame={display(state)}
      controls={{ state, change }}
    />
  );
}

interface KeypadProps {
  change: Change;
}
function Keypad({ change }: KeypadProps) {
  const [line, set] = useState("");
  return (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        change((current) => mdi(current, line));
        set("");
      }}
    >
      <input
        value={line}
        aria-label="MDI block"
        placeholder="G00 X50"
        onChange={(event) => set(event.target.value)}
        maxLength={20}
      />
      <div className="digits">
        {Array.from("GXYZM789-456.1230").map((key) => (
          <button
            type="button"
            key={key}
            onClick={() => set((line + key).slice(0, 20))}
          >
            {key}
          </button>
        ))}
        <button type="button" onClick={() => set(line.slice(0, -1))}>
          ⌫
        </button>
        <button disabled={!line.trim()}>Enter</button>
      </div>
      <p>
        One axis per move · G00 X50
        <br />
        Spindle M03 / M04 / M05
        <br />
        Coolant M08 / M09
      </p>
    </form>
  );
}

export function Monitor({ frame, source, children, controls }: MonitorProps) {
  const [top, view] = useState(false);
  const [step, increment] = useState(1);
  const [page, select] = useState("Program");
  const help = useRef<HTMLDialogElement>(null);
  const state = controls?.state ?? initial;
  const {
    mode,
    alarm,
    depth,
    radius,
    dry,
    running,
    phase,
    speed,
    feed,
    single,
    optional,
    coolant,
  } = state;
  function patch(update: Partial<Controller>) {
    controls?.change((current) => ({ ...current, ...update }));
  }
  const auto = mode === "AUTO";
  const editable = !running && !phase && !alarm && auto;
  const block = frame?.Block;
  const status = !frame
    ? "Waiting for fresh data"
    : alarm
      ? "Alarm"
      : !auto
        ? mode
        : running
          ? blocks[frame.Block / 10 - 1]
          : phase
            ? "Feed hold"
            : "Ready";
  const plunge = (dry ? 4 : 5 + depth) * 30,
    cut = Math.round(Math.PI * 10 * radius);
  const rate = running
    ? ((block === 30 ? cut : block === 20 || block === 40 ? plunge : 0) *
        feed) /
      100
    : 0;
  const program = [
    "G21 G17 G90",
    "G54 T01 M06",
    "G00 X" + (55 + radius) + " Y40 Z5",
    "S6000 M03",
    "G01 Z" + (dry ? 1 : -depth) + " F" + plunge,
    "G03 I-" + radius + " J0 F" + cut,
    "G01 Z5 F" + plunge,
    "M05",
    "M30",
  ];
  const brand = (
    <b className="brand">
      <svg width="31" height="34" viewBox="0 0 32 34">
        <path
          fill="none"
          stroke="currentColor"
          strokeWidth="3"
          d="M16 2L29 9V25L16 32L3 25V9ZM3 9L16 17L29 9M16 17V32M10 6L23 13V20"
        />
      </svg>
      OpenWebHMI
    </b>
  );
  return (
    <main className="orbit">
      <header>
        {controls ? <DemoHome>{brand}</DemoHome> : brand}
        <span className="model">
          ORBIT <b>03</b> / KIT 04
        </span>
        <span className="source">{source}</span>
        <button onClick={() => help.current?.showModal()}>
          Build this HMI ↗
        </button>
        {children}
      </header>
      <div
        className={
          "ribbon " + (alarm ? "fault" : !frame || !running ? "held" : "")
        }
      >
        <strong>{status}</strong>
        <span>
          {alarm || (controls ? "Local controls only" : "Read only · mill/*")}
        </span>
        <span>G54　 G21　 G90</span>
      </div>
      <div className="screen">
        <section className="nc">
          <h2>
            {mode === "MDI" ? "Manual input" : "O0003 · Orbit.nc"}
            <small>{mode}</small>
          </h2>
          {mode === "MDI" && controls ? (
            <Keypad change={controls.change} />
          ) : (
            <>
              <div className="tabs">
                {["Program", "Setup", "Tags"].map((item) => (
                  <button
                    key={item}
                    aria-pressed={page === item}
                    onClick={() => select(item)}
                  >
                    {item}
                  </button>
                ))}
              </div>
              {page === "Program" ? (
                <div className="code">
                  <div>( ORBIT / CIRCULAR PROFILE )</div>
                  {program.map((line, index) => {
                    const n = (index - 2) * 10;
                    return (
                      <div
                        key={index}
                        className={n > 0 && block === n ? "active" : ""}
                      >
                        <i>{index >= 3 && index <= 7 ? "N" + n : ""}</i>
                        {line}
                      </div>
                    );
                  })}
                  <div> %</div>
                </div>
              ) : page === "Tags" ? (
                <div className="info">
                  {" "}
                  {frame
                    ? Object.entries(frame).map(([key, value]) => (
                        <p key={key}>
                          mill/{key}
                          <b>{Number(value.toFixed(3))}</b>
                        </p>
                      ))
                    : status}
                </div>
              ) : (
                <div className="info">
                  <p>
                    T01 <b>Ø6 mm end mill</b>
                  </p>
                  <p>
                    G54 origin <b>Lower left · Z0 top</b>
                  </p>
                  <p>
                    Stock <b>110 × 80 mm</b>
                  </p>
                  {(["radius", "depth"] as const).map((field) => (
                    <label key={field}>
                      {field} · {state[field]} mm
                      {controls && (
                        <input
                          type="range"
                          min={field === "radius" ? 10 : 1}
                          max={field === "radius" ? 30 : 2}
                          disabled={!editable}
                          value={state[field]}
                          onChange={(event) =>
                            patch({ [field]: Number(event.target.value) })
                          }
                        />
                      )}
                    </label>
                  ))}
                  {controls && (
                    <p>Reset to edit. Cycle Start runs the revised profile.</p>
                  )}
                </div>
              )}
            </>
          )}
        </section>
        <section className="graphics">
          <h2>
            Toolpath{" "}
            <span>
              {["ISO", "TOP"].map((item, index) => (
                <button
                  key={item}
                  aria-pressed={top === Boolean(index)}
                  onClick={() => view(Boolean(index))}
                >
                  {item}
                </button>
              ))}
            </span>
          </h2>
          <div className="scene">
            {frame ? (
              <Mill
                reverse={state.spindle < 0}
                {...{ frame, radius, top, dry, coolant }}
              />
            ) : (
              status
            )}
          </div>
          <footer>
            T01　 Ø6 END MILL{" "}
            <span>{auto && dry ? "DRY RUN" : "G54  /  mm"}</span>
          </footer>
        </section>
        <section className="readout">
          <h2>
            Work position <small>G54 · mm</small>
          </h2>
          {axes.map((axis) => (
            <div className="axis" key={axis}>
              {axis}
              <output>
                {frame
                  ? frame[(axis + "mm") as "Xmm" | "Ymm" | "Zmm"].toFixed(3)
                  : "—"}
              </output>
            </div>
          ))}
          <div className="gauges">
            {[
              ["Spindle", frame?.Rpm ?? 0, "rpm", 7200],
              ["Feed" + (controls ? "" : " est."), rate, "mm/min", 1500],
            ].map(([name, value, unit, max]) => (
              <div key={name}>
                <p>
                  {name}
                  <output>{frame ? Math.round(Number(value)) : "—"}</output>
                  {unit}
                </p>
                <progress value={Number(value)} max={Number(max)} />
              </div>
            ))}
          </div>
          <footer>
            <div>
              Cycle phase
              <output>
                {frame ? (frame.PhaseMs / 1000).toFixed(1) + " s" : "—"}
              </output>
            </div>
            <div>
              Parts
              <output>
                {frame ? String(frame.Parts).padStart(4, "0") : "—"}
              </output>
            </div>
          </footer>
        </section>
      </div>

      {controls && (
        <div className="deck">
          <section>
            <h3>Cycle control</h3>
            <div className="keys">
              <button
                className="go"
                disabled={!auto || running || !!alarm}
                onClick={() => controls.change(start)}
              >
                ▶<br />
                Cycle Start
              </button>
              <button
                className="hold"
                disabled={!running}
                onClick={() => patch({ running: false })}
              >
                Ⅱ<br />
                Feed Hold
              </button>
              <button className="reset" onClick={() => controls.change(reset)}>
                ↺<br />
                Reset
              </button>
            </div>
            <div className="keys">
              {(["AUTO", "JOG", "MDI"] as const).map((key) => (
                <button
                  key={key}
                  disabled={!!alarm}
                  aria-pressed={mode === key}
                  title="Changing mode resets the profile"
                  onClick={() => {
                    if (mode !== key)
                      controls.change((current) => ({
                        ...reset(current),
                        mode: key,
                      }));
                  }}
                >
                  {key}
                </button>
              ))}
            </div>
          </section>
          {auto ? (
            <section>
              <h3>Program options</h3>
              <div className="keys">
                <button
                  aria-pressed={single}
                  onClick={() => patch({ single: !single })}
                >
                  Single block
                </button>
                <button
                  aria-pressed={dry}
                  disabled={!editable}
                  title="Reset before changing dry run"
                  onClick={() => patch({ dry: !dry })}
                >
                  Dry run
                </button>
                <button
                  aria-pressed={optional}
                  onClick={() => patch({ optional: !optional })}
                >
                  Part stop
                </button>
              </div>
              <div className="keys">
                <button
                  aria-pressed={coolant}
                  onClick={() => patch({ coolant: !coolant })}
                >
                  Coolant
                </button>
                <button onClick={() => select("Setup")}>Tool setup</button>
                <button onClick={() => select("Tags")}>Diagnostics</button>
              </div>
            </section>
          ) : (
            <section>
              <h3>
                Jog · mm{" "}
                <select
                  aria-label="Jog increment"
                  value={step}
                  onChange={(event) => increment(Number(event.target.value))}
                >
                  {[0.01, 0.1, 1, 10].map((n) => (
                    <option key={n}>{n}</option>
                  ))}
                </select>
              </h3>
              {[-1, 1].map((direction) => (
                <div key={direction} className="keys">
                  {axes.map((axis) => (
                    <button
                      key={axis}
                      disabled={!!alarm}
                      onClick={() =>
                        controls.change((current) =>
                          manual(current, axis, step * direction),
                        )
                      }
                    >
                      {axis}
                      {direction === 1 ? "+" : "−"}
                    </button>
                  ))}
                </div>
              ))}
            </section>
          )}
          <section>
            <h3>{auto ? "Spindle override" : "Manual spindle"}</h3>
            {auto ? (
              <Override value={speed} onChange={(speed) => patch({ speed })} />
            ) : (
              <>
                <div className="keys">
                  {["CW", "Stop", "CCW"].map((label, index) => (
                    <button
                      key={label}
                      disabled={!!alarm}
                      aria-pressed={state.spindle === (1 - index) * 6000}
                      onClick={() => patch({ spindle: (1 - index) * 6000 })}
                    >
                      {label}
                    </button>
                  ))}
                </div>
                <div className="keys">
                  <button
                    disabled={!!alarm}
                    onClick={() =>
                      patch({ position: { X: 55 + radius, Y: 40, Z: 5 } })
                    }
                  >
                    Home
                  </button>
                  <button
                    disabled={!!alarm}
                    aria-pressed={coolant}
                    onClick={() => patch({ coolant: !coolant })}
                  >
                    Coolant
                  </button>
                </div>
              </>
            )}
          </section>
          <section>
            <h3>Feed override</h3>
            <Override
              value={feed}
              onChange={(feed) => patch({ feed })}
              disabled={!auto}
            />
          </section>
        </div>
      )}
      <div className="caption">
        OpenWebHMI　 /　 Orbit 03{" "}
        <span>
          {controls
            ? "Mode changes reset the virtual cycle · No PLC writes"
            : "OPC UA · 7 monitored tags"}
        </span>
      </div>
      <dialog ref={help}>
        <button onClick={() => help.current?.close()}>Close ×</button>
        <h1>Build Orbit 03</h1>
        <p>Kit 4 · OpenWebHMI + CODESYS via OPC UA</p>
        <h3>01　Explore the browser simulation</h3>
        <p>
          Hold the feed, choose Single block and press Cycle Start to advance to
          the next boundary. Reset to change depth or try a dry run above the
          stock. In JOG, choose a step and move one axis. MDI accepts one
          virtual move at a time. The program listing illustrates a fixed cycle.
        </p>
        <h3>02　Create a virtual PLC</h3>
        <p>
          Extract Kit 4 and follow README.md to build PLC_PRG.st with CODESYS
          ScriptEngine. The PLC repeats a 20-second profile without servos.
          Verify its seven read-only symbols on an isolated runtime.
        </p>
        <h3>03　Bind the Viewer</h3>
        <p>
          Match the NodeIds in project.toml to your server. Start the gateway
          and sign in as Viewer. Check Tags against PLC_PRG. A stale cycle clock
          blanks the display. The connected layout omits local controls.
        </p>
        {location.protocol === "file:" ? (
          <p>Open README.md beside index.html for the complete walkthrough.</p>
        ) : (
          <a href="https://openwebhmi.com/downloads/cnc-opcua.zip">
            Download Kit 4 ↓
          </a>
        )}
      </dialog>
    </main>
  );
}

interface OverrideProps {
  value: number;
  onChange: (value: number) => void;
  disabled?: boolean;
}
function Override({ value, onChange, disabled }: OverrideProps) {
  return (
    <>
      <div className="percent">
        {value}%<progress value={value} max={120} />
      </div>
      <div className="keys">
        {[-10, 0, 10].map((delta) => (
          <button
            key={delta}
            disabled={disabled || value + delta < 10 || value + delta > 120}
            onClick={() => onChange(delta ? value + delta : 100)}
          >
            {delta === 0 ? "100%" : delta > 0 ? "+10%" : "−10%"}
          </button>
        ))}
      </div>
    </>
  );
}
