import { useLayoutEffect, useMemo, useRef, useState } from "react";
import {
  collectTagPaths,
  type BoundValue,
} from "@openwebhmi/component-library";
import {
  isServerMessage,
  type ClientMessage,
  type View,
} from "@openwebhmi/protocol";

const limit = 64;
const staleAfter = 10_000;
type Status = "idle" | "connecting" | "live" | "error" | "disconnected";
type Samples = Record<string, BoundValue>;

function visiblePaths(view: View, page: number) {
  const root = view.root;
  if (root.kind !== "MachineLayout") return collectTagPaths(view);
  // Generated machines have a persistent command bar followed by the page slots.
  const children = root.children.filter(
    (_, index) => index === 0 || index === page + 1,
  );
  return collectTagPaths({ ...view, root: { ...root, children } });
}

function previewUrl(input: string) {
  const url = new URL(input);
  const loopback = ["127.0.0.1", "[::1]", "localhost"].includes(url.hostname);
  if (
    (url.protocol !== "wss:" && !(loopback && url.protocol === "ws:")) ||
    url.pathname !== "/" ||
    url.username ||
    url.password ||
    url.search ||
    url.hash
  )
    throw Error(
      "Use a wss:// gateway or a local ws:// address without credentials, paths or queries.",
    );
  return url.origin + "/preview";
}

function invalidate(samples: Samples, now?: number): Samples {
  const expired = Object.entries(samples).filter(
    ([, sample]) =>
      now === undefined ||
      (sample.quality === "good" &&
        (now - sample.ts >= staleAfter || sample.ts > now + staleAfter)),
  );
  if (!expired.length) return samples;
  const next = { ...samples };
  for (const [path, sample] of expired)
    next[path] = { ...sample, quality: "stale" };
  return next;
}

type InspectionFrame = Extract<
  ClientMessage,
  { kind: "auth.login" | "tag.subscribe" | "tag.unsubscribe" }
>;
function send(socket: WebSocket, frame: InspectionFrame) {
  socket.send(JSON.stringify(frame));
}

export function useLiveInspection(view: View) {
  const [selection, setSelection] = useState({ view, index: 0 });
  const active = selection.view === view ? selection.index : 0;
  const paths = useMemo(() => visiblePaths(view, active), [view, active]);
  const [status, setStatus] = useState<Status>("idle");
  const [source, setSource] = useState("");
  const [error, setError] = useState("");
  const [boundValues, setSamples] = useState<Samples>({});
  const session = useRef<WebSocket | null>(null);
  const subscribed = useRef(new Set<string>());

  function close() {
    const socket = session.current;
    session.current = null;
    subscribed.current.clear();
    if (socket) {
      socket.onopen = socket.onmessage = socket.onerror = socket.onclose = null;
      socket.close();
    }
  }

  function disconnect(reason = "") {
    close();
    setStatus(reason ? "error" : "disconnected");
    setError(reason);
    setSamples((samples) => invalidate(samples));
  }

  useLayoutEffect(() => close, []);
  useLayoutEffect(() => {
    if (paths.length > limit) {
      disconnect(
        "This page exceeds the 64 binding limit. Select a smaller page and reconnect.",
      );
      return;
    }
    const socket = session.current;
    if (!socket || status !== "live") return;
    const next = new Set(paths);
    const removed = [...subscribed.current].filter((path) => !next.has(path));
    const added = paths.filter((path) => !subscribed.current.has(path));
    subscribed.current = next;
    if (removed.length) {
      send(socket, { kind: "tag.unsubscribe", paths: removed });
      setSamples((samples) =>
        Object.fromEntries(
          Object.entries(samples).filter(([path]) => next.has(path)),
        ),
      );
    }
    if (added.length) send(socket, { kind: "tag.subscribe", paths: added });
  }, [paths, status]);

  useLayoutEffect(() => {
    if (status === "connecting") {
      const deadline = window.setTimeout(
        () =>
          disconnect(
            "Preview login timed out. Check the gateway and sign in again.",
          ),
        15_000,
      );
      return () => window.clearTimeout(deadline);
    }
    if (status !== "live") return;
    const timer = window.setInterval(() => {
      const now = Date.now();
      setSamples((samples) => invalidate(samples, now));
    }, 1000);
    return () => window.clearInterval(timer);
  }, [status]);

  function connect(input: string, username: string, password: string) {
    close();
    setSource("");
    setSamples({});
    setError("");
    if (paths.length > limit)
      return disconnect("This page exceeds the 64 binding limit.");
    let socket: WebSocket;
    try {
      const url = previewUrl(input);
      socket = new WebSocket(url);
      setSource(url);
    } catch {
      disconnect(
        "Use wss:// or a local ws:// gateway without credentials, paths or queries.",
      );
      return;
    }
    session.current = socket;
    setStatus("connecting");
    socket.onopen = () => {
      socket.onopen = null;
      send(socket, { kind: "auth.login", username, password });
    };
    socket.onclose = () => disconnect();
    socket.onerror = () =>
      disconnect(
        "Cannot reach the preview gateway. Check the address and workspace permissions.",
      );
    let authenticated = false;
    socket.onmessage = ({ data }) => {
      if (session.current !== socket) return;
      let message: unknown;
      try {
        message = JSON.parse(data);
      } catch {
        return disconnect("Invalid gateway response.");
      }
      if (!isServerMessage(message))
        return disconnect("Invalid gateway response.");
      if (message.kind === "error")
        return disconnect("Gateway refused inspection: " + message.code);
      if (!authenticated) {
        // An older gateway can treat /preview as an ordinary, write-capable session.
        if (
          message.kind !== "auth.result" ||
          message.error ||
          !message.user_id ||
          message.session_token !== null
        )
          return disconnect(
            "Read-only login failed. Check credentials and gateway support.",
          );
        if (message.roles.includes("DraftAuthor"))
          return disconnect("DraftAuthor cannot inspect live tags. Sign in with a Viewer account.");
        authenticated = true;
        setStatus("live");
        return;
      }
      if (
        message.kind !== "tag.update" ||
        !subscribed.current.has(message.path)
      )
        return;
      const { path, value, quality, ts } = message;
      const now = Date.now();
      setSamples((samples) =>
        invalidate({ ...samples, [path]: { value, quality, ts } }, now),
      );
    };
  }
  return {
    paths,
    status,
    error,
    source,
    boundValues,
    connect,
    disconnect: () => disconnect(),
    selectPage: (index: number) => setSelection({ view, index }),
  };
}
