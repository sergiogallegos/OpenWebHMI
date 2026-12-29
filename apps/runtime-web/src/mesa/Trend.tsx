import { useState } from "react";
import { catalog, type Plant, type Sample as Reading } from "./model";

const colors = [
  "#126daa",
  "#9b5617",
  "#137864",
  "#7c49a0",
  "#b1375c",
  "#415563",
];
export function format(value: unknown) {
  if (typeof value === "number")
    return value.toLocaleString("en-US", { maximumFractionDigits: 2 });
  if (typeof value === "boolean") return value ? "Yes" : "No";
  return String(value ?? "—").replaceAll("_", " ");
}
export function clock(second: number) {
  return [Math.floor(second / 60), second % 60]
    .map((x) => String(x).padStart(2, "0"))
    .join(":");
}
interface Props {
  plant: Plant;
  pens: string[];
  seconds: number;
  end?: number;
  compare?: boolean;
  compact?: boolean;
}
export function Trend({
  plant,
  pens,
  seconds,
  end = plant.time,
  compare = false,
  compact = false,
}: Props) {
  const [cursor, move] = useState<number>();
  const requested = seconds;
  seconds = Math.max(1, Math.min(seconds, end));
  const start = end - seconds;
  const x = (time: number) => (1000 * (time - start)) / seconds;
  const at = cursor === undefined ? end : Math.round(start + seconds * cursor);
  const lines = pens.map((key, index) => {
    const history = plant.history[key];
    const point = catalog.get(key)!;
    const numeric = history
      .filter(
        (s) =>
          s.time >= start - (compare ? seconds : 0) &&
          s.time <= end &&
          s.quality === "Good",
      )
      .map((s) => Number(s.value));
    const low = Math.min(...numeric),
      high = Math.max(...numeric);
    const padding = Math.max((high - low) * 0.12, Math.abs(high) * 0.01, 0.1);
    const min = Number.isFinite(low) ? low - padding : 0,
      max = Number.isFinite(high) ? high + padding : 1;
    const y = (value: number) => 155 - (145 * (value - min)) / (max - min);
    function path(offset: number) {
      let drawing = false,
        result = "",
        last: Reading | undefined;
      for (const sample of history) {
        if (sample.time + offset > end) break;
        const pos = x(sample.time + offset);
        if (sample.quality !== "Good") {
          drawing = false;
          last = undefined;
          continue;
        }
        if (point.kind === "bool" && last)
          result += "L" + pos + " " + y(Number(last.value));
        result += (drawing ? "L" : "M") + pos + " " + y(Number(sample.value));
        drawing = true;
        last = sample;
      }
      if (last && point.kind === "bool")
        result += "L1000 " + y(Number(last.value));
      return result;
    }
    const sample = [...history].reverse().find((s) => s.time <= at);
    return {
      key,
      color: colors[index],
      path,
      unit: point.unit,
      reading: sample?.quality === "Good" ? format(sample.value) : "—",
      min,
      max,
    };
  });
  return (
    <div className="trend">
      <div className="legends">
        {lines.map((line) => (
          <div key={line.key}>
            <i style={{ background: line.color }} />
            {line.key}{" "}
            <b>
              {line.reading} {line.unit}
            </b>
            {!compact && (
              <small>
                {" "}
                Axis {format(line.min)} – {format(line.max)}
              </small>
            )}
          </div>
        ))}
      </div>
      <svg
        viewBox="0 0 1000 170"
        preserveAspectRatio="none"
        role="img"
        aria-label="Simulation history, gaps indicate degraded data"
        onPointerMove={(event) => {
          const box = event.currentTarget.getBoundingClientRect();
          move((event.clientX - box.left) / box.width);
        }}
        onPointerLeave={() => move(undefined)}
      >
        {[10, 46, 82, 118, 155].map((y) => (
          <path key={y} d={"M0 " + y + "H1000"} stroke="#d6dfe6" />
        ))}
        {plant.alarms
          .filter((a) => a.start >= start && a.start <= end)
          .map((a) => (
            <path
              key={a.label + a.start}
              d={"M" + x(a.start) + " 0v170"}
              stroke="#ae302c"
              strokeDasharray="4 5"
            />
          ))}
        {lines.map((line) => (
          <g key={line.key} stroke={line.color} strokeWidth="2.5" fill="none">
            <path d={line.path(0)} vectorEffect="non-scaling-stroke" />
            {compare && (
              <path
                d={line.path(seconds)}
                strokeDasharray="5 4"
                opacity=".55"
              />
            )}
          </g>
        ))}
        <path d={"M" + x(at) + " 0v170"} stroke="#394754" />
      </svg>
      <div className="between">
        <small>{end < requested ? "Collecting history" : clock(start)}</small>
        <b>{clock(at)}</b>
        <small>
          {clock(end)} · {seconds} s
        </small>
      </div>
      {!compact && (
        <input
          type="range"
          aria-label="Trend cursor"
          min="0"
          max={seconds}
          value={Math.round((cursor ?? 1) * seconds)}
          onChange={(e) => move(Number(e.target.value) / seconds)}
        />
      )}
    </div>
  );
}
