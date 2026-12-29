import {
  useEffect,
  useState,
  type ComponentProps,
  type ReactNode,
} from "react";
import { ViewRenderer } from "../ViewRenderer";
import type { BoundValue } from "@openwebhmi/component-library";
import tokens from "../../../../packages/component-library/src/station-tokens.json";
import "./station.css";
import { DemoHome } from "./DemoHome";

export type Display = ComponentProps<typeof ViewRenderer>;
export type Inputs = Display["boundValues"];
export function Station({
  display,
  preview,
  brand,
  mode,
  page,
  navigate,
  status,
  children,
  footer,
}: {
  display: Display;
  preview: boolean;
  brand: string;
  mode: string;
  page: string;
  navigate: (page: string) => void;
  status: ReactNode;
  children: ReactNode;
  footer: ReactNode;
}) {
  const { view } = display;
  const tabs = (view.root.props as { tabs?: { label: string }[] })?.tabs;
  const selected =
    view.root.children.find((node) => node.id === page) ??
    view.root.children[0];
  return (
    <div className="kit" style={{ fontFamily: tokens.fontFamily }}>
      <header>
        <div className="demo-heading">
          {preview && <DemoHome />}
          <div>
            <small>{mode}</small>
            <h1>{brand}</h1>
          </div>
        </div>
        {status}
      </header>
      <nav aria-label="Operator screens">
        {view.root.children.map((node, index) => (
          <button
            key={node.id}
            aria-current={node === selected ? "page" : undefined}
            onClick={() => navigate(node.id)}
          >
            <span>{String(index + 1).padStart(2, "0")}</span>
            {tabs?.[index]?.label ?? node.id}
          </button>
        ))}
      </nav>
      <div className="workspace">
        {children}
        {selected && (
          <div className="native">
            <ViewRenderer {...display} view={{ ...view, root: selected }} />
          </div>
        )}
        <footer>
          {footer} · <a href="./legal/LICENSE">License</a> ·{" "}
          <a href="./legal/THIRD_PARTY_NOTICES.md">Notices</a>
        </footer>
      </div>
    </div>
  );
}

export function exportEvidence(name: string, data: object) {
  const url = URL.createObjectURL(
    new Blob([JSON.stringify(data, null, 2)], { type: "application/json" }),
  );
  const link = document.createElement("a");
  link.href = url;
  link.download = name + ".json";
  link.click();
  URL.revokeObjectURL(url);
}

interface Observation {
  sequence: number;
  receipt: number;
  changed: number;
  recovering: boolean;
}
export function observe(
  previous: Observation | undefined,
  sample: BoundValue | undefined,
): Observation | undefined {
  if (
    !sample ||
    sample.quality !== "good" ||
    typeof sample.value.value !== "number"
  )
    return;
  if (previous && previous.receipt >= sample.ts) return previous;
  const sequence = sample.value.value;
  if (previous && previous.sequence === sequence)
    return { ...previous, receipt: sample.ts };
  return {
    sequence,
    receipt: sample.ts,
    changed: sample.ts,
    recovering:
      !!previous &&
      (sequence < previous.sequence || sample.ts - previous.changed >= 3000),
  };
}
export function useAge(
  samples: Inputs,
  signals: Record<string, string>,
  connected: boolean,
) {
  const [seen, remember] = useState<Record<string, Observation | undefined>>(
    {},
  );
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    if (!connected) {
      remember({});
      return;
    }
    remember((last) =>
      Object.fromEntries(
        Object.entries(signals).map(([id, key]) => [
          id,
          observe(last[id], samples[key]),
        ]),
      ),
    );
  }, [samples, signals, connected]);
  useEffect(() => {
    if (!connected) return;
    const timer = setInterval(() => setNow(Date.now()), 500);
    return () => clearInterval(timer);
  }, [connected]);
  return (id: string) => {
    const value = seen[id];
    if (!connected || !value) return { age: null, status: "NO DATA" };
    const age = Math.max(0, Math.floor((now - value.changed) / 1000));
    return {
      age,
      status:
        age >= 10
          ? "BAD"
          : age >= 3
            ? "STALE"
            : value.recovering
              ? "RECOVERING"
              : "GOOD",
    };
  };
}

export interface HistoryFrame {
  time: number;
  values: Record<string, number | boolean | null>;
  invalid: string[];
}
export function History({
  frames,
  pens,
  source,
  unit,
  markers = [],
  end,
}: {
  frames: HistoryFrame[];
  pens: string[];
  source: (key: string) => string;
  unit: (key: string) => string;
  markers?: number[];
  end?: number;
}) {
  const [duration, zoom] = useState(120);
  const [cursor, move] = useState<number>();
  const latest = end ?? frames.at(-1)?.time ?? 0;
  const start = Math.max(0, latest - duration);
  const visible = frames.filter(
    (frame) => frame.time >= start && frame.time <= latest,
  );
  const x = (time: number) =>
    (1000 * (time - start)) / Math.max(1, latest - start);
  const current =
    visible.find((frame) => frame.time === cursor) ?? visible.at(-1);
  return (
    <div className="panel">
      <div className="spread">
        <b>
          Simulation history · {start} – {latest} s
        </b>
        <div className="actions">
          {[30, 60, 120, 600, 1800].map((n) => (
            <button
              key={n}
              aria-pressed={duration === n}
              onClick={() => zoom(n)}
            >
              {n}s
            </button>
          ))}
        </div>
      </div>
      {pens.slice(0, 6).map((key) => {
        const read = (frame: HistoryFrame) =>
          frame.invalid.includes(source(key)) ? null : frame.values[key];
        const values = visible
          .map(read)
          .filter((value) => value != null)
          .map(Number);
        const min = Math.min(...values),
          max = Math.max(...values);
        let drawing = false,
          d = "",
          prior = 0;
        for (const frame of visible) {
          const raw = read(frame);
          if (raw == null) {
            drawing = false;
            continue;
          }
          const y =
            max === min ? 26 : 46 - (40 * (Number(raw) - min)) / (max - min);
          if (drawing && typeof raw === "boolean")
            d += "L" + x(frame.time) + " " + prior;
          d += (drawing ? "L" : "M") + x(frame.time) + " " + y;
          drawing = true;
          prior = y;
        }
        const value = current && read(current);
        return (
          <div className="lane" key={key}>
            <div>
              {key}
              <br />
              <b>
                {value == null
                  ? "—"
                  : typeof value === "boolean"
                    ? String(value)
                    : Number(value.toFixed(3))}{" "}
                {unit(key)}
              </b>
            </div>
            <svg
              viewBox="0 0 1000 52"
              preserveAspectRatio="none"
              aria-label={key}
            >
              {markers.map((t, i) => (
                <path
                  key={i}
                  d={"M" + x(t) + " 0v52"}
                  stroke="#ae302c"
                  strokeDasharray="3 3"
                />
              ))}
              <path
                d={d}
                stroke="#18618e"
                fill="none"
                strokeWidth="2"
                vectorEffect="non-scaling-stroke"
              />
              {current && (
                <path d={"M" + x(current.time) + " 0v52"} stroke="#526674" />
              )}
            </svg>
          </div>
        );
      })}
      <label>
        Cursor {current?.time} s · independent scales · gaps indicate
        unavailable evidence
        <input
          aria-label="History cursor"
          type="range"
          min={start}
          max={latest}
          value={current?.time ?? latest}
          onChange={(e) => move(+e.target.value)}
        />
      </label>
    </div>
  );
}
