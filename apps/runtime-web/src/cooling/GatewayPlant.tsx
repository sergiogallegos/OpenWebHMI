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
    const publish = () =>
      update((previous) => append(previous, { ...values }, Date.now()));
    const handles: (() => void)[] = [];
    const reset = () => {
      handles.splice(0).forEach((unsubscribe) => unsubscribe());
      values = { ...unavailable };
      publish();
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
