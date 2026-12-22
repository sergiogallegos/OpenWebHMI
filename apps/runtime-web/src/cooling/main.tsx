import { createRoot } from "react-dom/client";
import { useEffect, useState } from "react";
import { Plant } from "./Plant";
import { GatewayPlant } from "./GatewayPlant";
import { append, initial, sample } from "./model";

function Preview() {
  const [start] = useState(Date.now);
  const [state, update] = useState(() => initial(true, start));
  const [incident, setIncident] = useState(false);
  useEffect(() => {
    function tick() {
      const now = Date.now();
      update((previous) =>
        append(previous, sample((now - start) / 1000, incident), now),
      );
    }
    tick();
    const clock = window.setInterval(tick, 1000);
    return () => window.clearInterval(clock);
  }, [incident, start]);
  return (
    <Plant
      demo
      state={state}
      source="Browser simulation"
      action={
        <button onClick={() => setIncident(!incident)}>
          {incident ? "Restore cooling" : "Simulate high supply"}
        </button>
      }
    />
  );
}

function App() {
  if (import.meta.env.MODE === "offline") return <Preview />;
  if (
    import.meta.env.DEV &&
    new URLSearchParams(location.search).get("source") !== "gateway"
  )
    return <Preview />;
  const url = import.meta.env.DEV
    ? import.meta.env.VITE_GATEWAY_URL
    : document.querySelector('meta[name="gateway"]')?.getAttribute("content");
  if (!url || !/^ws:\/\/127\.0\.0\.1:\d{1,5}$/.test(url))
    return (
      <p>Start the local runtime using DEPLOY.md to connect to the gateway.</p>
    );
  return <GatewayPlant url={url} />;
}
createRoot(document.getElementById("root")!).render(<App />);
