import { useEffect, useMemo, useState } from "react";
import { GatewayClient } from "../gatewayClient";
import { Login } from "../modules/Login";
import { CartonCell } from "./CartonCell";
import { decode, tags, type Frame } from "./model";

export function GatewayCell({ url }: { url: string }) {
  const [session, login] = useState<{ token: string; name: string } | null>(
    null,
  );
  const [source, setSource] = useState("Connecting");
  const [sessionError, setSessionError] = useState<string>();
  const [frame, show] = useState<Frame | null>(null);
  const client = useMemo(
    () =>
      new GatewayClient({ url, tokenProvider: () => session?.token ?? null }),
    [url, session],
  );
  useEffect(() => {
    if (!session) return;
    const values: Partial<Frame> & { continuous?: number } = {};
    const handles: (() => void)[] = [];
    let stopMode: (() => void) | undefined;
    let lastHeartbeat: number | undefined;
    function releaseWords() {
      handles.splice(0).forEach((dispose) => dispose());
      stopMode?.();
      stopMode = undefined;
      lastHeartbeat = undefined;
      for (const key of [...tags, "continuous"] as const) delete values[key];
    }
    function reset(label: string) {
      releaseWords();
      show(null);
      setSource(label);
    }
    const off = client.onStateChange((state) => {
      if (state !== "connected")
        reset(state === "connecting" ? "Connecting" : "Disconnected");
    });
    const error = client.onError(({ code, message }) => {
      if (code === "auth.required") {
        reset("Connecting");
        setSessionError(message);
        login(null);
      } else reset("Gateway error");
    });
    const closeView = client.openView("packml-ads", "overview", () => {
      reset(
        document.querySelector('meta[name="simulation"]')
          ? "ADS · Simulator"
          : "TwinCAT ADS",
      );
      function subscribe(tag: keyof typeof values) {
        return client.subscribe("cell/" + tag, ({ quality, value }) => {
          const next =
            quality === "good" && value.type === "int"
              ? value.value
              : undefined;
          if (tag === "heartbeat") {
            // The first sample after a loss is only a baseline.
            if (next === undefined || values.heartbeat === undefined) lastHeartbeat = undefined;
            else if (next !== values.heartbeat) lastHeartbeat = performance.now();
          }
          if (tag === "signature" && values.signature !== next) {
            stopMode?.();
            stopMode = undefined;
            delete values.continuous;
            if (next === 51003) stopMode = subscribe("continuous");
          }
          values[tag] = next;
          if (next === undefined || (tag === "continuous" && next !== 0))
            show(null);
        });
      }
      for (const tag of tags) handles.push(subscribe(tag));
    });
    const timer = window.setInterval(() => {
      show(
        lastHeartbeat === undefined || performance.now() - lastHeartbeat > 3000
          ? null : decode({ ...values }),
      );
    }, 100);
    client.connect();
    return () => {
      window.clearInterval(timer);
      off();
      error();
      releaseWords();
      closeView();
      client.disconnect();
    };
  }, [client, session]);
  if (!session)
    return (
      <Login
        client={client}
        initialUser="viewer"
        sessionError={sessionError}
        onAuthenticated={(token, user) => login({ token, name: user.name })}
      />
    );
  return (
    <CartonCell
      frame={frame}
      source={source}
      user={session.name}
      logout={() => {
        client.logout();
        setSessionError(undefined);
        login(null);
        show(null);
        setSource("Connecting");
      }}
    />
  );
}
