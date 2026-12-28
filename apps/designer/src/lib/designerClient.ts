import { ReportRequests } from "@openwebhmi/component-library";
import {
  isServerMessage,
  type RevisionAction,
  type RevisionState,
  type ArtifactRef,
  type ChangeAction,
  type ClientMessage,
  type ServerMessage,
  type TagValue,
  type Theme,
  type View,
  type AuthUser,
} from "@openwebhmi/protocol";

/** Driver config shape consumed by the designer project tree. */
export type DesignerDriver = {
  id: string;
  type: string;
  config?: unknown;
};

/** Tag config shape consumed by the designer tag browser. */
export type DesignerTag = {
  path: string;
  driver: string;
  address: string;
};

export type DesignerAlarmCondition =
  | { kind: "high_limit"; threshold: number }
  | { kind: "low_limit"; threshold: number }
  | { kind: "equals"; value: TagValue["value"] }
  | { kind: "deviation"; setpoint: number; tolerance: number }
  | { kind: "digital"; active_when: boolean };

export type DesignerAlarm = {
  id: string;
  label: string;
  priority: number;
  tag_path: string;
  condition: DesignerAlarmCondition;
  message: string;
  enabled: boolean;
  require_ack: boolean;
};

export type DesignerScriptTrigger =
  | { kind: "on_tag_change"; path: string }
  | {
      kind: "scheduled_job";
      schema_version: 1;
      identity: string;
      every_seconds: number;
      reads: string[];
      missed?: "skip" | "run_once";
      retry?: { max_retries: number; delay_seconds: number };
    }
  | { kind: "on_timer"; every_ms: number }
  | { kind: "on_alarm"; alarm_id: string }
  | { kind: "on_button_click"; component_id: string };

export type DesignerScript = {
  id: string;
  path: string;
  enabled: boolean;
  triggers: DesignerScriptTrigger[];
  handler_timeout_ms?: number | null;
};

export type DesignerScriptEvent = Extract<ServerMessage, { kind: "script.event" }>;

/** Project snapshot loaded from the gateway. */
export type DesignerProject = {
  id: string;
  schema_version: number;
  name: string;
  version: number;
  drivers: DesignerDriver[];
  tags: DesignerTag[];
  alarms: DesignerAlarm[];
  theme?: Theme | null;
  scripts: DesignerScript[];
  views: View[];
};

/** Project change notification routed from the gateway. */
export type DesignerProjectChange = {
  project_id: string;
  version: number;
  artifact: ArtifactRef;
  action: ChangeAction;
};

type WebSocketCtor = new (url: string) => WebSocket;
type ProjectChangeCallback = (change: DesignerProjectChange) => void;
type ScriptEventCallback = (event: DesignerScriptEvent) => void;
export type DesignerConnectionState =
  "connecting" | "connected" | "disconnected" | "authentication-required";

type RequestFor<Kind extends string, Result> = {
  kind: Kind;
  requestId?: string;
  resolve: (result: Result) => void;
  reject: (error: Error) => void;
};

type PendingRequest =
  | RequestFor<"load", DesignerProject>
  | RequestFor<"save", number>
  | RequestFor<"read", unknown>
  | RequestFor<"users", AuthUser[]>;

/** Gateway client used by the form-based designer. */
export class DesignerClient {
  readonly reports = new ReportRequests((message) => this.send(message));
  private connection?: {
    socket: WebSocket;
    ready: Promise<void>;
    close: (error: Error, expired?: boolean) => void;
  };
  private actor?: { id: string; username: string; roles: string[] };
  private state: DesignerConnectionState = "disconnected";
  private readonly transitions: DesignerConnectionState[] = [];
  private readonly listeners = new Set<(state: DesignerConnectionState) => void>();
  private readonly projectChangeCallbacks = new Map<string, Set<ProjectChangeCallback>>();
  private readonly scriptEventCallbacks = new Map<string, Set<ScriptEventCallback>>();
  private readonly pending: PendingRequest[] = [];
  private readonly revisions = new Map<
    string,
    {
      projectId: string;
      action: RevisionAction;
      resolve: (state: RevisionState) => void;
      reject: (error: Error) => void;
    }
  >();
  private take<Kind extends PendingRequest["kind"]>(kind: Kind, requestId?: string) {
    const index = this.pending.findIndex(
      (item) => item.kind === kind && item.requestId === requestId,
    );
    if (index < 0) return undefined;
    return this.pending.splice(index, 1)[0] as Extract<PendingRequest, { kind: Kind }>;
  }

  constructor(
    private readonly url: string,
    private token: string | null = null,
    private readonly webSocketImpl: WebSocketCtor = WebSocket,
  ) {}

  /** Report the current state immediately, then all transport transitions. */
  onConnectionChange(callback: (state: DesignerConnectionState) => void): () => void {
    this.listeners.add(callback);
    callback(this.state);
    return () => this.listeners.delete(callback);
  }

  private setState(state: DesignerConnectionState) {
    // A listener may reconnect immediately. Finish delivering the disconnect
    // to every observer before announcing the next transport.
    if (this.transitions.push(state) > 1) return;
    try {
      for (const next of this.transitions) {
        this.state = next;
        for (const callback of this.listeners) callback(next);
      }
    } finally {
      this.transitions.length = 0;
    }
  }

  /** Open a single connection, restoring subscriptions only. */
  connect(): Promise<void> {
    if (this.state === "authentication-required" && !this.token)
      return Promise.reject(new Error("Sign in again to resume this session."));
    if (this.connection && this.connection.socket.readyState >= WebSocket.CLOSING) {
      this.disconnect();
    }
    if (this.connection) return this.connection.ready;
    let socket: WebSocket;
    try {
      socket = new this.webSocketImpl(withToken(this.url, this.token));
    } catch (reason) {
      return Promise.reject(reason);
    }
    let close!: (error: Error, expired?: boolean) => void;
    const ready = new Promise<void>((resolve, reject) => {
      close = (error, expired = false) => {
        if (this.connection?.socket !== socket) return;
        // A disconnect listener can immediately open another socket. Detach this
        // one and settle its work first so late frames cannot affect the retry.
        this.connection = undefined;
        reject(error);
        this.rejectPending(error);
        if (socket.readyState < WebSocket.CLOSING) socket.close();
        if (expired) this.token = null;
        this.setState(expired ? "authentication-required" : "disconnected");
      };
      socket.onerror = () => close(new Error("gateway connection failed"));
      socket.onclose = (event) =>
        close(new Error("gateway connection closed"), event?.code === 1008);
      socket.onmessage = (event) => {
        if (this.connection?.socket === socket && this.state === "connected")
          this.handleMessage(event.data);
      };
      socket.onopen = () => {
        if (this.connection?.socket !== socket) return;
        try {
          for (const project_id of this.projectChangeCallbacks.keys())
            this.send({ kind: "project.subscribe", project_id });
          for (const project_id of this.scriptEventCallbacks.keys())
            this.send({ kind: "script.subscribe", project_id });
        } catch (reason) {
          close(reason instanceof Error ? reason : new Error(String(reason)));
          return;
        }
        resolve();
        this.setState("connected");
      };
    });
    this.connection = { socket, ready, close };
    this.setState("connecting");
    return ready;
  }

  /** Retry a lost connection with the existing session token. */
  reconnect(): Promise<void> {
    return this.connect();
  }

  /** Authenticate and store the returned JWT for the next connection. */
  login(username: string, password: string): Promise<void> {
    return this.authenticate(username, password, false);
  }

  /** Renew this tab's existing identity. Never transfer drafts to a replacement account. */
  reauthenticate(password: string, requireAuthor: boolean): Promise<void> {
    if (!this.actor) return Promise.reject(new Error("Missing original account."));
    return this.authenticate(this.actor.username, password, requireAuthor);
  }

  private authenticate(username: string, password: string, requireAuthor: boolean): Promise<void> {
    return new Promise((resolve, reject) => {
      const ws = new this.webSocketImpl(this.url);
      const finish = (error?: Error) => {
        ws.onopen = ws.onmessage = ws.onclose = ws.onerror = null;
        ws.close();
        if (error) reject(error);
        else resolve();
      };
      ws.onopen = () => {
        try {
          ws.send(JSON.stringify({ kind: "auth.login", username, password }));
        } catch {
          finish(new Error("Could not send sign-in request."));
        }
      };
      ws.onerror = () => finish(new Error("Gateway connection failed."));
      ws.onclose = () => finish(new Error("gateway closed before login completed"));
      ws.onmessage = (event) => {
        const parsed = parseServerMessage(event.data);
        if (!parsed) {
          return;
        }
        if (parsed.kind === "auth.result") {
          if (!parsed.session_token || !parsed.user_id || parsed.error)
            return finish(new Error(parsed.error ?? "login failed"));
          if (parsed.roles.includes("DraftAuthor"))
            return finish(new Error("DraftAuthor can only pull and stage screen revisions. Use the CLI."));
          if (this.actor && parsed.user_id !== this.actor.id)
            return finish(new Error("Sign in with the original account."));
          if (
            requireAuthor &&
            !parsed.roles.some((role) => role === "Designer" || role === "Administrator")
          )
            return finish(new Error("Project author access is required to recover screen edits."));
          this.actor = { id: parsed.user_id, username, roles: parsed.roles };
          this.token = parsed.session_token;
          finish();
        } else if (parsed.kind === "error") {
          finish(new Error(`${parsed.code}: ${parsed.message}`));
        }
      };
    });
  }

  /** Close the websocket connection. */
  disconnect() {
    this.connection?.close(new Error("gateway connection closed"));
  }

  /** Review or advance a draft using both server-issued counters. */
  revise(projectId: string, action: RevisionAction, token: RevisionState, views: View[] | null) {
    const requestId = crypto.randomUUID();
    return new Promise<RevisionState>((resolve, reject) => {
      this.send({
        kind: "project.revision",
        project_id: projectId,
        request_id: requestId,
        action,
        version: token.version,
        generation: token.generation,
        views,
      });
      this.revisions.set(requestId, { projectId, action, resolve, reject });
    });
  }

  /** Load a project snapshot. */
  loadProject(projectId: string): Promise<DesignerProject> {
    return new Promise<DesignerProject>((resolve, reject) => {
      this.send({ kind: "project.load", project_id: projectId });
      this.pending.push({ kind: "load", resolve, reject });
    });
  }

  /** Subscribe to project changes. */
  subscribeProject(projectId: string, callback: ProjectChangeCallback): () => void {
    return this.subscribe(this.projectChangeCallbacks, "project", projectId, callback);
  }

  /** Save a view artifact through the gateway. */
  saveView(projectId: string, view: View, base: View | null): Promise<number> {
    const requestId = crypto.randomUUID();
    return new Promise<number>((resolve, reject) => {
      this.send({
        kind: "project.save_view",
        request_id: requestId,
        project_id: projectId,
        base,
        view,
      });
      this.pending.push({ kind: "save", requestId, resolve, reject });
    });
  }

  /** Save the project alarm definition artifact. */
  saveAlarms(projectId: string, alarms: DesignerAlarm[]): Promise<number> {
    return this.saveArtifact(projectId, { kind: "alarms" }, { alarms });
  }

  /** Save the project theme singleton. */
  saveTheme(projectId: string, theme: Theme): Promise<number> {
    return this.saveArtifact(projectId, { kind: "theme" }, theme);
  }

  private saveArtifact(projectId: string, artifact: ArtifactRef, body: unknown): Promise<number> {
    const requestId = `save-${Date.now()}-${randomSuffix()}`;
    return new Promise<number>((resolve, reject) => {
      this.send({
        kind: "project.save_artifact",
        request_id: requestId,
        project_id: projectId,
        artifact,
        body,
      });
      this.pending.push({ kind: "save", requestId, resolve, reject });
    });
  }

  /** Show only the selected script's declared grants, never other manifest settings. */
  async loadDatabaseGrants(projectId: string, scriptId: string): Promise<string[]> {
    const metadata = await this.readArtifact(projectId, { kind: "project_meta" });
    if (!isObject(metadata) || !("database" in metadata)) return [];
    const config = metadata.database;
    const invalid = new Error("Invalid database declaration in project.toml");
    if (!isObject(config) || config.schema_version !== 1 || !isObject(config.connections)) {
      throw invalid;
    }
    const names = /^[a-z][a-z0-9_]{0,31}$/;
    const grants: string[] = [];
    for (const [name, connection] of Object.entries(config.connections)) {
      if (
        !names.test(name) ||
        !isObject(connection) ||
        !isObject(connection.tables) ||
        !Array.isArray(connection.readers) ||
        !Array.isArray(connection.writers)
      )
        throw invalid;
      const operations = [];
      if (connection.readers.includes(scriptId)) operations.push("read");
      if (connection.writers.includes(scriptId)) operations.push("insert");
      if (operations.length === 0) continue;
      for (const [table, columns] of Object.entries(connection.tables)) {
        if (
          !names.test(table) ||
          !Array.isArray(columns) ||
          !columns.every((column) => typeof column === "string" && names.test(column))
        )
          throw invalid;
        grants.push(`${name} · ${operations.join(" + ")} · ${table} (${columns.join(", ")})`);
      }
    }
    return grants.length ? grants : ["No database grants for this script"];
  }

  private readArtifact(projectId: string, artifact: ArtifactRef): Promise<unknown> {
    const requestId = `artifact-read-${Date.now()}-${randomSuffix()}`;
    return new Promise<unknown>((resolve, reject) => {
      this.send({
        kind: "project.read_artifact",
        request_id: requestId,
        project_id: projectId,
        artifact,
      });
      this.pending.push({ kind: "read", requestId, resolve, reject });
    });
  }

  /** Load raw Python source for a project script. */
  async loadScriptSource(projectId: string, scriptId: string): Promise<string> {
    const body = await this.readArtifact(projectId, { kind: "script_source", id: scriptId });
    if (!isSourceBody(body)) throw new Error("Script source is missing or invalid");
    return body.source;
  }

  /** Save raw Python source for a project script. */
  saveScriptSource(
    projectId: string,
    scriptId: string,
    source: string,
    base?: string,
  ): Promise<number> {
    const body = base === undefined ? { source } : { base_source: base, next_source: source };
    return this.saveArtifact(projectId, { kind: "script_source", id: scriptId }, body);
  }

  /** Save one script config envelope. */
  saveScript(projectId: string, script: DesignerScript): Promise<number> {
    return this.saveArtifact(projectId, { kind: "script", id: script.id }, script);
  }

  /** Delete one project artifact. */
  deleteArtifact(projectId: string, artifact: ArtifactRef): Promise<void> {
    const requestId = `delete-${Date.now()}-${randomSuffix()}`;
    return new Promise<void>((resolve, reject) => {
      this.send({
        kind: "project.delete_artifact",
        request_id: requestId,
        project_id: projectId,
        artifact,
      });
      this.pending.push({ kind: "save", requestId, resolve: () => resolve(), reject });
    });
  }

  /** Subscribe to gateway script events for a project. */
  subscribeScriptEvents(projectId: string, callback: ScriptEventCallback): () => void {
    return this.subscribe(this.scriptEventCallbacks, "script", projectId, callback);
  }

  private subscribe<Callback>(
    registrations: Map<string, Set<Callback>>,
    channel: "project" | "script",
    projectId: string,
    callback: Callback,
  ): () => void {
    const callbacks = registrations.get(projectId) ?? new Set<Callback>();
    if (!callbacks.size && this.state === "connected") {
      this.send({ kind: `${channel}.subscribe`, project_id: projectId });
    }
    callbacks.add(callback);
    registrations.set(projectId, callbacks);
    return () => {
      if (!callbacks.delete(callback) || callbacks.size) return;
      registrations.delete(projectId);
      if (this.connection?.socket.readyState === WebSocket.OPEN)
        this.send({ kind: `${channel}.unsubscribe`, project_id: projectId });
    };
  }

  /** List local users. */
  listUsers(): Promise<AuthUser[]> {
    return new Promise<AuthUser[]>((resolve, reject) => {
      this.send({ kind: "user.list" });
      this.pending.push({ kind: "users", resolve, reject });
    });
  }

  /** Create or update a local user. */
  upsertUser(username: string, password: string | null, roles: string[]): Promise<AuthUser[]> {
    return new Promise<AuthUser[]>((resolve, reject) => {
      this.send({ kind: "user.upsert", username, password, roles });
      this.pending.push({ kind: "users", resolve, reject });
    });
  }

  /** Delete a local user. */
  deleteUser(userId: string): Promise<AuthUser[]> {
    return new Promise<AuthUser[]>((resolve, reject) => {
      this.send({ kind: "user.delete", user_id: userId });
      this.pending.push({ kind: "users", resolve, reject });
    });
  }

  private send(message: ClientMessage) {
    const socket = this.connection?.socket;
    if (socket?.readyState !== WebSocket.OPEN) {
      throw new Error("gateway is not connected");
    }
    socket.send(JSON.stringify(message));
  }

  private handleMessage(raw: string) {
    const parsed = parseServerMessage(raw);
    if (!parsed) {
      return;
    }

    switch (parsed.kind) {
      case "report.result":
        this.reports.receive(parsed);
        break;
      case "project.snapshot": {
        const pending = this.take("load");
        pending?.resolve(parsed.project as DesignerProject);
        break;
      }
      case "project.revision_result": {
        const pending = this.revisions.get(parsed.request_id);
        if (!pending) break;
        this.revisions.delete(parsed.request_id);
        if (parsed.project_id !== pending.projectId) {
          pending.reject(new Error("Revision response for a different project."));
        } else if (parsed.state) pending.resolve(parsed.state);
        else {
          const error = new Error(parsed.error ?? "Revision rejected");
          pending.reject(error);
          const activation = pending.action === "publish" || pending.action === "rollback";
          // A Designer can review drafts but cannot activate them.
          const previouslyAllowed = this.actor?.roles.some(
            (role) => role === "Administrator" || (!activation && role === "Designer"),
          );
          if (parsed.error === "permission denied" && previouslyAllowed)
            this.connection?.close(error, true);
        }
        break;
      }
      case "project.save_rejected":
        this.take("save", parsed.request_id)?.reject(new Error(parsed.message));
        break;
      case "project.save_result":
        this.take("save", parsed.request_id ?? "")?.resolve(parsed.version);
        break;
      case "project.delete_result":
        this.take("save", parsed.request_id ?? "")?.resolve(0);
        break;
      case "project.artifact":
        this.take("read", parsed.request_id ?? "")?.resolve(parsed.body);
        break;
      case "project.changed":
        for (const callback of this.projectChangeCallbacks.get(parsed.project_id) ?? []) {
          callback(parsed);
        }
        break;
      case "script.event": {
        const callbacks = this.scriptEventCallbacks.get(parsed.project_id);
        if (callbacks) {
          for (const callback of callbacks) {
            callback(parsed);
          }
        }
        break;
      }
      case "user.list": {
        const pending = this.take("users");
        pending?.resolve(parsed.users);
        break;
      }
      case "error":
        if (parsed.code === "auth.required") {
          this.connection?.close(new Error(parsed.message), true);
          break;
        }
        // Legacy error frames have no request ID. The gateway handles these in send order.
        this.pending.shift()?.reject(new Error(`${parsed.code}: ${parsed.message}`));
        break;
      default:
        break;
    }
  }

  private rejectPending(error: Error) {
    this.reports.close();
    for (const pending of this.revisions.values()) pending.reject(error);
    this.revisions.clear();
    for (const pending of this.pending.splice(0)) pending.reject(error);
  }
}

function randomSuffix(): string {
  return Math.random().toString(36).slice(2, 8);
}

function isSourceBody(value: unknown): value is { source: string } {
  return (
    typeof value === "object" &&
    value !== null &&
    "source" in value &&
    typeof (value as { source?: unknown }).source === "string"
  );
}

function parseServerMessage(raw: string): ServerMessage | null {
  try {
    const parsed: unknown = JSON.parse(raw);
    return isServerMessage(parsed) ? parsed : null;
  } catch {
    return null;
  }
}

function withToken(url: string, token: string | null): string {
  if (!token) {
    return url;
  }
  const parsed = new URL(url);
  parsed.searchParams.set("token", token);
  return parsed.toString();
}

function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}
