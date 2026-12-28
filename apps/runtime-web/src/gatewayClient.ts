import { ReportRequests } from "@openwebhmi/component-library";
import type { MachineAction } from "@openwebhmi/component-library";
import {
  alarmEventKey,
  isServerMessage,
  type ClientMessage,
  type CommandStatus,
  type ComponentNode,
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
type LocalCommand = {
  requestId: string;
  result: NonNullable<MachineAction["result"]>;
  requested?: number;
  accepted?: number;
  unit?: string;
  detail?: string;
  lookupSent?: boolean;
  timer?: ReturnType<typeof setTimeout>;
};

function collectActions(node: ComponentNode, actions: Set<string>) {
  if (node.kind === "MachineCommand" && typeof node.props === "object" &&
      node.props && "action" in node.props && typeof node.props.action === "string") {
    actions.add(node.props.action);
  }
  for (const child of node.children) collectActions(child, actions);
}

export class GatewayClient {
  readonly reports = new ReportRequests((message) => {
    if (this.ws?.readyState !== OPEN) throw Error("Gateway disconnected");
    this.send(message);
  });
  private readonly commandListeners = new Map<string, Set<CommandListener>>();
  private offer?: Offer;
  private commandView?: string;
  private readonly watched = new Set<string>();
  private readonly local = new Map<string, LocalCommand>();
  private readonly observed = new Map<string, CommandStatus>();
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
    ws.onclose = (event) => {
      if (this.ws !== ws) return;
      if (event.code === 1008) {
        this.endSession({ kind: "error", code: "auth.required", message: event.reason });
      } else this.scheduleReconnect();
    };
    ws.onerror = () => {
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
      if (key === this.commandView) {
        const pending = [...this.local.values()].some((entry) => entry.result === "pending");
        const names = new Set([
          ...this.observed.keys(), ...this.local.keys(), ...this.watched, ...(offer?.actions ?? []),
        ]);
        for (const action of names) {
          const local = this.local.get(action);
          const authorized = offer?.actions.includes(action);
          actions.set(action, {
            request: (value, confirmed) => {
              if (offer && authorized) this.requestCommand(offer, action, value, confirmed);
            },
            offerId: authorized ? offer?.request_id : undefined,
            setpoint: authorized ? offer?.setpoints?.[action] : undefined,
            unavailable: !authorized ? "Read only" : local?.result === "unknown"
              ? "Checking prior request" : this.consumed
                ? pending ? "Request pending" : "Awaiting authorization"
                : undefined,
            requestId: local?.requestId,
            result: local?.result,
            detail: local?.detail,
            requested: local?.requested,
            accepted: local?.accepted,
            unit: local?.unit,
            observed: this.observed.get(action),
          });
        }
      }
      for (const listener of listeners) listener(actions);
    }
  }

  private requestCommand(offer: Offer, action: string, value?: number, confirmed?: boolean) {
    if (
      this.offer !== offer ||
      this.consumed ||
      this.local.get(action)?.result === "unknown" ||
      this.currentState !== "connected" ||
      this.ws?.readyState !== OPEN
    )
      return;
    const spec = offer.setpoints?.[action];
    const target = { action, request_id: offer.request_id };
    let frame: ClientMessage;
    if (spec) {
      if (confirmed !== true || value === undefined || !Number.isFinite(value) ||
          value < spec.min || value > spec.max || !Number.isFinite(value * spec.scale + spec.offset)) return;
      frame = { kind: "command.setpoint", ...target, unit: spec.unit, value, confirmed };
    } else {
      if (value !== undefined || confirmed !== undefined) return;
      frame = { kind: "command.request", ...target };
    }
    this.consumed = true;
    const entry: LocalCommand = {
      result: "pending", requestId: offer.request_id, requested: value, unit: spec?.unit,
    };
    this.local.delete(action);
    this.local.set(action, entry);
    this.observed.delete(action);
    this.armCommandDeadline(entry);
    this.send(frame);
    this.publishCommands();
  }

  private armCommandDeadline(entry: LocalCommand) {
    entry.timer = setTimeout(() => {
      entry.result = "timeout";
      entry.detail = "no_response";
      entry.timer = undefined;
      this.publishCommands();
    }, 8000);
  }

  private receiveOffer(offer: Offer) {
    const key = viewKey(offer.project_id, offer.view_id);
    if (key !== this.commandView || !this.viewCallbacks.has(key) ||
        this.offer?.request_id === offer.request_id ||
        [...this.local.values()].some((entry) => entry.requestId === offer.request_id)) return;
    this.offer = offer;
    this.consumed = false;
    for (const [action, entry] of this.local) {
      if (!offer.actions.includes(action) || (entry.result !== "unknown" &&
          entry.result !== "pending" && entry.detail !== "no_response")) continue;
      if (entry.lookupSent) continue;
      clearTimeout(entry.timer);
      entry.result = "unknown";
      entry.lookupSent = true;
      this.armCommandDeadline(entry);
      this.send({ kind: "command.lookup", request_id: entry.requestId, action });
    }
    this.publishCommands();
  }

  private finishCommand(
    message: Extract<ServerMessage, { kind: "command.result" }> | CommandStatus,
  ) {
    const own = [...this.local].find(([, entry]) => entry.requestId === message.request_id);
    if (own) {
      const [action, entry] = own;
      // A late lookup can report unknown after the live channel delivered a receipt.
      if ((entry.result === "accepted" || entry.result === "rejected") &&
          message.outcome !== entry.result) return;
      if (message.kind === "command.status") {
        if (action !== message.action) return;
        entry.requested = message.requested ?? entry.requested;
        entry.accepted = message.accepted;
        entry.unit = message.unit ?? entry.unit;
      } else if (entry.result !== "pending" && entry.detail !== "no_response") return;
      this.observed.delete(action);
      clearTimeout(entry.timer);
      entry.timer = undefined;
      entry.result = message.outcome;
      entry.detail = message.reason;
    } else if (message.kind === "command.status" && this.watched.has(message.action)) {
      this.observed.delete(message.action);
      this.observed.set(message.action, message);
    } else return;
    this.publishCommands();
  }

  private clearCommands(keepInterrupted = false) {
    this.offer = undefined;
    this.watched.clear();
    this.observed.clear();
    for (const [action, entry] of this.local) {
      clearTimeout(entry.timer);
      entry.timer = undefined;
      if (keepInterrupted && (entry.result === "pending" || entry.result === "unknown" ||
          entry.result === "timeout")) {
        entry.result = "unknown";
        entry.lookupSent = false;
      } else this.local.delete(action);
    }
    if (!keepInterrupted) this.commandView = undefined;
    this.publishCommands();
  }

  requestView(projectId: string, viewId: string) {
    const key = viewKey(projectId, viewId);
    this.clearCommands(this.commandView === key);
    this.commandView = key;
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
    if (this.currentState !== "connected" || this.ws?.readyState !== OPEN) {
      this.reportUnsentWrite(path, "Gateway disconnected.");
      return;
    }
    // Write-only commands are independent of the quality of other feedback paths.
    if (this.callbacks.has(path) && this.lastTagUpdates.get(path)?.quality !== "good") {
      this.reportUnsentWrite(path, "No good reading is available.");
      return;
    }
    this.send({ kind: "tag.write", path, value });
  }

  private reportUnsentWrite(path: string, reason: string) {
    for (const callback of this.errorCallbacks) {
      callback({
        kind: "error",
        code: "tag.write.failed",
        message: `Write to ${path} was not sent. ${reason} Check feedback before submitting a new write.`,
      });
    }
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
        this.receiveOffer(parsed);
        break;
      case "command.status":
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
        if (parsed.code === "auth.required") {
          this.endSession(parsed);
          break;
        }
        if (parsed.code === "alarm.resync_required" || parsed.code === "command.resync_required")
          this.scheduleReconnect();
        else if (!parsed.code.startsWith("alarm.") && !parsed.code.startsWith("command.") &&
          !parsed.code.startsWith("tag.write."))
          this.rejectOldestHistory(parsed);
        for (const callback of this.errorCallbacks) {
          callback(parsed);
        }
        break;
      default:
        break;
    }
  }

  private endSession(error: GatewayError) {
    this.disconnect();
    for (const callback of this.errorCallbacks) callback(error);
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
    if (this.commandView === key) {
      this.watched.clear();
      collectActions(definition.view.root, this.watched);
      if (this.watched.size) {
        this.send({ kind: "command.watch", project_id: definition.project_id, view_id: definition.view_id });
      }
      this.publishCommands();
    }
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
      this.clearCommands(state !== "closed");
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
