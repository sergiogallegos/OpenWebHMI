import {
  isWorkspaceSnapshot,
  type WorkspacePreviewRequest,
} from "@openwebhmi/protocol";
import { parseSnapshot, type Snapshot } from "./agentPreview";

const protocol = "owhmi.preview.v1";
const limit = 1024 * 1024;
const unavailable =
  "Workspace unavailable. Retrying automatically. If the helper restarted, reopen its workspace link.";

export interface WorkspaceSession {
  connect?: () => WebSocket;
}

/** Consume the launch fragment once, before React renders. A reload requires a fresh link. */
export function workspaceSession(
  location: Pick<Location, "href"> = window.location,
  history: Pick<History, "replaceState"> = window.history,
): WorkspaceSession | undefined {
  const url = new URL(location.href);
  if (!url.searchParams.has("workspace")) return;
  const token = url.hash.slice(1);
  history.replaceState(null, "", url.pathname + url.search);
  if (
    url.protocol !== "http:" ||
    url.hostname !== "127.0.0.1" ||
    url.username ||
    url.password ||
    url.pathname !== "/" ||
    !url.searchParams.has("preview") ||
    !/^[0-9a-f]{64}$/.test(token)
  )
    return {};
  const endpoint = "ws://" + url.host + "/workspace";
  return {
    connect: () => new WebSocket(endpoint, [protocol, "session." + token]),
  };
}

function readReply(data: unknown, base: string | null): Snapshot {
  if (typeof data !== "string") throw Error("Expected a text preview.");
  if (
    data.length > limit + 1024 ||
    new TextEncoder().encode(data).byteLength > limit + 1024
  )
    throw Error("Preview exceeds 1 MiB.");
  let reply: unknown;
  try {
    reply = JSON.parse(data);
  } catch {
    throw Error("Invalid workspace response.");
  }
  if (!isWorkspaceSnapshot(reply) || reply.base_revision !== base)
    throw Error("Workspace response does not match the requested revision.");
  const preview = reply.preview;
  if (
    preview &&
    typeof preview === "object" &&
    "ok" in preview &&
    !preview.ok
  ) {
    throw Error(
      "message" in preview &&
        typeof preview.message === "string" &&
        preview.message
        ? preview.message.slice(0, 512)
        : "Project validation failed.",
    );
  }
  const source = JSON.stringify(preview);
  if (new TextEncoder().encode(source).byteLength > limit)
    throw Error("Preview exceeds 1 MiB.");
  const snapshot = parseSnapshot(source);
  if (!snapshot.revision) throw Error("Missing workspace revision.");
  return snapshot;
}

/** Keep at most one request active. A reply consumes its socket even when validation fails. */
export function watchWorkspace(
  connect: () => WebSocket,
  revision: () => string | null,
  receive: (snapshot: Snapshot) => void,
  report: (message: string) => void,
) {
  let active = true;
  let cancel: (() => void) | undefined;
  function check() {
    if (!active || cancel) return;
    const base = revision();
    let socket: WebSocket;
    try {
      socket = connect();
    } catch {
      report(unavailable);
      return;
    }
    const timeout = window.setTimeout(lost, 15000);
    function finish() {
      if (cancel !== finish) return false;
      cancel = undefined;
      window.clearTimeout(timeout);
      socket.onclose = socket.onopen = socket.onerror = socket.onmessage = null;
      socket.close();
      return true;
    }
    function lost() {
      if (finish()) report(unavailable);
    }
    cancel = finish;
    socket.onerror = socket.onclose = lost;
    socket.onopen = () => {
      if (cancel !== finish) return;
      if (socket.protocol !== protocol) return lost();
      const request: WorkspacePreviewRequest = {
        kind: "workspace.preview",
        base_revision: base,
      };
      try {
        socket.send(JSON.stringify(request));
      } catch {
        lost();
      }
    };
    socket.onmessage = (event: MessageEvent<unknown>) => {
      if (!finish() || base !== revision()) return;
      try {
        const snapshot = readReply(event.data, base);
        if (snapshot.revision !== base) receive(snapshot);
        report("");
      } catch (reason) {
        report(
          reason instanceof Error
            ? reason.message
            : "Invalid workspace preview.",
        );
      }
    };
  }
  // StrictMode runs and cleans up its first effect before opening a connection.
  void Promise.resolve().then(check);
  const timer = window.setInterval(check, 1500);
  window.addEventListener("focus", check);
  return {
    check,
    stop() {
      active = false;
      window.clearInterval(timer);
      window.removeEventListener("focus", check);
      cancel?.();
    },
  };
}
