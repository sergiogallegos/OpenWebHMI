import { useEffect, useMemo, useState } from "react";
import { GatewayClient } from "../gatewayClient";
import { Login } from "../modules/Login";
import { append, initial, tags, unavailable } from "./model";
import { Plant } from "./Plant";

export function GatewayPlant({ url }: { url: string }) {
  const [token, authorize] = useState<string | null>(null);
  const [status, setStatus] = useState("Connecting");
  const [sessionError, setSessionError] = useState<string>();
  const [state, update] = useState(() => initial(false, Date.now()));
  const client = useMemo(
    () => new GatewayClient({ url, tokenProvider: () => token }),
    [url, token],
  );
  useEffect(() => {
    if (!token) return;
    let values = { ...unavailable };
    let displayed = unavailable;
    const publish = (snapshot = { ...values }, gap = false) => {
      displayed = snapshot;
      const now = Date.now();
      update((previous) => append(previous, snapshot, now, gap));
    };
    const handles: (() => void)[] = [];
    const reset = () => {
      handles.splice(0).forEach((unsubscribe) => unsubscribe());
      values = { ...unavailable };
      if (tags.some(tag => displayed[tag] !== null)) publish(unavailable, true);
    };
    const off = client.onStateChange((connection) => {
      if (connection !== "connected") {
        reset();
        setStatus(connection === "connecting" ? "Connecting" : "Disconnected");
      }
    });
    const error = client.onError(({ code, message }) => {
      reset();
      if (code === "auth.required") {
        setSessionError(message);
        authorize(null);
        update(initial(false, Date.now()));
        setStatus("Connecting");
      } else setStatus("Gateway error");
    });
    client.openView("cooling-plant", "overview", () => {
      reset();
      setStatus(
        document.querySelector('meta[name="simulation"]') ||
          (import.meta.env.DEV &&
            new URLSearchParams(location.search).get("simulation") === "true")
          ? "OPC UA · Simulator"
          : "OPC UA · Viewer",
      );
      for (const tag of tags) {
        handles.push(
          client.subscribe("plant/" + tag, ({ quality, value }) => {
            const reading = value.value;
            values[tag] =
              quality === "good" &&
              typeof reading === "number" &&
              Number.isFinite(reading)
                ? reading
                : null;
            // Withdraw a lost reading immediately. Only the next scheduled
            // sample restores it, even if another tag changes quality first.
            if (displayed[tag] !== null && values[tag] === null && client.state === "connected")
              publish({ ...displayed, [tag]: null }, true);
          }),
        );
      }
    });
    client.connect();
    const clock = window.setInterval(publish, 1000);
    return () => {
      window.clearInterval(clock);
      off();
      error();
      client.disconnect();
    };
  }, [client, token]);
  if (!token)
    return (
      <Login client={client} initialUser="viewer" sessionError={sessionError} onAuthenticated={authorize} />
    );
  return (
    <Plant
      state={state}
      source={status}
      action={
        <button
          onClick={() => {
            client.logout();
            setSessionError(undefined);
            authorize(null);
            update(initial(false, Date.now()));
            setStatus("Connecting");
          }}
        >
          Sign out
        </button>
      }
    />
  );
}
