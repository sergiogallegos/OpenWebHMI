import { createRoot } from "react-dom/client";
import { useEffect, useMemo, useState } from "react";
import { GatewayClient } from "../gatewayClient";
import { Login } from "../modules/Login";
import { decode, tags, type Frame } from "./motion";
import { Monitor, Preview } from "./Console";
import "./orbit.css";

interface ViewerProps {
  url: string;
}
function Viewer({ url }: ViewerProps) {
  const [token, login] = useState<string | null>(null);
  const [frame, show] = useState<Frame | null>(null);
  const client = useMemo(
    () => new GatewayClient({ url, tokenProvider: () => token }),
    [url, token],
  );
  useEffect(() => {
    if (!token) return;
    let values: Partial<Frame> = {};
    let last = -Infinity;
    const handles: (() => void)[] = [];
    function reset() {
      handles.splice(0).forEach((dispose) => dispose());
      values = {};
      last = -Infinity;
      show(null);
    }
    const off = client.onStateChange((state) => {
      if (state !== "connected") reset();
    });
    const error = client.onError(reset);
    client.openView("cnc-opcua", "overview", () => {
      reset();
      for (const tag of tags)
        handles.push(
          client.subscribe("mill/" + tag, ({ quality, value }) => {
            if (
              quality !== "good" ||
              typeof value.value !== "number" ||
              !Number.isFinite(value.value)
            ) {
              delete values[tag];
              show(null);
              return;
            }
            if (
              tag === "PhaseMs" &&
              values[tag] !== undefined &&
              values[tag] !== value.value
            )
              last = performance.now();
            values[tag] = value.value;
          }),
        );
    });
    client.connect();
    const timer = window.setInterval(
      () => show(decode(values, performance.now() - last)),
      100,
    );
    return () => {
      window.clearInterval(timer);
      off();
      error();
      client.disconnect();
    };
  }, [client, token]);
  if (!token)
    return (
      <Login client={client} initialUser="viewer" onAuthenticated={login} />
    );
  return (
    <Monitor frame={frame} source="OPC UA · Viewer">
      <button
        onClick={() => {
          client.logout();
          login(null);
          show(null);
        }}
      >
        Sign out
      </button>
    </Monitor>
  );
}

const connected =
  import.meta.env.MODE !== "offline" &&
  (!import.meta.env.DEV ||
    new URLSearchParams(location.search).get("source") === "gateway");
const url = import.meta.env.VITE_GATEWAY_URL ?? "ws://127.0.0.1:8080";
createRoot(document.getElementById("root")!).render(
  connected ? <Viewer url={url} /> : <Preview />,
);
