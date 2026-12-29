import { createRoot } from "react-dom/client";
import { useState, useEffect } from "react";
import type { View } from "@openwebhmi/protocol";
import type { BoundValue } from "@openwebhmi/component-library";
import view from "../../../../examples/projects/arroyo-link/views/overview.json";
import { Line, path, tags } from "./model";
import { ControlRoom } from "./ControlRoom";

function Preview() {
  const investigate = location.hash === "#investigate";
  const [line, replace] = useState(() => {
    const line = new Line(investigate ? 1 : 0);
    if (investigate) line.advance(25);
    return line;
  });
  const [paused, pause] = useState(investigate);
  const [speed, setSpeed] = useState(1);
  const [, render] = useState(0);
  const refresh = () => render((n) => n + 1);
  useEffect(() => {
    if (paused) return;
    let last = performance.now();
    const timer = setInterval(() => {
      const steps = Math.floor(((performance.now() - last) * speed) / 1000);
      if (!steps || line.values["Transfer.Phase"] === 3) return;
      line.advance(steps);
      last += (steps * 1000) / speed;
      refresh();
    }, 200);
    return () => clearInterval(timer);
  }, [line, speed, paused]);
  function start(index: number, t = 0) {
    const next = new Line(index);
    next.advance(t);
    replace(next);
    pause(t > 0);
  }
  const boundValues: Record<string, BoundValue> = {};
  for (const point of tags) {
    const raw = line.values[point.id];
    if (raw === null) continue;
    boundValues[path(point.symbol!)] = {
      ts: Number(line.values[point.source + ".Sequence"]) * 1000,
      quality: line.fresh(point.source) ? "good" : "bad",
      value:
        typeof raw === "boolean"
          ? { type: "bool", value: raw }
          : { type: point.datatype === "REAL" ? "real" : "int", value: raw },
    };
  }
  return (
    <ControlRoom
      key={line.run}
      view={view as View}
      projectId="arroyo-link"
      connected={line.connected}
      boundValues={boundValues}
      onWriteTag={() => {}}
      onSubscribeAlarms={() => () => {}}
      onReadHistory={async () => []}
      training={{ line, start, paused, pause, refresh, speed, setSpeed }}
    />
  );
}
createRoot(document.getElementById("root")!).render(<Preview />);
