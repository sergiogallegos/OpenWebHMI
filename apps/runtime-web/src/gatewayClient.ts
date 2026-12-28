import { ReportRequests } from "@openwebhmi/component-library";
import type { MachineAction } from "@openwebhmi/component-library";
import {
  alarmEventKey,
  isServerMessage,
  type ClientMessage,
  type HistoryPoint,
  type Quality,
  type ServerMessage,
  type TagValue,
  type Theme,
} from "@openwebhmi/protocol";

export type TagUpdate = {
  value: TagValue;
  quality: Quality;
  ts: number;
  driver_ts_ms?: number;
};

export type ViewDefinition = Extract<
  ServerMessage,
  { kind: "view.definition" }
>;

export type ProjectChange = Extract<
  ServerMessage,
  { kind: "project.changed" }
>;
export type AlarmEvent = Extract<ServerMessage, { kind: "alarm.event" }>;
export type AlarmSubscribeOptions = {
  projectId: string;
  priorityMin?: number | null;
  priorityMax?: number | null;
};
export type HistoryReadOptions = {
  tagPath: string;
  tStartMs: number;
  tEndMs: number;
  aggregation?: string;
  maxPoints?: number;
};

export type GatewayError = Extract<ServerMessage, { kind: "error" }>;
export type AuthResult = Extract<ServerMessage, { kind: "auth.result" }>;

export type ConnectionState =
  | "idle"
  | "connecting"
  | "connected"
  | "reconnecting"
  | "closed";

type TagCallback = (update: TagUpdate) => void;
type ViewCallback = (definition: ViewDefinition) => void;
type ProjectChangeCallback = (change: ProjectChange) => void;
type AlarmCallback = (event: AlarmEvent) => void;
type ErrorCallback = (error: GatewayError) => void;
type StateCallback = (state: ConnectionState) => void;
type WebSocketCtor = new (url: string) => WebSocketLike;

type WebSocketLike = {
  readonly readyState: number;
  onopen: ((event: Event) => void) | null;
  onmessage: ((event: MessageEvent<string>) => void) | null;
  onclose: ((event: CloseEvent) => void) | null;
  onerror: ((event: Event) => void) | null;
  send(data: string): void;
  close(): void;
};

const OPEN = 1;
const INITIAL_BACKOFF_MS = 250;
const MAX_BACKOFF_MS = 8_000;

type Offer = Extract<ServerMessage, { kind: "command.ready" }>;
type CommandListener = (actions: ReadonlyMap<string, MachineAction>) => void;

export class GatewayClient {
  readonly reports = new ReportRequests((message) => {
    if (this.ws?.readyState !== OPEN) throw Error("Gateway disconnected");
    this.send(message);
  });
  private readonly commandListeners = new Map<string, Set<CommandListener>>();
  private offer?: Offer;
  private pendingCommand?: {
    action: string;
    timer: ReturnType<typeof setTimeout>;
  };
  private commandResult?: {
    action: string;
    result: MachineAction["result"];
    reason: string;
  };
  private consumed = false;

  private ws: WebSocketLike | null = null;
  private reconnectDelayMs = INITIAL_BACKOFF_MS;
  private reconnectTimer: ReturnType<typeof setTimeout> | null = null;
  private manuallyClosed = false;
  private readonly callbacks = new Map<string, Set<TagCallback>>();
  private readonly viewVersions = new Map<string, number>();
  private readonly viewCallbacks = new Map<string, Set<ViewCallback>>();
  private readonly projectCallbacks = new Map<string, Set<ProjectChangeCallback>>();
  private readonly alarmCallbacks = new Map<string, AlarmSubscription>();
  private readonly openAlarms = new Map<string, AlarmEvent>();
  private readonly errorCallbacks = new Set<ErrorCallback>();
  private readonly pendingHistory = new Map<
    string,
    {
      resolve: (points: HistoryPoint[]) => void;
      reject: (error: Error) => void;
    }
  >();
  private readonly pendingArtifacts = new Map<
    string,
    {
      resolve: (body: unknown | null) => void;
      reject: (error: Error) => void;
    }
  >();
  private readonly stateCallbacks = new Set<StateCallback>();
  private readonly lastTagUpdates = new Map<string, TagUpdate>();
  private currentState: ConnectionState = "idle";

  constructor(
    private readonly opts: {
      url: string;
      webSocketImpl?: WebSocketCtor;
      tokenProvider?: () => string | null;
    },
  ) {}

  get state(): ConnectionState {
    return this.currentState;
  }

  connect() {
    this.manuallyClosed = false;
    this.clearReconnectTimer();
    this.releaseSocket();
    this.setState(
      this.currentState === "idle" || this.currentState === "closed"
        ? "connecting"
        : "reconnecting",
    );

    const WebSocketImpl = this.opts.webSocketImpl ?? WebSocket;
    const ws = new WebSocketImpl(withToken(this.opts.url, this.opts.tokenProvider?.() ?? null));
    this.ws = ws;

    ws.onopen = () => {
      if (this.ws !== ws) return;
      this.reconnectDelayMs = INITIAL_BACKOFF_MS;
      this.setState("connected");
      this.viewVersions.clear();
      this.resubscribeAll();
    };
    ws.onmessage = (event: MessageEvent<string>) => {
      if (this.ws === ws && this.currentState === "connected")
        this.handleMessage(event.data);
    };
    ws.onclose = ws.onerror = () => {
      if (this.ws === ws) this.scheduleReconnect();
    };
  }

  onStateChange(callback: StateCallback): () => void {
    this.stateCallbacks.add(callback);
    return () => {
      this.stateCallbacks.delete(callback);
    };
  }

  onError(callback: ErrorCallback): () => void {
    this.errorCallbacks.add(callback);
    return () => {
      this.errorCallbacks.delete(callback);
    };
  }

  subscribe(path: string, callback: TagCallback): () => void {
    const callbacks = this.callbacks.get(path) ?? new Set<TagCallback>();
    const wasEmpty = callbacks.size === 0;
    callbacks.add(callback);
    this.callbacks.set(path, callbacks);

    const last = this.lastTagUpdates.get(path);
    if (last) {
      callback(last);
    }

    if (wasEmpty) {
      this.send({ kind: "tag.subscribe", paths: [path] });
    }

    return () => this.unsubscribe(path, callback);
  }

  unsubscribe(path: string, callback?: TagCallback) {
    const callbacks = this.callbacks.get(path);
    if (!callbacks) {
      return;
    }

    if (callback) {
      callbacks.delete(callback);
    } else {
      callbacks.clear();
    }

    if (callbacks.size === 0) {
      this.callbacks.delete(path);
      this.lastTagUpdates.delete(path);
      this.send({ kind: "tag.unsubscribe", paths: [path] });
    }
  }

  subscribeProject(
    projectId: string,
    callback: ProjectChangeCallback,
  ): () => void {
    const callbacks =
      this.projectCallbacks.get(projectId) ?? new Set<ProjectChangeCallback>();
    const wasEmpty = callbacks.size === 0;
    callbacks.add(callback);
    this.projectCallbacks.set(projectId, callbacks);

    if (wasEmpty) {
      this.send({ kind: "project.subscribe", project_id: projectId });
    }

    return () => this.unsubscribeProject(projectId, callback);
  }

  unsubscribeProject(projectId: string, callback?: ProjectChangeCallback) {
    const callbacks = this.projectCallbacks.get(projectId);
    if (!callbacks) {
      return;
    }

    if (callback) {
      callbacks.delete(callback);
    } else {
      callbacks.clear();
    }

    if (callbacks.size === 0) {
      this.projectCallbacks.delete(projectId);
      this.send({ kind: "project.unsubscribe", project_id: projectId });
    }
  }

  openView(projectId: string, viewId: string, callback: ViewCallback): () => void {
    const key = viewKey(projectId, viewId);
    const callbacks = this.viewCallbacks.get(key) ?? new Set<ViewCallback>();
    const wasEmpty = callbacks.size === 0;
    callbacks.add(callback);
    this.viewCallbacks.set(key, callbacks);

    if (wasEmpty) {
      this.requestView(projectId, viewId);
    }

    return () => this.closeView(projectId, viewId, callback);
  }

  onMachineActions(
    projectId: string,
    viewId: string,
    listener: CommandListener,
  ) {
    const key = viewKey(projectId, viewId);
    const listeners =
      this.commandListeners.get(key) ?? new Set<CommandListener>();
    listeners.add(listener);
    this.commandListeners.set(key, listeners);
    this.publishCommands();
    return () => {
      listeners.delete(listener);
      if (!listeners.size) this.commandListeners.delete(key);
    };
  }

  private publishCommands() {
    const offer = this.offer;
    for (const [key, listeners] of this.commandListeners) {
      const actions = new Map<string, MachineAction>();
      if (offer && viewKey(offer.project_id, offer.view_id) === key) {
        for (const action of offer.actions) {
          const previous =
            this.commandResult?.action === action
              ? this.commandResult
              : undefined;
          actions.set(action, {
            request: () => this.requestCommand(offer, action),
            unavailable: this.consumed
              ? this.pendingCommand
                ? "Request pending"
                : "Awaiting authorization"
              : undefined,
            result:
              this.pendingCommand?.action === action
                ? "pending"
                : previous?.result,
            detail: previous?.reason,
          });
        }
      }
      for (const listener of listeners) listener(actions);
    }
  }

  private requestCommand(offer: Offer, action: string) {
    if (
      this.offer !== offer ||
      this.consumed ||
      this.currentState !== "connected" ||
      this.ws?.readyState !== OPEN
    )
      return;
    this.consumed = true;
    this.commandResult = undefined;
    this.pendingCommand = {
      action,
      timer: setTimeout(() => {
        this.finishCommand({
          kind: "command.result",
          request_id: offer.request_id,
          outcome: "timeout",
          reason: "no_response",
        });
      }, 8000),
    };
    this.publishCommands();
    this.send({
      kind: "command.request",
      action,
      request_id: offer.request_id,
    });
  }

  private finishCommand(
    message: Extract<ServerMessage, { kind: "command.result" }>,
  ) {
    if (!this.pendingCommand || this.offer?.request_id !== message.request_id)
      return;
    clearTimeout(this.pendingCommand.timer);
    this.commandResult = {
      action: this.pendingCommand.action,
      result: message.outcome,
      reason: message.reason,
    };
    this.pendingCommand = undefined;
    this.publishCommands();
  }

  private clearCommands() {
    if (this.pendingCommand) clearTimeout(this.pendingCommand.timer);
    this.offer = undefined;
    this.pendingCommand = undefined;
    this.commandResult = undefined;
    this.publishCommands();
  }

  requestView(projectId: string, viewId: string) {
    this.clearCommands();
    this.send({ kind: "view.open", project_id: projectId, view_id: viewId });
  }

  closeView(projectId: string, viewId: string, callback?: ViewCallback) {
    const key = viewKey(projectId, viewId);
    const callbacks = this.viewCallbacks.get(key);
    if (!callbacks) {
      return;
    }

    if (callback) {
      callbacks.delete(callback);
    } else {
      callbacks.clear();
    }

    if (callbacks.size === 0) {
      this.viewVersions.delete(key);
      this.viewCallbacks.delete(key);
      this.clearCommands();
      this.send({ kind: "view.close", project_id: projectId, view_id: viewId });
    }
  }

  writeTag(path: string, value: TagValue) {
    if (this.currentState !== "connected") return;
    // Write-only commands are independent of the quality of other feedback paths.
    if (this.callbacks.has(path) && this.lastTagUpdates.get(path)?.quality !== "good") return;
    this.send({ kind: "tag.write", path, value });
  }

  subscribeAlarms(
    options: AlarmSubscribeOptions,
    callback: AlarmCallback,
  ): () => void {
    const key = alarmKey(options);
    const subscription =
      this.alarmCallbacks.get(key) ?? {
        options: normalizedAlarmOptions(options),
        callbacks: new Set<AlarmCallback>(),
      };
    const wasEmpty = subscription.callbacks.size === 0;
    subscription.callbacks.add(callback);
    this.alarmCallbacks.set(key, subscription);

    if (wasEmpty) {
      this.send(alarmSubscribeMessage(subscription.options));
    }

    // A shared gateway subscription can outlive an individual table or banner.
    for (const event of this.openAlarms.values()) {
      if (alarmMatches(event, subscription.options)) callback(event);
    }
    return () => this.unsubscribeAlarms(options, callback);
  }

  unsubscribeAlarms(options: AlarmSubscribeOptions, callback?: AlarmCallback) {
    const key = alarmKey(options);
    const subscription = this.alarmCallbacks.get(key);
    if (!subscription) {
      return;
    }

    if (callback) {
      subscription.callbacks.delete(callback);
    } else {
      subscription.callbacks.clear();
    }

    if (subscription.callbacks.size === 0) {
      this.alarmCallbacks.delete(key);
    }
  }

  ackAlarm(alarmId: string, occurrenceId: string, note?: string | null) {
    if (this.state !== "connected" || !occurrenceId?.trim()) return;
    const target = { alarm_id: alarmId, occurrence_id: occurrenceId };
    const event = this.openAlarms.get(alarmEventKey(target));
    if (event?.state !== "active" || event.acknowledged_at_ms != null) return;
    this.send({ kind: "alarm.ack", ...target, note: note ?? null });
  }

  readHistory(options: HistoryReadOptions): Promise<HistoryPoint[]> {
    const requestId = `history-${Date.now()}-${Math.random()
      .toString(36)
      .slice(2, 8)}`;
    const request = new Promise<HistoryPoint[]>((resolve, reject) => {
      this.pendingHistory.set(requestId, { resolve, reject });
    });
    this.send({
      kind: "history.read",
      request_id: requestId,
      tag_path: options.tagPath,
      t_start_ms: options.tStartMs,
      t_end_ms: options.tEndMs,
      aggregation: options.aggregation ?? "raw",
      max_points: options.maxPoints ?? 600,
    });
    return request;
  }

  readTheme(projectId: string): Promise<Theme | null> {
    const requestId = `theme-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
    const request = new Promise<unknown | null>((resolve, reject) => {
      this.pendingArtifacts.set(requestId, { resolve, reject });
    });
    this.send({
      kind: "project.read_artifact",
      request_id: requestId,
      project_id: projectId,
      artifact: { kind: "theme" },
    });
    return request.then((body) => (body && typeof body === "object" ? (body as Theme) : null));
  }

  logout() {
    try {
      this.send({ kind: "auth.logout" });
    } finally {
      this.disconnect();
    }
  }

  disconnect() {
    this.manuallyClosed = true;
    this.clearReconnectTimer();
    this.releaseSocket();
    this.setState("closed");
  }

  private releaseSocket() {
    const socket = this.ws;
    this.ws = null;
    if (socket && socket.readyState <= OPEN) socket.close();
  }

  ping() {
    this.send({ kind: "ping" });
  }

  login(username: string, password: string): Promise<AuthResult> {
    const WebSocketImpl = this.opts.webSocketImpl ?? WebSocket;
    return new Promise((resolve, reject) => {
      const ws = new WebSocketImpl(this.opts.url);
      ws.onopen = () => {
        ws.send(JSON.stringify({ kind: "auth.login", username, password }));
      };
      ws.onerror = () => reject(new Error("failed to connect to gateway"));
      ws.onclose = () => reject(new Error("gateway closed before login completed"));
      ws.onmessage = (event: MessageEvent<string>) => {
        try {
          const parsed: unknown = JSON.parse(event.data);
          if (isServerMessage(parsed) && parsed.kind === "auth.result") {
            ws.onclose = null;
            ws.close();
            resolve(parsed);
          } else if (isServerMessage(parsed) && parsed.kind === "error") {
            ws.onclose = null;
            ws.close();
            reject(new Error(`${parsed.code}: ${parsed.message}`));
          }
        } catch (error) {
          reject(error instanceof Error ? error : new Error(String(error)));
        }
      };
    });
  }

  private send(message: ClientMessage) {
    this.sendRaw(message);
  }

  private sendRaw(message: unknown) {
    if (this.ws?.readyState !== OPEN) {
      return;
    }
    this.ws.send(JSON.stringify(message));
  }

  private handleMessage(data: string) {
    let parsed: unknown;
    try {
      parsed = JSON.parse(data);
    } catch {
      return;
    }

    if (!isServerMessage(parsed)) {
      return;
    }

    switch (parsed.kind) {
      case "report.result":
        this.reports.receive(parsed);
        break;
      case "command.ready":
        if (
          !this.pendingCommand &&
          this.viewCallbacks.has(viewKey(parsed.project_id, parsed.view_id))
        ) {
          this.offer = parsed;
          this.consumed = false;
          this.publishCommands();
        }
        break;
      case "command.result":
        this.finishCommand(parsed);
        break;
      case "tag.update":
        this.dispatchTagUpdate(parsed);
        break;
      case "view.definition":
        this.dispatchViewDefinition(parsed);
        break;
      case "project.changed":
        this.dispatchProjectChange(parsed);
        break;
      case "history.result":
        this.dispatchHistoryResult(parsed);
        break;
      case "project.artifact":
        this.dispatchProjectArtifact(parsed);
        break;
      case "alarm.event":
        this.dispatchAlarmEvent(parsed);
        break;
      case "error":
        if (parsed.code === "alarm.resync_required") this.scheduleReconnect();
        else if (!parsed.code.startsWith("alarm.")) this.rejectOldestHistory(parsed);
        for (const callback of this.errorCallbacks) {
          callback(parsed);
        }
        break;
      default:
        break;
    }
  }

  private dispatchTagUpdate(parsed: Extract<ServerMessage, { kind: "tag.update" }>) {
    const callbacks = this.callbacks.get(parsed.path);
    if (!callbacks) return;
    const update = {
      value: parsed.value,
      quality: parsed.quality,
      ts: parsed.ts,
      ...(parsed.driver_ts_ms === undefined ? {} : { driver_ts_ms: parsed.driver_ts_ms }),
    };
    this.lastTagUpdates.set(parsed.path, update);

    for (const callback of callbacks) {
      callback(update);
    }
  }

  private dispatchViewDefinition(definition: ViewDefinition) {
    const callbacks = this.viewCallbacks.get(
      viewKey(definition.project_id, definition.view_id),
    );
    if (!callbacks) {
      return;
    }

    const key = viewKey(definition.project_id, definition.view_id);
    if (definition.version < (this.viewVersions.get(key) ?? 0)) return;
    this.viewVersions.set(key, definition.version);
    for (const callback of callbacks) {
      callback(definition);
    }
  }

  private dispatchProjectChange(change: ProjectChange) {
    const callbacks = this.projectCallbacks.get(change.project_id);
    if (!callbacks) {
      return;
    }

    for (const callback of callbacks) {
      callback(change);
    }
  }

  private dispatchAlarmEvent(event: AlarmEvent) {
    const key = alarmEventKey(event);
    if (event.state === "active" || event.state === "acked") this.openAlarms.set(key, event);
    else this.openAlarms.delete(key);
    for (const subscription of this.alarmCallbacks.values()) {
      if (!alarmMatches(event, subscription.options)) {
        continue;
      }
      for (const callback of subscription.callbacks) {
        callback(event);
      }
    }
  }

  private dispatchHistoryResult(result: Extract<ServerMessage, { kind: "history.result" }>) {
    const requestId = result.request_id ?? "";
    const pending = this.pendingHistory.get(requestId);
    if (!pending) {
      return;
    }
    this.pendingHistory.delete(requestId);
    pending.resolve(result.points);
  }

  private dispatchProjectArtifact(result: Extract<ServerMessage, { kind: "project.artifact" }>) {
    const requestId = result.request_id ?? "";
    const pending = this.pendingArtifacts.get(requestId);
    if (!pending) {
      return;
    }
    this.pendingArtifacts.delete(requestId);
    pending.resolve(result.body ?? null);
  }

  private rejectOldestHistory(error: GatewayError) {
    const [requestId, pending] = this.pendingHistory.entries().next().value ?? [];
    if (requestId && pending) {
      this.pendingHistory.delete(requestId);
      pending.reject(new Error(`${error.code}: ${error.message}`));
    }
    const [artifactRequestId, artifactPending] = this.pendingArtifacts.entries().next().value ?? [];
    if (artifactRequestId && artifactPending) {
      this.pendingArtifacts.delete(artifactRequestId);
      artifactPending.reject(new Error(`${error.code}: ${error.message}`));
    }
  }

  private resubscribeAll() {
    const paths = [...this.callbacks.keys()];
    if (paths.length > 0) {
      this.send({ kind: "tag.subscribe", paths });
    }

    for (const projectId of this.projectCallbacks.keys()) {
      this.send({ kind: "project.subscribe", project_id: projectId });
    }

    for (const key of this.viewCallbacks.keys()) {
      const [projectId, viewId] = splitViewKey(key);
      this.requestView(projectId, viewId);
    }

    for (const subscription of this.alarmCallbacks.values()) {
      this.send(alarmSubscribeMessage(subscription.options));
    }
  }

  private scheduleReconnect() {
    if (this.manuallyClosed || this.reconnectTimer !== null) {
      return;
    }

    this.releaseSocket();
    this.setState("reconnecting");
    const delay = withJitter(this.reconnectDelayMs);
    this.reconnectDelayMs = Math.min(this.reconnectDelayMs * 2, 8_000);
    this.reconnectTimer = setTimeout(() => {
      this.reconnectTimer = null;
      if (!this.manuallyClosed) {
        this.connect();
      }
    }, delay);
  }

  private markBindingsBad() {
    for (const [path, update] of this.lastTagUpdates) {
      if (update.quality === "bad") {
        continue;
      }

      const staleUpdate = { ...update, quality: "bad" as const };
      this.lastTagUpdates.set(path, staleUpdate);
      const callbacks = this.callbacks.get(path);
      if (!callbacks) {
        continue;
      }
      for (const callback of callbacks) {
        callback(staleUpdate);
      }
    }
  }

  private clearReconnectTimer() {
    if (this.reconnectTimer !== null) {
      clearTimeout(this.reconnectTimer);
      this.reconnectTimer = null;
    }
  }

  private setState(state: ConnectionState) {
    this.currentState = state;
    if (state !== "connected") {
      this.openAlarms.clear();
      this.markBindingsBad();
      this.reports.close();
      this.clearCommands();
    }
    for (const callback of this.stateCallbacks) {
      callback(state);
    }
  }
}

type NormalizedAlarmSubscribeOptions = {
  projectId: string;
  priorityMin: number;
  priorityMax: number;
};

type AlarmSubscription = {
  options: NormalizedAlarmSubscribeOptions;
  callbacks: Set<AlarmCallback>;
};

function viewKey(projectId: string, viewId: string): string {
  return JSON.stringify([projectId, viewId]);
}

function splitViewKey(key: string): [string, string] {
  const parsed = JSON.parse(key) as [string, string];
  return parsed;
}

function withJitter(delayMs: number): number {
  const jitter = delayMs * 0.25 * (Math.random() * 2 - 1);
  return Math.max(0, Math.round(Math.min(delayMs + jitter, MAX_BACKOFF_MS)));
}

function normalizedAlarmOptions(
  options: AlarmSubscribeOptions,
): NormalizedAlarmSubscribeOptions {
  return {
    projectId: options.projectId,
    priorityMin: options.priorityMin ?? 1,
    priorityMax: options.priorityMax ?? 5,
  };
}

function alarmKey(options: AlarmSubscribeOptions): string {
  const normalized = normalizedAlarmOptions(options);
  return JSON.stringify([
    normalized.projectId,
    normalized.priorityMin,
    normalized.priorityMax,
  ]);
}

function alarmSubscribeMessage(options: NormalizedAlarmSubscribeOptions): ClientMessage {
  return {
    kind: "alarm.subscribe",
    project_id: options.projectId,
    priority_min: options.priorityMin,
    priority_max: options.priorityMax,
  };
}

function alarmMatches(
  event: AlarmEvent,
  options: NormalizedAlarmSubscribeOptions,
): boolean {
  return (
    event.priority >= options.priorityMin &&
    event.priority <= options.priorityMax
  );
}

function withToken(url: string, token: string | null): string {
  if (!token) {
    return url;
  }
  const parsed = new URL(url);
  parsed.searchParams.set("token", token);
  return parsed.toString();
}
