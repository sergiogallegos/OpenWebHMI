import { createRoot } from "react-dom/client";
import { useState, useEffect, useMemo } from "react";
import type { View } from "@openwebhmi/protocol";
import view from "../../../../examples/projects/luma-batch/views/overview.json";
import spec from "../../../../examples/projects/luma-batch/Luma_Batch.json";
import { replay } from "./replay";
import { Batch } from "./Batch";

function Preview() {
  const [id, choose] = useState("B11");
  const [tick, seek] = useState(location.hash === "#investigate" ? 165 : 0);
  const [speed, rate] = useState(1);
  const [paused, pause] = useState(location.hash === "#investigate");
  const [run, reset] = useState(() => crypto.randomUUID());
  const normal = useMemo(() => replay("B00"), []);
  const source = useMemo(() => replay(id), [id]);
  useEffect(() => {
    if (paused) return;
    let last = performance.now();
    const timer = setInterval(() => {
      const steps = Math.floor(((performance.now() - last) * speed) / 1000);
      if (steps) {
        seek((t) => Math.min(t + steps, 210));
        last += (1000 * steps) / speed;
      }
    }, 200);
    return () => clearInterval(timer);
  }, [speed, paused, run]);
  const values = source.frames[tick];
  const boundValues = Object.fromEntries(
    spec.points.map((p) => {
      const value = values[p.id];
      return [
        "luma/" + p.id.replaceAll(".", "_"),
        {
          ts: tick * 1000,
          quality: "good" as const,
          value:
            typeof value === "string"
              ? { type: "string" as const, value }
              : typeof value === "boolean"
                ? { type: "bool" as const, value }
                : {
                    type:
                      p.type === "Double"
                        ? ("real" as const)
                        : ("int" as const),
                    value,
                  },
        },
      ];
    }),
  );
  return (
    <Batch
      view={view as View}
      projectId="luma-batch"
      connected
      boundValues={boundValues}
      onWriteTag={() => {}}
      onSubscribeAlarms={() => () => {}}
      onReadHistory={async () => []}
      training={{
        id,
        run,
        normal: normal.frames[tick],
        frames: source.frames.slice(0, tick + 1),
        record: source.record(tick),
        speed,
        rate,
        paused,
        pause,
        start: (scenario, t) => {
          choose(scenario);
          seek(t);
          reset(crypto.randomUUID());
          pause(true);
        },
        step: (n) => {
          pause(true);
          seek(Math.min(210, tick + n));
        },
      }}
    />
  );
}
createRoot(document.getElementById("root")!).render(<Preview />);
