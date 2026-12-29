import { Batch } from "./luma/Batch";
import { Utility } from "./rio/Utility";
import { ControlRoom } from "./arroyo/ControlRoom";
import { Reports } from "@openwebhmi/component-library";
import {
  projectPalettes,
  type MachineAction,
  type SessionIdentity,
} from "@openwebhmi/component-library";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  DEFAULT_THEME,
  applyTheme,
  themeToCss,
  type Theme,
} from "@openwebhmi/protocol";
import { collectTagPaths, ViewRenderer } from "./ViewRenderer";
import { assemblyFrame } from "./cell/assemblyFrame";
import { GatewayClient, type ConnectionState } from "./gatewayClient";
import { draftOnlyMessage, Login } from "./modules/Login";
import { LegalSource } from "./modules/LegalSource";
import { useTagBindings } from "./useTagBindings";
import { useViewSubscription } from "./useViewSubscription";

const params = new URLSearchParams(window.location.search);
const cellMonitor =
  import.meta.env.DEV &&
  params.get("cellMonitor") === "1" &&
  ["localhost", "127.0.0.1", "[::1]"].includes(location.hostname);
interface AppProps {
  portable?: boolean;
}

export function App({ portable = false }: AppProps) {
  // Remount the subscriptions and cached tag values when the operator changes.
  const [generation, setGeneration] = useState(0);
  const [sessionError, setSessionError] = useState<string>();
  const reset = useCallback((reason?: string) => {
    setSessionError(reason);
    removeRuntimeTheme();
    setGeneration((current) => current + 1);
  }, []);
  useEffect(() => {
    if (portable) return;
    const sync = (event: StorageEvent) => {
      if (event.key === "openwebhmi.sessionToken" || event.key === null) reset();
    };
    window.addEventListener("storage", sync);
    return () => window.removeEventListener("storage", sync);
  }, [reset, portable]);
  return <>
    {portable && (
      <aside style={styles.simulation}>
        <strong style={{ textTransform: "uppercase", letterSpacing: "0.08em" }}>Local simulation</strong>
        <span>Loopback gateway · No PLC</span>
        <a href="./cell/index.html" target="_blank" rel="noreferrer" style={{ color: "#a9edff" }}>
          Open Automated Cell 1 (browser only) ↗
        </a>
      </aside>
    )}
    <RuntimeSession key={generation} reset={reset} portable={portable} sessionError={sessionError} />
  </>;
}

// Display only. Command grants come from the current gateway connection.
function restoredIdentity(): SessionIdentity | undefined {
  try {
    const identity = JSON.parse(localStorage.getItem("openwebhmi.identity") ?? "null");
    if (
      typeof identity?.name === "string" &&
      Array.isArray(identity.roles) &&
      identity.roles.every((role: unknown) => typeof role === "string")
    ) {
      return { name: identity.name, roles: identity.roles };
    }
  } catch {
    return undefined;
  }
}

interface RuntimeSessionProps {
  reset(reason?: string): void;
  sessionError?: string;
  portable: boolean;
}

function RuntimeSession({ reset, portable, sessionError }: RuntimeSessionProps) {
  const PROJECT_ID = portable ? "portable-demo"
    : params.get("project") ?? import.meta.env.VITE_PROJECT_ID ?? "phase1-demo";
  const trainingKit = ["mesa-compute", "arroyo-link", "rio-claro", "luma-batch"].includes(PROJECT_ID);
  const INITIAL_VIEW = portable ? "home"
    : params.get("view") ?? import.meta.env.VITE_INITIAL_VIEW ?? "home";
  // Browsers differ on whether local files share storage or can access it at all.
  const portableToken = useRef<string | null>(null);
  const [operatorSession, setOperatorSession] = useState(() => portable ? undefined : restoredIdentity());
  const draftOnly = operatorSession?.roles.includes("DraftAuthor");
  const [sessionToken, setSessionToken] = useState(() =>
    portable ? null : window.localStorage.getItem("openwebhmi.sessionToken"),
  );
  const clientRef = useRef<GatewayClient | null>(null);
  if (clientRef.current === null) {
    const localGateway = PROJECT_ID === "cell1-station" || trainingKit
      ? document.head.querySelector<HTMLMetaElement>('meta[name="gateway"]')?.content
      : undefined;
    const port = localGateway?.match(/^ws:\/\/127\.0\.0\.1:(\d{1,5})$/)?.[1];
    clientRef.current = new GatewayClient({
      url: portable ? "ws://127.0.0.1:8080"
        : localGateway && port && Number(port) > 0 && Number(port) <= 65535
        ? localGateway
        : import.meta.env.VITE_GATEWAY_URL ?? "ws://localhost:8080",
      tokenProvider: () => portable ? portableToken.current
        : window.localStorage.getItem("openwebhmi.sessionToken"),
    });
  }
  const client = clientRef.current;
  const [connectionState, setConnectionState] =
    useState<ConnectionState>("connecting");
  const [operatorError, setOperatorError] = useState<string>();
  const [packId, setPackId] = useState<string | null>(null);
  const [projectTheme, setProjectTheme] = useState<string>();
  const endSession = useCallback((reason?: string) => {
    try {
      if (reason === undefined) client.logout();
    } finally {
      if (portable) {
        portableToken.current = null;
      } else if (window.localStorage.getItem("openwebhmi.sessionToken") === sessionToken) {
        window.localStorage.removeItem("openwebhmi.identity");
        window.localStorage.removeItem("openwebhmi.sessionToken");
      }
      reset(reason);
    }
  }, [client, reset, portable, sessionToken]);
  const logout = useCallback(() => endSession(), [endSession]);

  useEffect(() => {
    if (!sessionToken || draftOnly) {
      return;
    }
    const offState = client.onStateChange(setConnectionState);
    const offError = client.onError((error) => {
      if (error.code === "auth.required") {
        endSession(error.message);
      } else if (error.code === "auth.forbidden" || error.code.startsWith("tag.write.") ||
        (error.code.startsWith("alarm.") && error.code !== "alarm.resync_required")) {
        setOperatorError(error.message);
      }
    });
    client.connect();
    return () => {
      offState();
      offError();
      client.disconnect();
    };
  }, [client, draftOnly, endSession, sessionToken]);

  useEffect(() => {
    if (!sessionToken || connectionState !== "connected") {
      return;
    }
    let cancelled = false;
    client
      .readTheme(PROJECT_ID)
      .then((theme) => {
        if (!cancelled) {
          applyRuntimeTheme(theme, PROJECT_ID);
          setProjectTheme(document.documentElement.dataset.projectTheme);
          setPackId(theme?.pack ?? null);
        }
      })
      .catch(() => {
        if (!cancelled) {
          removeRuntimeTheme();
          setProjectTheme(undefined);
          setPackId(null);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [client, connectionState, sessionToken]);

  const [machineActions, setMachineActions] = useState<
    ReadonlyMap<string, MachineAction>
  >(new Map());
  useEffect(
    () => client.onMachineActions(PROJECT_ID, INITIAL_VIEW, setMachineActions),
    [client],
  );

  const { view, version, error } = useViewSubscription(
    client,
    PROJECT_ID,
    INITIAL_VIEW,
  );
  const tagPaths = useMemo(() => (view ? collectTagPaths(view) : []), [view]);
  const { boundValues, writeTag } = useTagBindings(client, tagPaths);
  const subscribeAlarms = useCallback(
    (
      options: Parameters<GatewayClient["subscribeAlarms"]>[0],
      callback: Parameters<GatewayClient["subscribeAlarms"]>[1],
    ) => client.subscribeAlarms(options, callback),
    [client],
  );
  const ackAlarm = useCallback(
    (alarmId: string, occurrenceId: string, note?: string | null) =>
      client.ackAlarm(alarmId, occurrenceId, note),
    [client],
  );
  const readHistory = useCallback(
    (options: Parameters<GatewayClient["readHistory"]>[0]) =>
      client.readHistory(options),
    [client],
  );

  if (!sessionToken) {
    return (
      <>
        {cellMonitor && (
          <a href="/automated-cell-1.html?screen=configuration">
            Return to simulation
          </a>
        )}
        <Login
          client={client}
          sessionError={sessionError}
          portable={portable}
          initialUser={PROJECT_ID === "cell1-station" ? "viewer" : undefined}
          onAuthenticated={(token, identity) => {
            setOperatorSession(identity);
            if (portable) {
              portableToken.current = token;
            } else {
              window.localStorage.setItem("openwebhmi.identity", JSON.stringify(identity));
              window.localStorage.setItem("openwebhmi.sessionToken", token);
            }
            setSessionToken(token);
          }}
        />
        <LegalSource />
      </>
    );
  }

  if (draftOnly) {
    return <main style={styles.page}>
      <p role="alert">{draftOnlyMessage}</p>
      <button type="button" onClick={logout}>Log out</button>
    </main>;
  }

  const station = !error && !cellMonitor && view?.root.kind === "MachineLayout" &&
    (!projectTheme || projectTheme === "OpenWebHMI");
  const assemblyProtocol = PROJECT_ID === "cell1-modbus" ? "Modbus TCP"
    : PROJECT_ID === "cell1-opcua" ? "OPC UA"
    : PROJECT_ID === "cell1" || PROJECT_ID === "cell1-station" ? "EtherNet/IP" : undefined;
  const ProjectRenderer = view?.root.kind !== "Tabs" ? ViewRenderer
    : PROJECT_ID === "rio-claro" ? Utility
    : PROJECT_ID === "arroyo-link" ? ControlRoom
    : PROJECT_ID === "luma-batch" ? Batch
    : ViewRenderer;
  const monitorOnly = trainingKit || portable || cellMonitor || (INITIAL_VIEW === "machine" &&
    (assemblyProtocol === "OPC UA" || assemblyProtocol === "Modbus TCP"));
  const machineFrame = station && assemblyProtocol && INITIAL_VIEW === "machine"
    && tagPaths.includes("cell/operation") && tagPaths.includes("cell/heartbeat")
    ? assemblyFrame(boundValues, connectionState === "connected", operatorSession, logout, machineActions, assemblyProtocol, PROJECT_ID)
    : undefined;
  return (
    <main style={styles.page}>
      {!station && <header style={styles.header}>
        <div>
          <h1 style={styles.title}>{view?.title ?? INITIAL_VIEW}</h1>
          <div style={styles.meta}>
            {PROJECT_ID}
            {version === null ? "" : ` · v${version}`}
          </div>
        </div>
        {cellMonitor && (
          <a href="/automated-cell-1.html?screen=configuration">
            Return to simulation
          </a>
        )}
        <div style={styles.account}>
          {!portable && connectionState === "connected" && <Reports client={client.reports} project={PROJECT_ID} />}
          <ConnectionBadge state={connectionState} />
          {operatorSession && (
            <span>{operatorSession.name} · {operatorSession.roles.join(", ")}</span>
          )}
          <button type="button" style={styles.logout} onClick={logout}>
            Log out
          </button>
        </div>
      </header>}

      {connectionState === "reconnecting" || connectionState === "closed" ? (
        <div role="status" style={styles.banner}>
          Gateway disconnected. Showing the last loaded view.
        </div>
      ) : null}

      {operatorError && (
        <div role="alert" style={styles.banner}>
          {operatorError} <button type="button" onClick={() => setOperatorError(undefined)}>Dismiss</button>
        </div>
      )}

      {error ? (
        <section role="alert" style={styles.error}>
          {error}
        </section>
      ) : view ? (
        <ProjectRenderer
          projectTheme={projectTheme}
          onLogout={station ? logout : undefined}
          machineFrame={machineFrame}
          view={view}
          connected={connectionState === "connected"}
          operatorSession={operatorSession}
          machineActions={monitorOnly ? undefined : machineActions}
          projectId={PROJECT_ID}
          boundValues={boundValues}
          onWriteTag={monitorOnly ? () => {} : writeTag}
          onSubscribeAlarms={subscribeAlarms}
          onAckAlarm={monitorOnly ? undefined : ackAlarm}
          onReadHistory={readHistory}
          packId={packId}
        />
      ) : (
        <section role="status" style={styles.loading}>
          {connectionState === "connecting"
            ? "Connecting..."
            : "Loading view..."}
        </section>
      )}
      <LegalSource />
    </main>
  );
}

const lightDemoProjects = new Set([
  "portable-demo", "phase1-demo", "material-demo", "automated-cell-1", "cooling-plant", "mesa-compute", "arroyo-link", "rio-claro", "luma-batch",
  "cell1", "cell1-station", "cell1-modbus", "cell1-opcua",
]);

export function applyRuntimeTheme(theme: Theme | null, projectId = "") {
  if (!theme) {
    removeRuntimeTheme();
    return;
  }
  let style = document.getElementById(
    "openwebhmi-project-theme",
  ) as HTMLStyleElement | null;
  if (!style) {
    style = document.createElement("style");
    style.id = "openwebhmi-project-theme";
    document.head.prepend(style);
  }
  // Older offline packages pin their theme bytes in the project revision.
  const css = themeToCss(theme);
  const preset = Object.entries(projectPalettes).find(
    ([, candidate]) => !candidate.presentation && themeToCss(candidate) === css,
  );
  document.documentElement.dataset.projectTheme =
    theme.presentation === "process" ? "Process" : preset?.[0] ?? "active";
  style.textContent = css;
  if (lightDemoProjects.has(projectId)) {
    applyTheme({ ...theme, mode: "light" });
    return;
  }
  const storedMode = window.localStorage?.getItem("openwebhmi.themeMode");
  const mode =
    storedMode === "dark" || storedMode === "light" ? storedMode : theme.mode;
  applyTheme({ ...theme, mode });
}

export function removeRuntimeTheme() {
  document.getElementById("openwebhmi-project-theme")?.remove();
  delete document.documentElement.dataset.projectTheme;
  applyTheme(DEFAULT_THEME);
}

function ConnectionBadge({ state }: { state: ConnectionState }) {
  const connected = state === "connected";
  return (
    <div
      aria-label="Gateway connection state"
      style={{
        ...styles.badge,
        background: connected ? "#ecfdf3" : "#fff7ed",
        borderColor: connected ? "#86efac" : "#fdba74",
        color: connected ? "#166534" : "#9a3412",
      }}
    >
      {stateLabel(state)}
    </div>
  );
}

function stateLabel(state: ConnectionState): string {
  switch (state) {
    case "connected":
      return "Connected";
    case "reconnecting":
      return "Reconnecting";
    case "closed":
      return "Closed";
    default:
      return "Connecting";
  }
}

const fontFamily =
  'Inter, ui-sans-serif, system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif';

const styles = {
  simulation: {
    display: "flex",
    flexWrap: "wrap" as const,
    alignItems: "center",
    justifyContent: "space-between",
    padding: "14px 24px",
    gap: "8px 20px",
    background: "#10364a",
    color: "#f0f8ff",
    fontSize: 14,
    fontFamily,
  },
  page: {
    minHeight: "100vh",
    boxSizing: "border-box" as const,
    padding: 24,
    background: "var(--background, #f4f6f8)",
    color: "var(--text-primary, #1f2933)",
    fontFamily: `var(--font-family, ${fontFamily})`,
  },
  header: {
    display: "flex",
    flexWrap: "wrap" as const,
    alignItems: "center",
    justifyContent: "space-between",
    gap: 16,
    marginBottom: 16,
  },
  account: {
    display: "flex",
    alignItems: "center",
    flexWrap: "wrap" as const,
    gap: 12,
    fontSize: 14,
  },
  logout: {
    background: "transparent",
    color: "inherit",
    border: "1px solid currentColor",
    borderRadius: 6,
    padding: "9px 16px",
    cursor: "pointer",
  },
  title: {
    margin: 0,
    fontSize: 24,
    fontWeight: 700,
  },
  meta: {
    marginTop: 4,
    color: "var(--text-secondary, #52606d)",
    fontSize: 13,
  },
  badge: {
    minWidth: 116,
    boxSizing: "border-box" as const,
    padding: "6px 10px",
    border: "1px solid",
    borderRadius: 6,
    textAlign: "center" as const,
    fontSize: 13,
    fontWeight: 600,
  },
  banner: {
    marginBottom: 16,
    padding: "10px 12px",
    border: "1px solid #fdba74",
    borderRadius: 6,
    background: "#fff7ed",
    color: "#9a3412",
    fontSize: 14,
  },
  loading: {
    padding: 24,
    border: "1px solid #d9e2ec",
    borderRadius: 8,
    background: "#ffffff",
    color: "var(--text-secondary, #52606d)",
  },
  error: {
    padding: 24,
    border: "1px solid #fca5a5",
    borderRadius: 8,
    background: "#fef2f2",
    color: "#991b1b",
  },
};
