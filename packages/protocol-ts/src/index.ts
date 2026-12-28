export { DEFAULT_THEME, applyTheme, themeToCss, themeProperties } from "./theme";
export type { Theme, ThemeMode, ThemeVariables } from "./theme";

/** A tag's current value using the Rust serde adjacent-tag wire form. */
export type TagValue =
  | { type: "bool"; value: boolean }
  | { type: "int"; value: number }
  | { type: "real"; value: number }
  | { type: "string"; value: string };

/** OPC UA-style quality carried with each tag update. */
export type Quality = "good" | "bad" | "uncertain" | "stale";

export type ArtifactRef =
  | { kind: "project_meta" }
  | { kind: "view"; id: string }
  | { kind: "tags" }
  | { kind: "alarms" }
  | { kind: "theme" }
  | { kind: "script"; id: string }
  | { kind: "script_source"; id: string };

export type ChangeAction = "created" | "updated" | "deleted";

export type BindingSource =
  | { kind: "tag"; path: string }
  | { kind: "expression"; code: string }
  | { kind: "constant"; value: unknown };

export type Binding = {
  prop: string;
  source: BindingSource;
};

export type ComponentNode = {
  id: string;
  kind: string;
  props: unknown;
  bindings: Binding[];
  children: ComponentNode[];
};

export type ExportedWidgetChild = {
  widget_type: string;
  props: unknown;
  bindings: Binding[];
  children: ExportedWidgetChild[];
};

export type ExportedWidget = {
  schema_version: number;
  widget_type: string;
  props: unknown;
  bindings: Binding[];
  children: ExportedWidgetChild[];
  exported_at: number;
  openwebhmi_version: string;
};

export type View = {
  id: string;
  title: string;
  allowedRoles?: string[] | null;
  root: ComponentNode;
  schema_version: number;
};

export type HistoryPoint = {
  ts_ms: number;
  value: TagValue;
  quality: Quality;
};

export type AuthUser = {
  id: string;
  username: string;
  roles: string[];
};

export type AlarmState = "clear" | "active" | "acked" | "cleared";

export type ProjectImportMode = "replace" | "merge";

export type AuditQuery = {
  from_ts_ms?: number | null;
  to_ts_ms?: number | null;
  user?: string | null;
  kinds: string[];
  limit: number;
  offset: number;
};

export type AuditEntry = {
  id: number;
  ts_ms: number;
  user?: string | null;
  session_id?: string | null;
  source_ip?: string | null;
  prev_hash?: string | null;
  hash: string;
  kind: string;
  payload: unknown;
};

/** Messages accepted by the gateway from a runtime or designer client. */
export type RevisionAction="review"|"stage"|"discard"|"publish"|"rollback";
export type SignalDiagnostic = {
  quality: Quality | null;
  changes: number;
};
export type DiagnosticReport = {
  version: number;
  generation: number;
  observed_at_ms: number;
  drivers: boolean[] | null;
  signals: SignalDiagnostic[] | null;
  script_failures: number | null;
};
export type DiagnosticError =
  | "permission_denied"
  | "revision_conflict"
  | "unavailable"
  | "too_large";
export type RevisionState<T = View[]> = {
  version: number;
  generation: number;
  draft: T | null;
  previous: T | null;
  managed: boolean;
};
export type Application = {
  modbus_poll_ms?: number;
  project_id: string;
  schema_version: 1;
  views: View[];
  tags: {
    path: string;
    driver: string;
    address: string;
    history?: { rate_ms: number | null; deadband: number | null };
  }[];
  alarms: {
    id: string;
    label: string;
    tag_path: string;
    priority: number;
    enabled: boolean;
    require_ack: boolean;
    message: string;
    condition:
      | { kind: "high_limit" | "low_limit"; threshold: number }
      | { kind: "digital"; active_when: boolean }
      | { kind: "deviation"; setpoint: number; tolerance: number }
      | { kind: "equals"; value: unknown };
  }[];
};

function isApplication(value: unknown, project: string) {
  return (
    isRecord(value) &&
    value.project_id === project &&
    value.schema_version === 1 &&
    ("modbus_poll_ms" in value
      ? Object.keys(value).length === 6 &&
        typeof value.modbus_poll_ms === "number" &&
        Number.isInteger(value.modbus_poll_ms) &&
        value.modbus_poll_ms >= 50 && value.modbus_poll_ms <= 60000
      : Object.keys(value).length === 5) &&
    viewSet(value.views) &&
    Array.isArray(value.tags) &&
    value.tags.every((tag) => {
      if (
        !isRecord(tag) ||
        typeof tag.path !== "string" ||
        typeof tag.driver !== "string" ||
        typeof tag.address !== "string"
      )
        return false;
      const policy = tag.history;
      return (
        policy === undefined ||
        (isRecord(policy) &&
          Object.keys(policy).length === 2 &&
          (policy.rate_ms === null ||
            (typeof policy.rate_ms === "number" &&
              Number.isSafeInteger(policy.rate_ms) &&
              policy.rate_ms > 0)) &&
          (policy.deadband === null ||
            (typeof policy.deadband === "number" &&
              Number.isFinite(policy.deadband) &&
              policy.deadband >= 0)))
      );
    }) &&
    Array.isArray(value.alarms) &&
    value.alarms.every((alarm) => {
      if (
        !isRecord(alarm) ||
        typeof alarm.id !== "string" ||
        typeof alarm.label !== "string" ||
        typeof alarm.tag_path !== "string" ||
        typeof alarm.message !== "string" ||
        typeof alarm.enabled !== "boolean" ||
        typeof alarm.require_ack !== "boolean" ||
        typeof alarm.priority !== "number" ||
        !Number.isInteger(alarm.priority) ||
        alarm.priority < 1 ||
        alarm.priority > 5 ||
        !isRecord(alarm.condition)
      )
        return false;
      const condition = alarm.condition;
      switch (condition.kind) {
        case "high_limit":
        case "low_limit":
          return Number.isFinite(condition.threshold);
        case "digital":
          return typeof condition.active_when === "boolean";
        case "deviation":
          return (
            Number.isFinite(condition.setpoint) &&
            Number.isFinite(condition.tolerance)
          );
        case "equals":
          return "value" in condition;
        default:
          return false;
      }
    })
  );
}
function nonnegativeInteger(value: unknown): value is number {
  return typeof value === "number" && Number.isSafeInteger(value) && value >= 0;
}
function revisionToken(value: Record<string, unknown>) {
  return nonnegativeInteger(value.version) && nonnegativeInteger(value.generation);
}
function diagnosticReport(value: unknown): value is DiagnosticReport {
  return (
    isRecord(value) &&
    Object.keys(value).length === 6 &&
    revisionToken(value) &&
    nonnegativeInteger(value.observed_at_ms) &&
    (value.script_failures === null || nonnegativeInteger(value.script_failures)) &&
    (value.drivers === null ||
      (Array.isArray(value.drivers) &&
        value.drivers.length <= 256 &&
        value.drivers.every((connected) => typeof connected === "boolean"))) &&
    (value.signals === null ||
      (Array.isArray(value.signals) &&
        value.signals.length <= 256 &&
        value.signals.every((signal) =>
          isRecord(signal) &&
          Object.keys(signal).length === 2 &&
          (signal.quality === null || isQuality(signal.quality)) &&
          nonnegativeInteger(signal.changes)
        )))
  );
}
function viewSet(value:unknown){
 return Array.isArray(value)&&value.length>0&&value.length<=128&&value.every(isView);
}
/** Read-only local workspace protocol. Only the CLI preview service accepts it. */
export type WorkspacePreviewRequest = {
  kind: "workspace.preview";
  base_revision: string | null;
};

export type WorkspaceSnapshot = {
  kind: "workspace.snapshot";
  base_revision: string | null;
  preview: unknown;
};

/** Check the response envelope before applying the Designer simulation parser. */
export function isWorkspaceSnapshot(value: unknown): value is WorkspaceSnapshot {
  return isRecord(value) && value.kind === "workspace.snapshot" &&
    (value.base_revision === null || (typeof value.base_revision === "string" &&
      /^[A-Za-z0-9_-]{43}$/.test(value.base_revision))) &&
    isRecord(value.preview) && typeof value.preview.ok === "boolean";
}

export type JobParameter =
  | { type: "number"; min: number; max: number }
  | { type: "text"; max_length: number }
  | { type: "choice"; options: string[] }
  | { type: "boolean" };
export type JobInputs = Record<string, number | string | boolean>;
export type ReportCommand =
  | { action: "job_list" }
  | { action: "job_history"; query: string }
  | { action: "job_start"; revision: string; parameters?: JobInputs }
  | { action: "job_cancel"; id: string }
  | { action: "list" | "start" }
  | { action: "cancel"; id: string }
  | { action: "download"; id: string; format: "csv" | "pdf" };
export type CalculationResources = {
  limits: { max_workers: number; queue_depth: number; memory_mib: number; cpu_seconds: number };
  active: number;
  queued: number;
  rejected: number;
};
export type ReportSnapshot = {
  resources?: CalculationResources;
  job_id?: string;
  catalog?: Array<{ id: string; name: string; parameters?: Record<string, JobParameter> }>;
  name: string;
  revision: string;
  jobs: Array<{
    id: string;
    scheduled: boolean;
    origin?: { name: string; revision: string; finished_at: number };
    progress?: number;
    result?: string;
    queued_at: number;
    log: string;
    state: "queued" | "running" | "complete" | "failed" | "cancelled";
    error: string | null;
  }>;
  data: string | null;
};
function reportCommand(value: unknown) {
  if (!isRecord(value)) return false;
  const count = Object.keys(value).length;
  if (value.action === "job_history")
    return count === 2 && typeof value.query === "string" && new TextEncoder().encode(value.query).length <= 128;
  if (value.action === "job_start")
    return typeof value.revision === "string" && (count === 2 ||
      (count === 3 && isJobInputs(value.parameters)));
  if (value.action === "list" || value.action === "start" || value.action === "job_list") return count === 1;
  return (
    typeof value.id === "string" &&
    (((value.action === "cancel" || value.action === "job_cancel") && count === 2) ||
      (value.action === "download" &&
        count === 3 &&
        (value.format === "csv" || value.format === "pdf")))
  );
}
function jobIdentifier(value: unknown): value is string {
  return typeof value === "string" && /^[a-z][a-z0-9_]{0,31}$/.test(value);
}
function isJobInputs(value: unknown): value is JobInputs {
  return isRecord(value) && Object.keys(value).length <= 12 &&
    Object.entries(value).every(([key, input]) => jobIdentifier(key) &&
      (typeof input === "boolean" || Number.isFinite(input) ||
        (typeof input === "string" && [...input].length <= 256)));
}
function jobParameters(value: unknown) {
  if (!isRecord(value) || !Object.keys(value).length || Object.keys(value).length > 12) return false;
  return Object.entries(value).every(([key, field]) => {
    if (!jobIdentifier(key) || !isRecord(field)) return false;
    const count = Object.keys(field).length;
    switch (field.type) {
      case "boolean": return count === 1;
      case "number": return count === 3 && typeof field.min === "number" && typeof field.max === "number" &&
        Number.isFinite(field.min) && Number.isFinite(field.max) && field.min <= field.max;
      case "text": return count === 2 && typeof field.max_length === "number" &&
        Number.isInteger(field.max_length) && field.max_length >= 1 && field.max_length <= 256;
      case "choice": return count === 2 && Array.isArray(field.options) &&
        field.options.length >= 2 && field.options.length <= 16 && new Set(field.options).size === field.options.length &&
        field.options.every((item) => typeof item === "string" && item.trim() && [...item].length <= 48);
      default: return false;
    }
  });
}
function jobCatalog(value: Record<string, unknown>) {
  if (value.catalog === undefined) return value.job_id === undefined;
  const catalog = value.catalog;
  return Array.isArray(catalog) && catalog.length >= 1 && catalog.length <= 8 &&
    catalog.every((item) => isRecord(item) && jobIdentifier(item.id) && typeof item.name === "string" &&
      (item.parameters === undefined || jobParameters(item.parameters))) &&
    new Set(catalog.map((item) => item.id)).size === catalog.length &&
    catalog.some((item) => item.id === value.job_id);
}
function calculationResources(value: unknown): value is CalculationResources {
  if (!isRecord(value) || !isRecord(value.limits)) return false;
  const limits = value.limits;
  const within = (number: unknown, min: number, max: number): number is number =>
    typeof number === "number" && Number.isSafeInteger(number) && number >= min && number <= max;
  return within(limits.max_workers, 1, 17) && within(limits.queue_depth, 1, 4) &&
    within(limits.memory_mib, 64, 256) && within(limits.cpu_seconds, 1, 10) &&
    within(value.active, 0, limits.max_workers) && within(value.queued, 0, 9 * limits.queue_depth + 8) &&
    within(value.rejected, 0, Number.MAX_SAFE_INTEGER);
}
function reportSnapshot(value: unknown) {
  return (
    isRecord(value) &&
    typeof value.name === "string" &&
    typeof value.revision === "string" &&
    jobCatalog(value) &&
    (value.resources === undefined || calculationResources(value.resources)) &&
    (value.data === null || typeof value.data === "string") &&
    Array.isArray(value.jobs) &&
    value.jobs.every(
      (job) =>
        isRecord(job) &&
        typeof job.id === "string" &&
        typeof job.scheduled === "boolean" &&
        (job.origin === undefined ||
          (isRecord(job.origin) &&
            typeof job.origin.name === "string" &&
            typeof job.origin.revision === "string" &&
            Number.isSafeInteger(job.origin.finished_at))) &&
        (job.progress === undefined || (typeof job.progress === "number" && Number.isInteger(job.progress) && job.progress >= 0 && job.progress <= 100)) &&
        (job.result === undefined || (typeof job.result === "string" && job.state === "complete")) &&
        typeof job.log === "string" && Number.isSafeInteger(job.queued_at) &&
        typeof job.state === "string" &&
        ["queued", "running", "complete", "failed", "cancelled"].includes(
          job.state,
        ) &&
        (job.error === null || typeof job.error === "string"),
    )
  );
}
export type SetpointSpec = {
  unit: string;
  min: number;
  max: number;
  scale: number;
  offset: number;
};

export type CommandStatus = {
  kind: "command.status";
  request_id: string;
  action: string;
  outcome: "accepted" | "rejected" | "timeout";
  reason: string;
  requested?: number;
  accepted?: number;
  unit?: string;
};

function validUnit(unit: unknown): unit is string {
  return typeof unit === "string" && unit.length > 0 && unit.trim() === unit &&
    !/\p{Cc}/u.test(unit) && new TextEncoder().encode(unit).length <= 32;
}

function isSetpointSpec(spec: unknown): spec is SetpointSpec {
  return isRecord(spec) && Object.keys(spec).length === 5 && validUnit(spec.unit) &&
    typeof spec.min === "number" && typeof spec.max === "number" && spec.min <= spec.max &&
    Number.isFinite(spec.min) && Number.isFinite(spec.max) &&
    Number.isFinite(spec.scale) && spec.scale !== 0 && Number.isFinite(spec.offset);
}

export type ClientMessage =
  | { kind: "report.request"; job_id?: string; request_id: string; project_id: string; command: ReportCommand }
 | {kind:"project.deploy";request_id:string;project_id:string;action:RevisionAction;version:number;generation:number;application:Application|null}
  | { kind: "project.diagnostics"; request_id: string; project_id: string; version: number; generation: number }
 | {kind:"project.revision";request_id:string;project_id:string;action:RevisionAction;version:number;generation:number;views:View[]|null}
  | { kind: "command.request"; request_id: string; action: string }
  | { kind: "command.lookup"; request_id: string; action: string }
  | { kind: "command.watch"; project_id: string; view_id: string }
  | { kind: "command.setpoint"; request_id: string; action: string; value: number; unit: string; confirmed: boolean }
  | { kind: "auth.login"; username: string; password: string }
  | { kind: "auth.logout" }
  | {
      kind: "alarm.subscribe";
      project_id: string;
      priority_min?: number | null;
      priority_max?: number | null;
    }
  | { kind: "alarm.ack"; alarm_id: string; occurrence_id?: string; note?: string | null }
  | { kind: "script.subscribe"; project_id: string }
  | { kind: "script.unsubscribe"; project_id: string }
  | { kind: "tag.subscribe"; paths: string[] }
  | { kind: "tag.unsubscribe"; paths: string[] }
  | { kind: "tag.write"; path: string; value: TagValue }
  | { kind: "ping" }
  | { kind: "project.subscribe"; project_id: string }
  | { kind: "project.unsubscribe"; project_id: string }
  | { kind: "project.load"; project_id: string }
  | {
      kind: "history.read";
      request_id?: string | null;
      tag_path: string;
      t_start_ms: number;
      t_end_ms: number;
      aggregation: string;
      max_points: number;
    }
  | {
      kind: "project.save_view";
      request_id: string;
      project_id: string;
      base: View | null;
      view: View;
    }
  | {
      kind: "project.save_artifact";
      request_id?: string | null;
      project_id: string;
      artifact: ArtifactRef;
      body: unknown;
    }
  | {
      kind: "project.read_artifact";
      request_id?: string | null;
      project_id: string;
      artifact: ArtifactRef;
    }
  | {
      kind: "project.delete_artifact";
      request_id?: string | null;
      project_id: string;
      artifact: ArtifactRef;
    }
  | {
      kind: "project.export";
      request_id: string;
      project_id: string;
      include_historian: boolean;
      include_alarm_journal: boolean;
    }
  | {
      kind: "project.import";
      request_id: string;
      project_id: string;
      mode: ProjectImportMode;
    }
  | { kind: "view.open"; project_id: string; view_id: string }
  | { kind: "view.close"; project_id: string; view_id: string }
  | { kind: "user.list" }
  | {
      kind: "user.upsert";
      username: string;
      password?: string | null;
      roles: string[];
    }
  | { kind: "user.delete"; user_id: string }
  | { kind: "audit.subscribe"; request_id: string }
  | { kind: "audit.unsubscribe"; request_id: string }
  | { kind: "audit.query"; request_id: string; query: AuditQuery }
  | {
      kind: "script.run";
      request_id?: string | null;
      script_id: string;
      trigger: string;
      args?: unknown;
    };

/** Messages emitted by the gateway to runtime or designer clients. */
export type ServerMessage =
  | ({ kind: "project.diagnostics_result"; request_id: string; project_id: string } & (
      | { report: DiagnosticReport; error: null }
      | { report: null; error: DiagnosticError }
    ))
  | { kind: "report.result"; request_id: string; project_id: string; report: ReportSnapshot | null; error: string | null }
 | {kind:"project.deploy_result";request_id:string;project_id:string;state:RevisionState<Application>|null;error:string|null}
 | {kind:"project.revision_result";request_id:string;project_id:string;state:RevisionState|null;error:string|null}
  | { kind: "command.ready"; project_id: string; view_id: string; request_id: string; actions: string[]; setpoints?: Record<string, SetpointSpec> }
  | CommandStatus
  | { kind: "command.result"; request_id: string; outcome: "accepted" | "rejected" | "timeout"; reason: string }
  | {
      kind: "auth.result";
      session_token?: string | null;
      user_id?: string | null;
      roles: string[];
      error?: string | null;
    }
  | {
      kind: "alarm.event";
      alarm_id: string;
      occurrence_id?: string;
      label: string;
      priority: number;
      state: AlarmState;
      tag_path: string;
      value: TagValue;
      quality: Quality;
      activated_at_ms?: number | null;
      cleared_at_ms?: number | null;
      acknowledged_at_ms?: number | null;
      transitioned_at_ms: number;
      who?: string | null;
      note?: string | null;
      message: string;
    }
  | {
      kind: "tag.update";
      path: string;
      value: TagValue;
      quality: Quality;
      ts: number;
      /** Driver observation or source time for this value in Unix milliseconds. */
      driver_ts_ms?: number;
    }
  | { kind: "pong" }
  | { kind: "error"; code: string; message: string }
  | { kind: "project.snapshot"; project: unknown; version: number }
  | {
      kind: "history.result";
      request_id?: string | null;
      tag_path: string;
      points: HistoryPoint[];
    }
  | {
      kind: "project.changed";
      project_id: string;
      version: number;
      artifact: ArtifactRef;
      action: ChangeAction;
    }
  | {
      kind: "project.save_rejected";
      request_id: string;
      message: string;
    }
  | {
      kind: "project.save_result";
      request_id?: string | null;
      project_id: string;
      version: number;
    }
  | {
      kind: "project.artifact";
      request_id?: string | null;
      project_id: string;
      artifact: ArtifactRef;
      body: unknown;
    }
  | {
      kind: "project.delete_result";
      request_id?: string | null;
      project_id: string;
      artifact: ArtifactRef;
    }
  | {
      kind: "project.export_ready";
      request_id: string;
      download_url: string;
      size_bytes: number;
    }
  | {
      kind: "project.import_progress";
      request_id: string;
      phase: string;
      percent: number;
    }
  | {
      kind: "project.import_result";
      request_id: string;
      ok: boolean;
      error?: string | null;
    }
  | {
      kind: "view.definition";
      project_id: string;
      view_id: string;
      version: number;
      view: View;
    }
  | { kind: "user.list"; users: AuthUser[] }
  | {
      kind: "script.result";
      request_id?: string | null;
      script_id: string;
      result: unknown;
    }
  | {
      kind: "script.error";
      request_id?: string | null;
      script_id: string;
      message: string;
    }
  | {
      kind: "script.event";
      project_id: string;
      script_id: string;
      event_kind: "status" | "log" | "error" | string;
      status?: string | null;
      message?: string | null;
    }
  | { kind: "audit.event"; entry: AuditEntry }
  | {
      kind: "audit.query_result";
      request_id: string;
      entries: AuditEntry[];
      total: number;
    };

/** Return true when `value` is a valid OpenWebHMI tag value envelope. */
export function isTagValue(value: unknown): value is TagValue {
  if (!isRecord(value) || typeof value.type !== "string") {
    return false;
  }

  switch (value.type) {
    case "bool":
      return typeof value.value === "boolean";
    case "int":
    case "real":
      return typeof value.value === "number" && Number.isFinite(value.value);
    case "string":
      return typeof value.value === "string";
    default:
      return false;
  }
}

/** Return true when `value` is one of the stable quality literals. */
export function isQuality(value: unknown): value is Quality {
  return (
    value === "good" ||
    value === "bad" ||
    value === "uncertain" ||
    value === "stale"
  );
}

/** Return true when `value` is a client-to-gateway protocol message. */
export function isClientMessage(value: unknown): value is ClientMessage {
  if (!isRecord(value) || typeof value.kind !== "string") {
    return false;
  }

  switch (value.kind) {
    case "command.watch":
      return Object.keys(value).length === 3 && typeof value.project_id === "string" && typeof value.view_id === "string";
    case "command.setpoint":
      return Object.keys(value).length === 6 && typeof value.request_id === "string" &&
        typeof value.action === "string" && validUnit(value.unit) &&
        Number.isFinite(value.value) && typeof value.confirmed === "boolean";
    case "command.lookup":
    case "command.request":
      return Object.keys(value).length === 3 && typeof value.request_id === "string" && typeof value.action === "string";
    case "auth.login":
      return (
        typeof value.username === "string" &&
        typeof value.password === "string"
      );
    case "auth.logout":
      return true;
    case "alarm.subscribe":
      return (
        typeof value.project_id === "string" &&
        optionalFiniteNumber(value, "priority_min") &&
        optionalFiniteNumber(value, "priority_max")
      );
    case "alarm.ack":
      return (
        typeof value.alarm_id === "string" &&
        validOccurrence(value.occurrence_id) &&
        ("note" in value
          ? value.note === null || typeof value.note === "string"
          : true)
      );
    case "script.subscribe":
    case "script.unsubscribe":
      return typeof value.project_id === "string";
    case "tag.subscribe":
    case "tag.unsubscribe":
      return isStringArray(value.paths);
    case "tag.write":
      return typeof value.path === "string" && isTagValue(value.value);
    case "ping":
      return true;
    case "project.subscribe":
    case "project.unsubscribe":
    case "project.load":
      return typeof value.project_id === "string";
    case "history.read":
      return (
        typeof value.tag_path === "string" &&
        typeof value.t_start_ms === "number" &&
        Number.isFinite(value.t_start_ms) &&
        typeof value.t_end_ms === "number" &&
        Number.isFinite(value.t_end_ms) &&
        typeof value.aggregation === "string" &&
        typeof value.max_points === "number" &&
        Number.isFinite(value.max_points) &&
        ("request_id" in value
          ? value.request_id === null || typeof value.request_id === "string"
          : true)
      );
    case "report.request":
      return (
        (value.job_id === undefined ? Object.keys(value).length === 4 :
          Object.keys(value).length === 5 && jobIdentifier(value.job_id) &&
          isRecord(value.command) && typeof value.command.action === "string" && value.command.action.startsWith("job_")) &&
        typeof value.request_id === "string" &&
        typeof value.project_id === "string" &&
        reportCommand(value.command)
      );
    case "project.deploy":
      return (
        typeof value.request_id === "string" &&
        typeof value.project_id === "string" &&
        revisionToken(value) &&
        (value.action === "stage" ||
        (value.action === "review" && value.application !== null)
          ? isApplication(value.application, value.project_id)
          : (value.action === "review" ||
              value.action === "publish" ||
              value.action === "rollback" ||
              value.action === "discard") &&
            value.application === null)
      );
    case "project.diagnostics":
      return Object.keys(value).length === 5 &&
        typeof value.request_id === "string" &&
        typeof value.project_id === "string" &&
        revisionToken(value);
    case "project.revision":
      return typeof value.request_id==="string" && typeof value.project_id==="string" && revisionToken(value) &&
        (value.action==="stage"?viewSet(value.views):
        (value.action==="review"||value.action==="publish"||value.action==="rollback"||value.action==="discard")&&value.views===null);
    case "project.save_view":
      return typeof value.request_id === "string" && typeof value.project_id === "string" &&
        isView(value.view) && (value.base === null || (isView(value.base) && value.base.id === value.view.id));
    case "project.save_artifact":
      return (
        typeof value.project_id === "string" &&
        isArtifactRef(value.artifact) &&
        ("request_id" in value
          ? value.request_id === null || typeof value.request_id === "string"
          : true)
      );
    case "project.read_artifact":
    case "project.delete_artifact":
      return (
        typeof value.project_id === "string" &&
        isArtifactRef(value.artifact) &&
        ("request_id" in value
          ? value.request_id === null || typeof value.request_id === "string"
          : true)
      );
    case "project.export":
      return (
        typeof value.request_id === "string" &&
        typeof value.project_id === "string" &&
        typeof value.include_historian === "boolean" &&
        typeof value.include_alarm_journal === "boolean"
      );
    case "project.import":
      return (
        typeof value.request_id === "string" &&
        typeof value.project_id === "string" &&
        isProjectImportMode(value.mode)
      );
    case "view.open":
    case "view.close":
      return (
        typeof value.project_id === "string" &&
        typeof value.view_id === "string"
      );
    case "user.list":
      return true;
    case "user.upsert":
      return (
        typeof value.username === "string" &&
        isStringArray(value.roles) &&
        ("password" in value
          ? value.password === null || typeof value.password === "string"
          : true)
      );
    case "user.delete":
      return typeof value.user_id === "string";
    case "audit.subscribe":
    case "audit.unsubscribe":
      return typeof value.request_id === "string";
    case "audit.query":
      return (
        typeof value.request_id === "string" && isAuditQuery(value.query)
      );
    case "script.run":
      return (
        typeof value.script_id === "string" &&
        typeof value.trigger === "string" &&
        ("request_id" in value
          ? value.request_id === null || typeof value.request_id === "string"
          : true)
      );
    default:
      return false;
  }
}

/** Return true when `value` is a gateway-to-client protocol message. */
export function isServerMessage(value: unknown): value is ServerMessage {
  if (!isRecord(value) || typeof value.kind !== "string") {
    return false;
  }

  switch (value.kind) {
    case "command.ready":
      return typeof value.project_id === "string" && typeof value.view_id === "string"
        && typeof value.request_id === "string" && isStringArray(value.actions)
        && (value.setpoints === undefined || (isRecord(value.setpoints) &&
          Object.values(value.setpoints).every(isSetpointSpec)));
    case "command.status":
      return typeof value.request_id === "string" && typeof value.action === "string" &&
        typeof value.reason === "string" &&
        (value.outcome === "accepted" || value.outcome === "rejected" || value.outcome === "timeout") &&
        (value.requested === undefined || Number.isFinite(value.requested)) &&
        (value.accepted === undefined || Number.isFinite(value.accepted)) &&
        (value.unit === undefined || validUnit(value.unit));
    case "command.result":
      return typeof value.request_id === "string" && typeof value.reason === "string"
        && (value.outcome === "accepted" || value.outcome === "rejected" || value.outcome === "timeout");
    case "auth.result":
      return (
        isStringArray(value.roles) &&
        ("session_token" in value
          ? value.session_token === null ||
            typeof value.session_token === "string"
          : true) &&
        ("user_id" in value
          ? value.user_id === null || typeof value.user_id === "string"
          : true) &&
        ("error" in value
          ? value.error === null || typeof value.error === "string"
          : true)
      );
    case "alarm.event":
      return (
        typeof value.alarm_id === "string" &&
        validOccurrence(value.occurrence_id) &&
        typeof value.label === "string" &&
        typeof value.priority === "number" &&
        Number.isFinite(value.priority) &&
        isAlarmState(value.state) &&
        typeof value.tag_path === "string" &&
        isTagValue(value.value) &&
        isQuality(value.quality) &&
        optionalFiniteNumber(value, "activated_at_ms") &&
        optionalFiniteNumber(value, "cleared_at_ms") &&
        optionalFiniteNumber(value, "acknowledged_at_ms") &&
        typeof value.transitioned_at_ms === "number" &&
        Number.isFinite(value.transitioned_at_ms) &&
        ("who" in value
          ? value.who === null || typeof value.who === "string"
          : true) &&
        ("note" in value
          ? value.note === null || typeof value.note === "string"
          : true) &&
        typeof value.message === "string"
      );
    case "tag.update":
      return (
        typeof value.path === "string" &&
        isTagValue(value.value) &&
        isQuality(value.quality) &&
        (value.driver_ts_ms === undefined ||
          (typeof value.driver_ts_ms === "number" &&
            Number.isSafeInteger(value.driver_ts_ms) &&
            value.driver_ts_ms >= 0)) &&
        typeof value.ts === "number" &&
        Number.isFinite(value.ts)
      );
    case "pong":
      return true;
    case "error":
      return typeof value.code === "string" && typeof value.message === "string";
    case "project.snapshot":
      return typeof value.version === "number" && Number.isFinite(value.version);
    case "history.result":
      return (
        typeof value.tag_path === "string" &&
        Array.isArray(value.points) &&
        value.points.every(isHistoryPoint) &&
        ("request_id" in value
          ? value.request_id === null || typeof value.request_id === "string"
          : true)
      );
    case "project.changed":
      return (
        typeof value.project_id === "string" &&
        typeof value.version === "number" &&
        Number.isFinite(value.version) &&
        isArtifactRef(value.artifact) &&
        isChangeAction(value.action)
      );
    case "report.result":
      return (
        typeof value.request_id === "string" &&
        typeof value.project_id === "string" &&
        (value.report === null
          ? typeof value.error === "string"
          : value.error === null && reportSnapshot(value.report))
      );
    case "project.deploy_result": {
      const state = value.state;
      return (
        typeof value.request_id === "string" &&
        typeof value.project_id === "string" &&
        (state === null
          ? typeof value.error === "string"
          : value.error === null &&
            isRecord(state) &&
            revisionToken(state) &&
            typeof state.managed === "boolean" &&
            (state.draft === null ||
              isApplication(state.draft, value.project_id)) &&
            (state.previous === null ||
              isApplication(state.previous, value.project_id)))
      );
    }
    case "project.diagnostics_result":
      return Object.keys(value).length === 5 &&
        typeof value.request_id === "string" &&
        typeof value.project_id === "string" &&
        (value.report === null
          ? value.error === "permission_denied" ||
            value.error === "revision_conflict" ||
            value.error === "unavailable" ||
            value.error === "too_large"
          : value.error === null && diagnosticReport(value.report));
    case "project.revision_result":{
      const state=value.state;
      return typeof value.request_id==="string" && typeof value.project_id==="string" &&
        (state===null?typeof value.error==="string":value.error===null&&isRecord(state)&&revisionToken(state)&&typeof state.managed==="boolean"&&
        (state.draft===null||viewSet(state.draft))&&(state.previous===null||viewSet(state.previous)));
    }
    case "project.save_rejected":
      return typeof value.request_id === "string" && typeof value.message === "string";
    case "project.save_result":
      return (
        typeof value.project_id === "string" &&
        typeof value.version === "number" &&
        Number.isFinite(value.version) &&
        ("request_id" in value
          ? value.request_id === null || typeof value.request_id === "string"
          : true)
      );
    case "project.artifact":
      return (
        typeof value.project_id === "string" &&
        isArtifactRef(value.artifact) &&
        "body" in value &&
        ("request_id" in value
          ? value.request_id === null || typeof value.request_id === "string"
          : true)
      );
    case "project.delete_result":
      return (
        typeof value.project_id === "string" &&
        isArtifactRef(value.artifact) &&
        ("request_id" in value
          ? value.request_id === null || typeof value.request_id === "string"
          : true)
      );
    case "project.export_ready":
      return (
        typeof value.request_id === "string" &&
        typeof value.download_url === "string" &&
        typeof value.size_bytes === "number" &&
        Number.isFinite(value.size_bytes)
      );
    case "project.import_progress":
      return (
        typeof value.request_id === "string" &&
        typeof value.phase === "string" &&
        typeof value.percent === "number" &&
        Number.isFinite(value.percent)
      );
    case "project.import_result":
      return (
        typeof value.request_id === "string" &&
        typeof value.ok === "boolean" &&
        ("error" in value
          ? value.error === null || typeof value.error === "string"
          : true)
      );
    case "view.definition":
      return (
        typeof value.project_id === "string" &&
        typeof value.view_id === "string" &&
        typeof value.version === "number" &&
        Number.isFinite(value.version) &&
        isView(value.view)
      );
    case "user.list":
      return Array.isArray(value.users) && value.users.every(isAuthUser);
    case "script.result":
      return (
        typeof value.script_id === "string" &&
        ("request_id" in value
          ? value.request_id === null || typeof value.request_id === "string"
          : true) &&
        "result" in value
      );
    case "script.error":
      return (
        typeof value.script_id === "string" &&
        typeof value.message === "string" &&
        ("request_id" in value
          ? value.request_id === null || typeof value.request_id === "string"
          : true)
      );
    case "script.event":
      return (
        typeof value.project_id === "string" &&
        typeof value.script_id === "string" &&
        typeof value.event_kind === "string" &&
        ("status" in value
          ? value.status === null || typeof value.status === "string"
          : true) &&
        ("message" in value
          ? value.message === null || typeof value.message === "string"
          : true)
      );
    case "audit.event":
      return isAuditEntry(value.entry);
    case "audit.query_result":
      return (
        typeof value.request_id === "string" &&
        Array.isArray(value.entries) &&
        value.entries.every(isAuditEntry) &&
        typeof value.total === "number" &&
        Number.isFinite(value.total)
      );
    default:
      return false;
  }
}

function isAuditQuery(value: unknown): value is AuditQuery {
  return (
    isRecord(value) &&
    optionalFiniteNumber(value, "from_ts_ms") &&
    optionalFiniteNumber(value, "to_ts_ms") &&
    ("user" in value
      ? value.user === null || typeof value.user === "string"
      : true) &&
    isStringArray(value.kinds) &&
    typeof value.limit === "number" &&
    Number.isFinite(value.limit) &&
    typeof value.offset === "number" &&
    Number.isFinite(value.offset)
  );
}

function isAuditEntry(value: unknown): value is AuditEntry {
  return (
    isRecord(value) &&
    typeof value.id === "number" &&
    Number.isFinite(value.id) &&
    typeof value.ts_ms === "number" &&
    Number.isFinite(value.ts_ms) &&
    ("user" in value
      ? value.user === null || typeof value.user === "string"
      : true) &&
    ("session_id" in value
      ? value.session_id === null || typeof value.session_id === "string"
      : true) &&
    ("source_ip" in value
      ? value.source_ip === null || typeof value.source_ip === "string"
      : true) &&
    typeof value.kind === "string" &&
    "payload" in value
  );
}

function isAuthUser(value: unknown): value is AuthUser {
  return (
    isRecord(value) &&
    typeof value.id === "string" &&
    typeof value.username === "string" &&
    isStringArray(value.roles)
  );
}

function isAlarmState(value: unknown): value is AlarmState {
  return (
    value === "clear" ||
    value === "active" ||
    value === "acked" ||
    value === "cleared"
  );
}

function validOccurrence(value: unknown): boolean {
  return value === undefined || (typeof value === "string" && value.trim().length > 0);
}

/** Legacy frames can only distinguish definitions. Keep their keys separate. */
export function alarmEventKey(event: { alarm_id: string; occurrence_id?: string }): string {
  return JSON.stringify([event.alarm_id, event.occurrence_id]);
}

function optionalFiniteNumber(
  value: Record<string, unknown>,
  key: string,
): boolean {
  return key in value
    ? value[key] === null ||
        (typeof value[key] === "number" && Number.isFinite(value[key]))
    : true;
}

function isHistoryPoint(value: unknown): value is HistoryPoint {
  return (
    isRecord(value) &&
    typeof value.ts_ms === "number" &&
    Number.isFinite(value.ts_ms) &&
    isTagValue(value.value) &&
    isQuality(value.quality)
  );
}

export function isView(value: unknown): value is View {
  return (
    isRecord(value) &&
    typeof value.id === "string" &&
    typeof value.title === "string" &&
    ("allowedRoles" in value
      ? value.allowedRoles === null || isStringArray(value.allowedRoles)
      : true) &&
    typeof value.schema_version === "number" &&
    isComponentNode(value.root)
  );
}

function isComponentNode(value: unknown): value is ComponentNode {
  return (
    isRecord(value) &&
    typeof value.id === "string" &&
    typeof value.kind === "string" &&
    Array.isArray(value.bindings) &&
    value.bindings.every(isBinding) &&
    Array.isArray(value.children) &&
    value.children.every(isComponentNode) &&
    "props" in value
  );
}

function isBinding(value: unknown): value is Binding {
  return (
    isRecord(value) &&
    typeof value.prop === "string" &&
    isBindingSource(value.source)
  );
}

function isBindingSource(value: unknown): value is BindingSource {
  if (!isRecord(value) || typeof value.kind !== "string") {
    return false;
  }
  switch (value.kind) {
    case "tag":
      return typeof value.path === "string";
    case "expression":
      return typeof value.code === "string";
    case "constant":
      return "value" in value;
    default:
      return false;
  }
}

function isArtifactRef(value: unknown): value is ArtifactRef {
  if (!isRecord(value) || typeof value.kind !== "string") {
    return false;
  }
  switch (value.kind) {
    case "project_meta":
    case "tags":
    case "alarms":
    case "theme":
      return true;
    case "view":
    case "script":
    case "script_source":
      return typeof value.id === "string";
    default:
      return false;
  }
}

function isChangeAction(value: unknown): value is ChangeAction {
  return value === "created" || value === "updated" || value === "deleted";
}

function isProjectImportMode(value: unknown): value is ProjectImportMode {
  return value === "replace" || value === "merge";
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function isStringArray(value: unknown): value is string[] {
  return Array.isArray(value) && value.every((item) => typeof item === "string");
}
