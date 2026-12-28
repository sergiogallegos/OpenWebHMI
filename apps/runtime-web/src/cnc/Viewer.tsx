import { useEffect, useMemo, useState } from "react";
import { GatewayClient } from "../gatewayClient";
import { Login } from "../modules/Login";
import { decode, tags, type Frame } from "./motion";
import { Monitor } from "./Console";

interface ViewerProps {
  url: string;
}
export function Viewer({ url }: ViewerProps) {
  const [token, login] = useState<string | null>(null);
  const [sessionError, setSessionError] = useState<string>();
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
    const error = client.onError(({ code, message }) => {
      reset();
      if (code === "auth.required") {
        setSessionError(message);
        login(null);
      }
    });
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
      <Login client={client} initialUser="viewer" sessionError={sessionError} onAuthenticated={login} />
    );
  return (
    <Monitor frame={frame} source="OPC UA · Viewer">
      <button
        onClick={() => {
          client.logout();
          setSessionError(undefined);
          login(null);
          show(null);
        }}
      >
        Sign out
      </button>
    </Monitor>
  );
}
