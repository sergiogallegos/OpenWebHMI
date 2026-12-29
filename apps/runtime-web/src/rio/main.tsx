import { createRoot } from "react-dom/client";
import { useEffect, useState } from "react";
import type { View } from "@openwebhmi/protocol";
import view from "../../../../examples/projects/rio-claro/views/overview.json";
import { Water, binding, remote } from "./model";
import { play } from "./replay";
import { Utility } from "./Utility";

function run(id: string, t: number) {
  const plant = new Water();
  play(plant, id, t + 1);
  return { plant, id };
}
function Preview() {
  const incident = location.hash === "#investigate";
  const [{ plant, id }, set] = useState(() => run("W11", incident ? 50 : 0));
  const [paused, pause] = useState(incident);
  const [speed, rate] = useState(1);
  const [, render] = useState(0);
  const update = () => render((value) => value + 1);
  useEffect(() => {
    if (paused) return;
    let last = performance.now();
    const timer = setInterval(() => {
      const steps = Math.floor(((performance.now() - last) * speed) / 1000);
      if (steps > 0 && plant.t < 180) {
        play(plant, id, steps);
        last += (steps * 1000) / speed;
        update();
      }
    }, 200);
    return () => clearInterval(timer);
  }, [plant, paused, speed, id]);
  const boundValues = Object.fromEntries(
    remote.map((p) => [
      binding(p.id),
      {
        ts: plant.receipt,
        quality: "good" as const,
        value: {
          type: "int" as const,
          value: Math.round(Number(plant.raw[p.id]) * p.divisor!),
        },
      },
    ]),
  );
  return (
    <Utility
      view={view as View}
      connected
      projectId="rio-claro"
      boundValues={boundValues}
      onWriteTag={() => {}}
      onSubscribeAlarms={() => () => {}}
      onReadHistory={async () => []}
      training={{
        plant,
        id,
        paused,
        pause,
        speed,
        rate,
        start: (scenario, t) => {
          set(run(scenario, t));
          pause(true);
        },
        step: (seconds) => {
          pause(true);
          play(plant, id, seconds);
          update();
        },
        update,
      }}
    />
  );
}
createRoot(document.getElementById("root")!).render(<Preview />);
