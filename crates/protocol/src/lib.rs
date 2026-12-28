//! OpenWebHMI wire protocol types.
//!
//! All messages exchanged between the gateway and TS clients are JSON envelopes
//! with a `kind` discriminator. See `docs/architecture.md` §4.3.
//!
//! The TS counterpart of these types lives in `packages/protocol-ts`. Until
//! `ts-rs` (or `specta`) is wired in, the TS side is hand-maintained and
//! covered by integration tests.

#![deny(missing_docs)]

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub mod widget_io;

pub use openwebhmi_project_store::{
    Application, ArtifactKind, ChangeAction, RevisionAction, RevisionState, View,
};
pub use widget_io::{ExportedWidget, ExportedWidgetChild};

macro_rules! string_newtype {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(String);

        impl $name {
            /// Construct from any string-like input.
            pub fn new(value: impl Into<String>) -> Self {
                Self(value.into())
            }

            /// Borrow the underlying string slice.
            pub fn as_str(&self) -> &str {
                &self.0
            }

            /// Consume and return the underlying string.
            pub fn into_string(self) -> String {
                self.0
            }
        }

        impl From<&str> for $name {
            fn from(value: &str) -> Self {
                Self(value.to_owned())
            }
        }

        impl From<String> for $name {
            fn from(value: String) -> Self {
                Self(value)
            }
        }

        impl From<&String> for $name {
            fn from(value: &String) -> Self {
                Self(value.clone())
            }
        }

        impl From<&$name> for $name {
            fn from(value: &$name) -> Self {
                value.clone()
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                &self.0
            }
        }

        impl std::borrow::Borrow<str> for $name {
            fn borrow(&self) -> &str {
                &self.0
            }
        }

        impl std::ops::Deref for $name {
            type Target = str;

            fn deref(&self) -> &Self::Target {
                &self.0
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                self.0.fmt(f)
            }
        }
    };
}

string_newtype! {
    /// Fully qualified path to a tag in the runtime, for example `rockwell-1/Pressure`.
    ///
    /// Wire format is a transparent JSON string.
    TagPath
}

string_newtype! {
    /// Project-local driver instance id, for example `rockwell-1`.
    ///
    /// Wire format is a transparent JSON string.
    DriverId
}

/// User record exposed to administrator clients.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthUser {
    /// Stable user id.
    pub id: String,
    /// Login username.
    pub username: String,
    /// Built-in role names.
    pub roles: Vec<String>,
}

/// Alarm state in the wire protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AlarmState {
    /// Clear.
    Clear,
    /// Active and unacknowledged.
    Active,
    /// Active and acknowledged.
    Acked,
    /// Cleared after an active/acked transition.
    Cleared,
}

/// A historical tag sample returned by `history.result`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HistoryPoint {
    /// Unix epoch milliseconds.
    pub ts_ms: u64,
    /// Historical value.
    pub value: TagValue,
    /// Historical quality.
    pub quality: Quality,
}

/// Audit query filter sent over the wire.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct AuditQuery {
    /// Inclusive lower timestamp bound.
    pub from_ts_ms: Option<u64>,
    /// Inclusive upper timestamp bound.
    pub to_ts_ms: Option<u64>,
    /// Actor username filter.
    pub user: Option<String>,
    /// Event kinds, empty for all.
    #[serde(default)]
    pub kinds: Vec<String>,
    /// Maximum entries.
    pub limit: usize,
    /// Offset into matching entries.
    pub offset: usize,
}

/// Audit entry sent to clients.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AuditEntry {
    /// Entry id.
    pub id: u64,
    /// Unix epoch milliseconds.
    pub ts_ms: u64,
    /// Actor username.
    pub user: Option<String>,
    /// Session id.
    pub session_id: Option<String>,
    /// Source peer address.
    pub source_ip: Option<String>,
    /// Previous audit-entry hash as lowercase hex.
    pub prev_hash: Option<String>,
    /// This audit-entry hash as lowercase hex.
    pub hash: String,
    /// Event kind name.
    pub kind: String,
    /// Event payload.
    pub payload: serde_json::Value,
}

/// Backup import mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectImportMode {
    /// Replace artifacts present in the archive.
    Replace,
    /// Merge archive artifacts into the target project.
    Merge,
}

/// A tag's current value.
///
/// The runtime carries quality + timestamp alongside this value via
/// [`crate::ServerMessage::TagUpdate`].
///
/// This enum is intentionally exhaustive: adding a variant changes the v1 JSON
/// schema and should force callers to review value handling.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "lowercase")]
pub enum TagValue {
    /// Boolean.
    Bool(bool),
    /// Signed 64-bit integer.
    Int(i64),
    /// 64-bit float.
    Real(f64),
    /// UTF-8 string.
    String(String),
}

/// Quality of a tag value, OPC UA–style.
///
/// This enum is intentionally exhaustive: the v1 wire schema treats these as
/// the bounded quality states clients must handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    /// Trustworthy.
    Good,
    /// Untrustworthy (e.g. driver disconnected).
    Bad,
    /// Trust degraded but not invalidated (e.g. reconnect in progress).
    Uncertain,
    /// Last good value, but the source has not refreshed within its expected window.
    Stale,
}

/// One single-use command offer issued for an open view.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandRequest {
    /// Server-issued single-use identifier.
    pub request_id: String,
    /// Server-configured equipment action.
    pub action: String,
}

/// Trusted engineering limits. Raw Real = engineering value * scale + offset.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetpointSpec {
    /// Engineering unit.
    pub unit: String,
    /// Inclusive engineering minimum.
    pub min: f64,
    /// Inclusive engineering maximum.
    pub max: f64,
    /// Nonzero conversion factor.
    pub scale: f64,
    /// Raw zero offset.
    pub offset: f64,
}

/// Explicitly confirmed numeric request using a server-issued offer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetpointRequest {
    /// Single-use offer.
    pub request_id: String,
    /// Equipment-qualified action.
    pub action: String,
    /// Engineering value.
    pub value: f64,
    /// Displayed engineering unit.
    pub unit: String,
    /// Client confirmation, independent of authorization.
    pub confirmed: bool,
}

/// Read-only subscription to decisions on an open view.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandWatch {
    /// Open project.
    pub project_id: String,
    /// Open view.
    pub view_id: String,
}

/// Correlated command decision. Actual state always comes from independent feedback.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CommandStatus {
    /// Original request.
    pub request_id: String,
    /// Configured action.
    pub action: String,
    /// Driver outcome.
    pub outcome: CommandOutcome,
    /// Decision code.
    pub reason: String,
    /// Requested engineering value, if numeric.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requested: Option<f64>,
    /// Engineering value acknowledged by the driver.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accepted: Option<f64>,
    /// Engineering unit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
}

/// Driver acknowledgement, never machine feedback.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CommandOutcome {
    /// Driver reported write completion.
    Accepted,
    /// Command was denied or dispatch failed.
    Rejected,
    /// Completion is unknown. Do not retry automatically.
    Timeout,
}

/// A report operation on the active, verified release.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportRequest {
    /// Stable application job identifier. Omitted for reports and legacy jobs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job_id: Option<String>,
    /// Client correlation ID.
    pub request_id: String,
    /// Active project ID.
    pub project_id: String,
    /// Requested operation.
    pub command: ReportCommand,
}

/// Report operations never accept source code, host paths or caller identity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum ReportCommand {
    /// List private runs of the configured application job.
    JobList {},
    /// Search this caller's retained terminal runs across releases.
    JobHistory {
        /// Literal substring, empty to list recent runs.
        query: String,
    },
    /// Start an application job on the reviewed release.
    JobStart {
        /// Expected active release.
        revision: String,
        /// Operator inputs checked against the selected definition before acceptance.
        #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
        parameters: serde_json::Map<String, serde_json::Value>,
    },
    /// Cancel a caller-owned application run.
    JobCancel {
        /// Gateway-issued run ID.
        id: String,
    },
    /// List visible jobs.
    List {},
    /// Invoke the configured report.
    Start {},
    /// Stop one outstanding run.
    Cancel {
        /// Gateway-issued job ID.
        id: String,
    },
    /// Fetch one completed artifact.
    Download {
        /// Gateway-issued job ID.
        id: String,
        /// Requested encoding.
        format: ReportFormat,
    },
}

/// Available document encodings.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReportFormat {
    /// Comma-separated text.
    Csv,
    /// Printable ASCII PDF.
    Pdf,
}

/// Lifecycle of one invocation.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportState {
    /// Waiting for capacity.
    Queued,
    /// Computing a result.
    Running,
    /// Artifacts available.
    Complete,
    /// Worker failed or exceeded its deadline.
    Failed,
    /// Explicitly stopped.
    Cancelled,
}

/// Original deployment and completion time of a retained run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JobOrigin {
    /// Job title at invocation.
    pub name: String,
    /// Verified source revision at invocation.
    pub revision: String,
    /// Unix seconds at completion or interruption recovery.
    pub finished_at: u64,
}

/// Visible status for a single invocation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportJob {
    /// Present on historical results only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<JobOrigin>,
    /// Application completion percentage. Only successful results reach 100.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<u8>,
    /// Private text result for a completed application job.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<String>,
    /// Gateway-issued job ID.
    pub id: String,
    /// Service invocation rather than a user invocation.
    pub scheduled: bool,
    /// UTC queue time in Unix seconds.
    pub queued_at: u64,
    /// Bounded diagnostic output from this run.
    pub log: String,
    /// Current status.
    pub state: ReportState,
    /// Bounded failure description.
    pub error: Option<String>,
}

/// Required input declared by a reviewed application job.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum JobParameter {
    /// Finite measurement with inclusive bounds.
    Number {
        /// Lowest valid value.
        min: f64,
        /// Highest valid value.
        max: f64,
    },
    /// Nonblank single-line text.
    Text {
        /// Maximum Unicode scalar count.
        max_length: usize,
    },
    /// Explicit true or false.
    Boolean,
    /// One exact member of a fixed list.
    Choice {
        /// Permitted values in display order.
        options: Vec<String>,
    },
}

/// One job the authenticated caller can invoke.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JobDefinition {
    /// Stable key from the verified manifest.
    pub id: String,
    /// User-facing title.
    pub name: String,
    /// Required inputs keyed by stable field name.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub parameters: std::collections::BTreeMap<String, JobParameter>,
}

/// Reviewed project policy for application and report workers.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CalculationLimits {
    /// Concurrent calculations across the project.
    pub max_workers: usize,
    /// Pending requests allowed per definition.
    pub queue_depth: usize,
    /// Maximum virtual address space per worker in MiB.
    pub memory_mib: u32,
    /// CPU time allowance per worker process.
    pub cpu_seconds: u32,
}

/// Administrator view of calculation capacity for the active release.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CalculationResources {
    /// Configured budgets.
    pub limits: CalculationLimits,
    /// Slots currently occupied.
    pub active: usize,
    /// Pending requests across all calculation queues.
    pub queued: usize,
    /// Requests rejected due to a full queue since activation.
    pub rejected: u64,
}

/// Current reports visible to an authenticated user.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportSnapshot {
    /// Aggregate capacity, omitted for non-administrators.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resources: Option<CalculationResources>,
    /// Selected job for application requests.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job_id: Option<String>,
    /// Job choices filtered to the current caller's roles.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub catalog: Vec<JobDefinition>,
    /// Configured report name.
    pub name: String,
    /// Verified release revision.
    pub revision: String,
    /// Newest invocation first.
    pub jobs: Vec<ReportJob>,
    /// ASCII file contents for download requests only.
    pub data: Option<String>,
}

/// Numeric observations for an authorized project revision, ordered by driver ID and tag path.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiagnosticReport {
    /// Active project version.
    pub version: u64,
    /// Editor generation, including unpublished changes.
    pub generation: u64,
    /// Gateway observation time since the Unix epoch.
    pub observed_at_ms: u64,
    /// Supervised driver sessions, when available.
    pub drivers: Option<Vec<bool>>,
    /// Configured signals, when the tag engine is available.
    pub signals: Option<Vec<SignalDiagnostic>>,
    /// Observed script error events since listener startup, if continuously monitored.
    pub script_failures: Option<u64>,
}

/// Quality history without tag values or paths.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignalDiagnostic {
    /// Last recorded quality, absent before first observation.
    pub quality: Option<Quality>,
    /// Changes since the first observation of this path.
    pub changes: u64,
}

/// Messages from a client to the gateway.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
#[non_exhaustive]
pub enum ClientMessage {
    /// Authenticated report operation.
    #[serde(rename = "report.request")]
    ReportRequest(ReportRequest),
    /// Request a server-defined action without specifying a tag or value.
    #[serde(rename = "command.request")]
    CommandRequest(CommandRequest),
    /// Submit a bounded numeric command.
    #[serde(rename = "command.setpoint")]
    CommandSetpoint(SetpointRequest),
    /// Retrieve a decision without dispatching.
    #[serde(rename = "command.lookup")]
    CommandLookup(CommandRequest),
    /// Follow decisions for actions on a visible view.
    #[serde(rename = "command.watch")]
    CommandWatch(CommandWatch),
    /// Authenticate with username/password credentials.
    #[serde(rename = "auth.login")]
    AuthLogin {
        /// Username.
        username: String,
        /// Plaintext password sent over TLS in production.
        password: String,
    },
    /// End the current client-side session.
    #[serde(rename = "auth.logout")]
    AuthLogout,
    /// Subscribe to alarm events.
    #[serde(rename = "alarm.subscribe")]
    AlarmSubscribe {
        /// Project id.
        project_id: String,
        /// Minimum priority, inclusive.
        #[serde(default)]
        priority_min: Option<u8>,
        /// Maximum priority, inclusive.
        #[serde(default)]
        priority_max: Option<u8>,
    },
    /// Acknowledge an alarm.
    #[serde(rename = "alarm.ack")]
    AlarmAck {
        /// Alarm id.
        alarm_id: String,
        /// Exact occurrence displayed to the operator. Legacy requests decode for explicit rejection.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        occurrence_id: Option<String>,
        /// Optional note.
        #[serde(default)]
        note: Option<String>,
    },
    /// Subscribe to script lifecycle/log/error events.
    #[serde(rename = "script.subscribe")]
    ScriptSubscribe {
        /// Project id.
        project_id: String,
    },
    /// Unsubscribe from script lifecycle/log/error events.
    #[serde(rename = "script.unsubscribe")]
    ScriptUnsubscribe {
        /// Project id.
        project_id: String,
    },
    /// Subscribe to live updates for one or more tag paths.
    #[serde(rename = "tag.subscribe")]
    TagSubscribe {
        /// Tag paths in `provider/path/with/slashes` form.
        paths: Vec<TagPath>,
    },
    /// Unsubscribe from previously-subscribed tag paths.
    #[serde(rename = "tag.unsubscribe")]
    TagUnsubscribe {
        /// Tag paths to unsubscribe from.
        paths: Vec<TagPath>,
    },
    /// Write one tag through its owning driver.
    ///
    /// Writes are serialized by the gateway's per-driver command queue;
    /// concurrent writes to the same tag are last-write-wins. A successful
    /// write has no separate acknowledgement in v1; the next
    /// [`ServerMessage::TagUpdate`] publishes the resulting value.
    #[serde(rename = "tag.write")]
    TagWrite {
        /// Full tag path including provider.
        path: TagPath,
        /// Value to write.
        value: TagValue,
    },
    /// Liveness ping. Gateway responds with [`ServerMessage::Pong`].
    #[serde(rename = "ping")]
    Ping,
    /// Subscribe to project change events.
    #[serde(rename = "project.subscribe")]
    ProjectSubscribe {
        /// Project id.
        project_id: String,
    },
    /// Unsubscribe from project change events.
    #[serde(rename = "project.unsubscribe")]
    ProjectUnsubscribe {
        /// Project id.
        project_id: String,
    },
    /// Load a project snapshot.
    #[serde(rename = "project.load")]
    ProjectLoad {
        /// Project id.
        project_id: String,
    },
    /// Read historical samples for one tag.
    #[serde(rename = "history.read")]
    HistoryRead {
        /// Optional request id echoed in the result.
        #[serde(default)]
        request_id: Option<String>,
        /// Tag path to query.
        tag_path: TagPath,
        /// Inclusive start time in Unix epoch milliseconds.
        t_start_ms: u64,
        /// Inclusive end time in Unix epoch milliseconds.
        t_end_ms: u64,
        /// Aggregation name.
        aggregation: String,
        /// Maximum points to return.
        max_points: u32,
    },
    /// Review or update the running project's complete application.
    #[serde(rename = "project.deploy")]
    ProjectDeploy {
        /// Client correlation id.
        request_id: String,
        /// Running project identifier.
        project_id: String,
        /// Requested transition.
        action: RevisionAction,
        /// Expected active version.
        version: u64,
        /// Expected editor generation.
        generation: u64,
        /// Schema 1 application on stage or optional review preflight. Parsed after authentication.
        application: Option<serde_json::Value>,
    },
    /// Collect a bounded read-only report for one pinned project.
    #[serde(rename = "project.diagnostics")]
    ProjectDiagnostics {
        /// Client correlation id.
        request_id: String,
        /// Selected project.
        project_id: String,
        /// Expected active version.
        version: u64,
        /// Expected editor generation.
        generation: u64,
    },
    /// Review or update the versioned view set.
    #[serde(rename = "project.revision")]
    ProjectRevision {
        /// Client correlation id.
        request_id: String,
        /// Project identifier.
        project_id: String,
        /// Requested transition.
        action: RevisionAction,
        /// Expected active version.
        version: u64,
        /// Expected editor generation.
        generation: u64,
        /// Complete set for stage only.
        views: Option<Vec<View>>,
    },
    /// Save an editable screen only if its source still matches.
    #[serde(rename = "project.save_view")]
    ProjectSaveView {
        /// Client correlation id.
        request_id: String,
        /// Project identifier.
        project_id: String,
        /// Last accepted screen, or null for creation.
        base: Option<Box<View>>,
        /// Proposed replacement.
        view: Box<View>,
    },
    /// Save a single project artifact.
    #[serde(rename = "project.save_artifact")]
    ProjectSaveArtifact {
        /// Optional request id echoed in save result.
        #[serde(default)]
        request_id: Option<String>,
        /// Project id.
        project_id: String,
        /// Artifact to save.
        artifact: ArtifactKind,
        /// Artifact body.
        body: serde_json::Value,
    },
    /// Read a single project artifact.
    #[serde(rename = "project.read_artifact")]
    ProjectReadArtifact {
        /// Optional request id echoed in artifact result.
        #[serde(default)]
        request_id: Option<String>,
        /// Project id.
        project_id: String,
        /// Artifact to read.
        artifact: ArtifactKind,
    },
    /// Delete a single project artifact.
    #[serde(rename = "project.delete_artifact")]
    ProjectDeleteArtifact {
        /// Optional request id echoed in delete result.
        #[serde(default)]
        request_id: Option<String>,
        /// Project id.
        project_id: String,
        /// Artifact to delete.
        artifact: ArtifactKind,
    },
    /// Request creation of a one-shot project backup download.
    #[serde(rename = "project.export")]
    ProjectExport {
        /// Request id echoed in the result.
        request_id: String,
        /// Project id.
        project_id: String,
        /// Include historian snapshot.
        include_historian: bool,
        /// Include alarm journal snapshot.
        include_alarm_journal: bool,
    },
    /// Request project import using the HTTP restore side-channel.
    #[serde(rename = "project.import")]
    ProjectImport {
        /// Request id echoed in progress/result events.
        request_id: String,
        /// Project id.
        project_id: String,
        /// Import conflict mode.
        mode: ProjectImportMode,
    },
    /// Open a view and request its current definition.
    #[serde(rename = "view.open")]
    ViewOpen {
        /// Project id.
        project_id: String,
        /// View id.
        view_id: String,
    },
    /// Close a view.
    #[serde(rename = "view.close")]
    ViewClose {
        /// Project id.
        project_id: String,
        /// View id.
        view_id: String,
    },
    /// List local users.
    #[serde(rename = "user.list")]
    UserList,
    /// Create or update a local user.
    #[serde(rename = "user.upsert")]
    UserUpsert {
        /// Username to create or update.
        username: String,
        /// Optional new password. Required for new users.
        #[serde(default)]
        password: Option<String>,
        /// Built-in role names.
        roles: Vec<String>,
    },
    /// Delete a local user.
    #[serde(rename = "user.delete")]
    UserDelete {
        /// User id.
        user_id: String,
    },
    /// Subscribe to audit events.
    #[serde(rename = "audit.subscribe")]
    AuditSubscribe {
        /// Request/subscription id.
        request_id: String,
    },
    /// Unsubscribe from audit events.
    #[serde(rename = "audit.unsubscribe")]
    AuditUnsubscribe {
        /// Request/subscription id.
        request_id: String,
    },
    /// Query audit entries.
    #[serde(rename = "audit.query")]
    AuditQuery {
        /// Request id echoed in the result.
        request_id: String,
        /// Query filter.
        query: AuditQuery,
    },
    /// Run a script entry point from the designer.
    #[serde(rename = "script.run")]
    ScriptRun {
        /// Optional request id echoed in the result.
        #[serde(default)]
        request_id: Option<String>,
        /// Script id.
        script_id: String,
        /// Trigger or entry point name.
        trigger: String,
        /// JSON arguments.
        #[serde(default)]
        args: serde_json::Value,
    },
}

/// Messages from the gateway to a client.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
#[non_exhaustive]
pub enum ServerMessage {
    /// Correlated report result.
    #[serde(rename = "report.result")]
    ReportResult {
        /// Client correlation ID.
        request_id: String,
        /// Requested project.
        project_id: String,
        /// Visible report state on success.
        report: Option<ReportSnapshot>,
        /// Rejection reason.
        error: Option<String>,
    },
    /// Actions available on the current connection and view.
    #[serde(rename = "command.ready")]
    CommandReady {
        /// Active project.
        project_id: String,
        /// Authorized view.
        view_id: String,
        /// Identifier valid for one request.
        request_id: String,
        /// Authorized action identifiers.
        actions: Vec<String>,
        /// Authorized numeric actions and their trusted conversion parameters.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        setpoints: BTreeMap<String, SetpointSpec>,
    },
    /// Live or recovered command decision.
    #[serde(rename = "command.status")]
    CommandStatus(CommandStatus),
    /// Terminal command result.
    #[serde(rename = "command.result")]
    CommandResult {
        /// Request correlation identifier.
        request_id: String,
        /// Driver or authorization outcome.
        outcome: CommandOutcome,
        /// Stable result code.
        reason: String,
    },
    /// Authentication result.
    #[serde(rename = "auth.result")]
    AuthResult {
        /// JWT session token, or `None` on failure.
        session_token: Option<String>,
        /// User id, or `None` on failure.
        user_id: Option<String>,
        /// Built-in role names.
        roles: Vec<String>,
        /// Error message, or `None` on success.
        error: Option<String>,
    },
    /// Alarm transition event.
    #[serde(rename = "alarm.event")]
    AlarmEvent {
        /// Alarm id.
        alarm_id: String,
        /// Stable identity of the individual trip.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        occurrence_id: Option<String>,
        /// First good normal reading, independent of operator acknowledgment.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cleared_at_ms: Option<u64>,
        /// Committed operator acknowledgment time.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        acknowledged_at_ms: Option<u64>,
        /// Label.
        label: String,
        /// Priority.
        priority: u8,
        /// State.
        state: AlarmState,
        /// Tag path.
        tag_path: TagPath,
        /// Current value.
        value: TagValue,
        /// Current quality.
        quality: Quality,
        /// Activation timestamp.
        activated_at_ms: Option<u64>,
        /// Transition timestamp.
        transitioned_at_ms: u64,
        /// Actor.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        who: Option<String>,
        /// Optional note.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note: Option<String>,
        /// Rendered message.
        message: String,
    },
    /// A tag's value has changed (or its first value is being delivered after subscribe).
    #[serde(rename = "tag.update")]
    TagUpdate {
        /// Full tag path including provider.
        path: TagPath,
        /// Current value.
        value: TagValue,
        /// Current quality.
        quality: Quality,
        /// Unix epoch milliseconds when the value was published.
        ts: u64,
        /// Unix milliseconds from the driver for the retained value, when available.
        /// Depending on the adapter this can be source time or driver observation time.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        driver_ts_ms: Option<u64>,
    },
    /// Liveness response to [`ClientMessage::Ping`].
    #[serde(rename = "pong")]
    Pong,
    /// A protocol-level error.
    #[serde(rename = "error")]
    Error {
        /// Stable machine-readable error code.
        code: String,
        /// Human-readable message.
        message: String,
    },
    /// Full project snapshot.
    #[serde(rename = "project.snapshot")]
    ProjectSnapshot {
        /// Project JSON payload.
        project: serde_json::Value,
        /// Project version.
        version: u64,
    },
    /// Historical points for one tag.
    #[serde(rename = "history.result")]
    HistoryResult {
        /// Optional request id from the read request.
        request_id: Option<String>,
        /// Tag path queried.
        tag_path: TagPath,
        /// Returned points.
        points: Vec<HistoryPoint>,
    },
    /// Project artifact changed.
    #[serde(rename = "project.changed")]
    ProjectChanged {
        /// Project id.
        project_id: String,
        /// Project version.
        version: u64,
        /// Changed artifact.
        artifact: ArtifactKind,
        /// Change action.
        action: ChangeAction,
    },
    /// Result of an application deployment operation.
    #[serde(rename = "project.deploy_result")]
    ProjectDeployResult {
        /// Client correlation id.
        request_id: String,
        /// Running project identifier.
        project_id: String,
        /// Complete deployment state on success.
        state: Option<Box<RevisionState<Application>>>,
        /// Reason for rejection on failure.
        error: Option<String>,
    },
    /// Read-only observations or a fixed rejection code.
    #[serde(rename = "project.diagnostics_result")]
    ProjectDiagnosticsResult {
        /// Client correlation id.
        request_id: String,
        /// Selected project.
        project_id: String,
        /// Present only for an authorized matching revision.
        report: Option<DiagnosticReport>,
        /// Fixed rejection code.
        error: Option<String>,
    },
    /// Result of a versioned view operation.
    #[serde(rename = "project.revision_result")]
    ProjectRevisionResult {
        /// Client correlation id.
        request_id: String,
        /// Project identifier.
        project_id: String,
        /// Current editor state on success.
        state: Option<RevisionState>,
        /// Rejection reason on failure.
        error: Option<String>,
    },
    /// Result of a project artifact save.
    #[serde(rename = "project.save_result")]
    ProjectSaveResult {
        /// Optional request id echoed from client.
        request_id: Option<String>,
        /// Project id.
        project_id: String,
        /// New project version.
        version: u64,
    },
    /// Rejection of a conditional artifact write.
    #[serde(rename = "project.save_rejected")]
    ProjectSaveRejected {
        /// Request that failed without a save receipt.
        request_id: String,
        /// Diagnostic for the author.
        message: String,
    },
    /// Body of a project artifact read.
    #[serde(rename = "project.artifact")]
    ProjectArtifact {
        /// Optional request id echoed from client.
        request_id: Option<String>,
        /// Project id.
        project_id: String,
        /// Artifact read.
        artifact: ArtifactKind,
        /// Artifact body, or `null` when missing.
        body: serde_json::Value,
    },
    /// Result of a project artifact delete.
    #[serde(rename = "project.delete_result")]
    ProjectDeleteResult {
        /// Optional request id echoed from client.
        request_id: Option<String>,
        /// Project id.
        project_id: String,
        /// Artifact deleted.
        artifact: ArtifactKind,
    },
    /// Backup archive is ready for HTTP download.
    #[serde(rename = "project.export_ready")]
    ProjectExportReady {
        /// Request id.
        request_id: String,
        /// One-shot download URL.
        download_url: String,
        /// Archive size in bytes.
        size_bytes: u64,
    },
    /// Restore progress update.
    #[serde(rename = "project.import_progress")]
    ProjectImportProgress {
        /// Request id.
        request_id: String,
        /// Current phase.
        phase: String,
        /// Completion estimate, 0-100.
        percent: u8,
    },
    /// Restore completion result.
    #[serde(rename = "project.import_result")]
    ProjectImportResult {
        /// Request id.
        request_id: String,
        /// Whether import completed.
        ok: bool,
        /// Error text when `ok` is false.
        error: Option<String>,
    },
    /// View definition for an opened view.
    #[serde(rename = "view.definition")]
    ViewDefinition {
        /// Project id.
        project_id: String,
        /// View id.
        view_id: String,
        /// Project version that produced this view.
        version: u64,
        /// View schema.
        view: View,
    },
    /// Local user list.
    #[serde(rename = "user.list")]
    UserList {
        /// Users visible to administrators.
        users: Vec<AuthUser>,
    },
    /// Script run completed.
    #[serde(rename = "script.result")]
    ScriptResult {
        /// Optional request id from the run request.
        request_id: Option<String>,
        /// Script id.
        script_id: String,
        /// Result payload.
        result: serde_json::Value,
    },
    /// Script run failed.
    #[serde(rename = "script.error")]
    ScriptError {
        /// Optional request id from the run request.
        request_id: Option<String>,
        /// Script id.
        script_id: String,
        /// Error message.
        message: String,
    },
    /// Streaming script lifecycle/log/error event.
    #[serde(rename = "script.event")]
    ScriptEvent {
        /// Project id.
        project_id: String,
        /// Script id.
        script_id: String,
        /// Event kind: `status`, `log`, or `error`.
        event_kind: String,
        /// Optional status value for `status` events.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        status: Option<String>,
        /// Optional message for `log` and `error` events.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<String>,
    },
    /// Live audit event.
    #[serde(rename = "audit.event")]
    AuditEvent {
        /// Audit entry.
        entry: AuditEntry,
    },
    /// Audit query result.
    #[serde(rename = "audit.query_result")]
    AuditQueryResult {
        /// Request id.
        request_id: String,
        /// Matching entries.
        entries: Vec<AuditEntry>,
        /// Total matches before pagination.
        total: u64,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use openwebhmi_project_store::{Binding, BindingSource, Component};

    #[test]
    fn report_grants_cannot_be_supplied_by_clients() {
        let frame = serde_json::json!({"kind":"report.request","request_id":"abc","project_id":"station","command":{"action":"start"}});
        let message: ClientMessage = serde_json::from_value(frame.clone()).unwrap();
        assert_eq!(serde_json::to_value(message).unwrap(), frame);
        let mut named = frame.clone();
        named["command"] = serde_json::json!({"action":"job_list"});
        named["job_id"] = serde_json::json!("quality");
        let decoded: ClientMessage = serde_json::from_value(named.clone()).unwrap();
        assert_eq!(serde_json::to_value(decoded).unwrap(), named);
        let mut history = frame.clone();
        history["command"] = serde_json::json!({"action":"job_history","query":"failed"});
        assert!(serde_json::from_value::<ClientMessage>(history.clone()).is_ok());
        history["command"]["owner"] = serde_json::json!("admin");
        assert!(serde_json::from_value::<ClientMessage>(history).is_err());
        let mut invocation = frame.clone();
        invocation["command"] = serde_json::json!({"action":"job_start","revision":"one"});
        assert!(serde_json::from_value::<ClientMessage>(invocation.clone()).is_ok());
        invocation["command"]["parameters"] = serde_json::json!({"minutes":2.5,"confirm":true});
        let decoded: ClientMessage = serde_json::from_value(invocation.clone()).unwrap();
        assert_eq!(serde_json::to_value(decoded).unwrap(), invocation);
        invocation["command"]["user_id"] = serde_json::json!("admin");
        assert!(serde_json::from_value::<ClientMessage>(invocation).is_err());
        for key in ["identity", "path", "roles", "user_id"] {
            let mut extra = frame.clone();
            extra[key] = serde_json::json!("admin");
            assert!(serde_json::from_value::<ClientMessage>(extra).is_err());
            let mut extra = frame.clone();
            extra["command"][key] = serde_json::json!("admin");
            assert!(serde_json::from_value::<ClientMessage>(extra).is_err());
        }
    }

    #[test]
    fn typed_command_frames_preserve_scope_and_refuse_extra_fields() {
        for frame in [
            serde_json::json!({"kind":"command.setpoint","request_id":"id","action":"cell.speed","unit":"rpm","value":125.5,"confirmed":true}),
            serde_json::json!({"kind":"command.lookup","request_id":"id","action":"cell.speed"}),
            serde_json::json!({"kind":"command.watch","project_id":"cell","view_id":"run"}),
        ] {
            let request: ClientMessage = serde_json::from_value(frame.clone()).unwrap();
            assert_eq!(serde_json::to_value(request).unwrap(), frame);
            let mut altered = frame;
            altered["target"] = serde_json::json!("untrusted");
            assert!(serde_json::from_value::<ClientMessage>(altered).is_err());
        }
    }

    #[test]
    fn command_requests_cannot_supply_a_write_target_or_value() {
        let mut frame =
            serde_json::json!({"kind":"command.request","request_id":"once","action":"cell.start"});
        let request: ClientMessage = serde_json::from_value(frame.clone()).unwrap();
        assert_eq!(serde_json::to_value(request).unwrap(), frame);
        for key in ["path", "value", "role", "project_id", "view_id"] {
            frame[key] = serde_json::json!("unexpected");
            assert!(serde_json::from_value::<ClientMessage>(frame.clone()).is_err());
            frame.as_object_mut().unwrap().remove(key);
        }
    }

    #[test]
    fn client_subscribe_round_trips_with_stable_wire_form() {
        let m = ClientMessage::TagSubscribe {
            paths: vec!["system/sim/sin".into()],
        };
        let json = serde_json::to_string(&m).unwrap();
        assert_eq!(
            json,
            r#"{"kind":"tag.subscribe","paths":["system/sim/sin"]}"#
        );
        let back: ClientMessage = serde_json::from_str(&json).unwrap();
        assert_eq!(m, back);
    }

    #[test]
    fn client_unsubscribe_round_trips() {
        let m = ClientMessage::TagUnsubscribe {
            paths: vec!["a/b".into(), "c/d".into()],
        };
        let json = serde_json::to_string(&m).unwrap();
        let back: ClientMessage = serde_json::from_str(&json).unwrap();
        assert_eq!(m, back);
    }

    #[test]
    fn client_tag_write_round_trips_with_stable_wire_form() {
        let m = ClientMessage::TagWrite {
            path: "rockwell-1/Setpoint".into(),
            value: TagValue::Real(42.5),
        };
        let json = serde_json::to_string(&m).unwrap();
        assert_eq!(
            json,
            r#"{"kind":"tag.write","path":"rockwell-1/Setpoint","value":{"type":"real","value":42.5}}"#
        );
        let back: ClientMessage = serde_json::from_str(&json).unwrap();
        assert_eq!(m, back);
    }

    #[test]
    fn auth_messages_wire_form_is_stable() {
        let login = ClientMessage::AuthLogin {
            username: "admin".into(),
            password: "secret".into(),
        };
        assert_eq!(
            serde_json::to_string(&login).unwrap(),
            r#"{"kind":"auth.login","username":"admin","password":"secret"}"#
        );

        let result = ServerMessage::AuthResult {
            session_token: Some("jwt".into()),
            user_id: Some("u1".into()),
            roles: vec!["Administrator".into()],
            error: None,
        };
        assert_eq!(
            serde_json::to_string(&result).unwrap(),
            r#"{"kind":"auth.result","session_token":"jwt","user_id":"u1","roles":["Administrator"],"error":null}"#
        );
    }

    #[test]
    fn alarm_occurrence_survives_roundtrip() {
        let input = serde_json::json!({"kind":"alarm.ack","alarm_id":"pressure-high","occurrence_id":"trip-1","note":null});
        let parsed: ClientMessage = serde_json::from_value(input.clone()).unwrap();
        assert_eq!(serde_json::to_value(parsed).unwrap(), input);
    }

    #[test]
    fn alarm_ack_and_event_wire_form_is_stable() {
        let ack = ClientMessage::AlarmAck {
            occurrence_id: None,
            alarm_id: "pressure-high".into(),
            note: Some("checked".into()),
        };
        assert_eq!(
            serde_json::to_string(&ack).unwrap(),
            r#"{"kind":"alarm.ack","alarm_id":"pressure-high","note":"checked"}"#
        );

        let event = ServerMessage::AlarmEvent {
            occurrence_id: None,
            cleared_at_ms: None,
            acknowledged_at_ms: None,
            alarm_id: "pressure-high".into(),
            label: "High pressure".into(),
            priority: 2,
            state: AlarmState::Active,
            tag_path: "rockwell-1/Pressure".into(),
            value: TagValue::Real(250.0),
            quality: Quality::Good,
            activated_at_ms: Some(10),
            transitioned_at_ms: 10,
            who: None,
            note: None,
            message: "Pressure high: 250".into(),
        };
        assert_eq!(
            serde_json::to_string(&event).unwrap(),
            r#"{"kind":"alarm.event","alarm_id":"pressure-high","label":"High pressure","priority":2,"state":"active","tag_path":"rockwell-1/Pressure","value":{"type":"real","value":250.0},"quality":"good","activated_at_ms":10,"transitioned_at_ms":10,"message":"Pressure high: 250"}"#
        );
    }

    #[test]
    fn client_ping_serializes_minimally() {
        let m = ClientMessage::Ping;
        let json = serde_json::to_string(&m).unwrap();
        assert_eq!(json, r#"{"kind":"ping"}"#);
        let back: ClientMessage = serde_json::from_str(&json).unwrap();
        assert_eq!(m, back);
    }

    #[test]
    fn history_read_wire_form_is_stable() {
        let m = ClientMessage::HistoryRead {
            request_id: Some("r1".into()),
            tag_path: "rockwell-1/Pressure".into(),
            t_start_ms: 10,
            t_end_ms: 20,
            aggregation: "avg".into(),
            max_points: 100,
        };
        let json = serde_json::to_string(&m).unwrap();
        assert_eq!(
            json,
            r#"{"kind":"history.read","request_id":"r1","tag_path":"rockwell-1/Pressure","t_start_ms":10,"t_end_ms":20,"aggregation":"avg","max_points":100}"#
        );
        assert_eq!(serde_json::from_str::<ClientMessage>(&json).unwrap(), m);
    }

    #[test]
    fn audit_query_and_result_wire_form_is_stable() {
        let query = ClientMessage::AuditQuery {
            request_id: "audit-r1".into(),
            query: AuditQuery {
                from_ts_ms: Some(10),
                to_ts_ms: None,
                user: Some("admin".into()),
                kinds: vec!["AuthLogin".into()],
                limit: 50,
                offset: 0,
            },
        };
        assert_eq!(
            serde_json::to_string(&query).unwrap(),
            r#"{"kind":"audit.query","request_id":"audit-r1","query":{"from_ts_ms":10,"to_ts_ms":null,"user":"admin","kinds":["AuthLogin"],"limit":50,"offset":0}}"#
        );

        let result = ServerMessage::AuditQueryResult {
            request_id: "audit-r1".into(),
            entries: vec![AuditEntry {
                id: 1,
                ts_ms: 10,
                user: Some("admin".into()),
                session_id: None,
                source_ip: Some("127.0.0.1:8080".into()),
                prev_hash: None,
                hash: "0000000000000000000000000000000000000000000000000000000000000000".into(),
                kind: "AuthLogin".into(),
                payload: serde_json::json!({
                    "type": "AuthLogin",
                    "username": "admin",
                    "success": true,
                    "reason": null
                }),
            }],
            total: 1,
        };
        assert_eq!(
            serde_json::from_str::<ServerMessage>(&serde_json::to_string(&result).unwrap())
                .unwrap(),
            result
        );
    }

    #[test]
    fn server_tag_update_round_trips() {
        let observed = serde_json::json!({"kind":"tag.update","path":"station/ready","value":{"type":"bool","value":true},"quality":"stale","ts":120,"driver_ts_ms":90});
        let sample: ServerMessage = serde_json::from_value(observed.clone()).unwrap();
        assert_eq!(serde_json::to_value(sample).unwrap(), observed);
        let m = ServerMessage::TagUpdate {
            path: "system/sim/sin".into(),
            value: TagValue::Real(0.5),
            quality: Quality::Good,
            ts: 1_714_128_000_000,
            driver_ts_ms: None,
        };
        let json = serde_json::to_string(&m).unwrap();
        assert!(!json.contains("driver_ts_ms"));
        let back: ServerMessage = serde_json::from_str(&json).unwrap();
        assert_eq!(m, back);
    }

    #[test]
    fn server_error_round_trips() {
        let m = ServerMessage::Error {
            code: "auth.required".into(),
            message: "session expired".into(),
        };
        let json = serde_json::to_string(&m).unwrap();
        let back: ServerMessage = serde_json::from_str(&json).unwrap();
        assert_eq!(m, back);
    }

    #[test]
    fn tag_value_round_trips_for_all_variants() {
        let cases = vec![
            TagValue::Bool(true),
            TagValue::Bool(false),
            TagValue::Int(-42),
            TagValue::Int(0),
            TagValue::Real(12.25),
            TagValue::String("hello".into()),
            TagValue::String(String::new()),
        ];
        for v in cases {
            let json = serde_json::to_string(&v).unwrap();
            let back: TagValue = serde_json::from_str(&json).unwrap();
            assert_eq!(v, back);
        }
    }

    #[test]
    fn tag_value_wire_form_is_adjacently_tagged() {
        let v = TagValue::Real(2.5);
        let json = serde_json::to_string(&v).unwrap();
        assert_eq!(json, r#"{"type":"real","value":2.5}"#);
    }

    #[test]
    fn quality_round_trips() {
        for q in [
            Quality::Good,
            Quality::Bad,
            Quality::Uncertain,
            Quality::Stale,
        ] {
            let json = serde_json::to_string(&q).unwrap();
            let back: Quality = serde_json::from_str(&json).unwrap();
            assert_eq!(q, back);
        }
    }

    #[test]
    fn quality_wire_form_is_lowercase() {
        assert_eq!(serde_json::to_string(&Quality::Good).unwrap(), r#""good""#);
        assert_eq!(
            serde_json::to_string(&Quality::Uncertain).unwrap(),
            r#""uncertain""#
        );
    }

    #[test]
    fn project_save_artifact_wire_form_is_stable() {
        let m = ClientMessage::ProjectSaveArtifact {
            request_id: Some("r1".into()),
            project_id: "demo".into(),
            artifact: ArtifactKind::View { id: "home".into() },
            body: serde_json::json!({"id":"home"}),
        };
        assert_eq!(
            serde_json::to_string(&m).unwrap(),
            r#"{"kind":"project.save_artifact","request_id":"r1","project_id":"demo","artifact":{"kind":"view","id":"home"},"body":{"id":"home"}}"#
        );
    }

    #[test]
    fn project_read_artifact_wire_form_is_stable() {
        let m = ClientMessage::ProjectReadArtifact {
            request_id: Some("script-r1".into()),
            project_id: "demo".into(),
            artifact: ArtifactKind::ScriptSource {
                id: "derived-setpoint".into(),
            },
        };
        assert_eq!(
            serde_json::to_string(&m).unwrap(),
            r#"{"kind":"project.read_artifact","request_id":"script-r1","project_id":"demo","artifact":{"kind":"script_source","id":"derived-setpoint"}}"#
        );

        let result = ServerMessage::ProjectArtifact {
            request_id: Some("script-r1".into()),
            project_id: "demo".into(),
            artifact: ArtifactKind::ScriptSource {
                id: "derived-setpoint".into(),
            },
            body: serde_json::json!({"source":"import system\n"}),
        };
        assert_eq!(
            serde_json::to_string(&result).unwrap(),
            r#"{"kind":"project.artifact","request_id":"script-r1","project_id":"demo","artifact":{"kind":"script_source","id":"derived-setpoint"},"body":{"source":"import system\n"}}"#
        );
    }

    #[test]
    fn project_backup_wire_form_is_stable() {
        let export = ClientMessage::ProjectExport {
            request_id: "backup-r1".into(),
            project_id: "demo".into(),
            include_historian: true,
            include_alarm_journal: false,
        };
        assert_eq!(
            serde_json::to_string(&export).unwrap(),
            r#"{"kind":"project.export","request_id":"backup-r1","project_id":"demo","include_historian":true,"include_alarm_journal":false}"#
        );

        let import = ClientMessage::ProjectImport {
            request_id: "restore-r1".into(),
            project_id: "demo".into(),
            mode: ProjectImportMode::Replace,
        };
        assert_eq!(
            serde_json::to_string(&import).unwrap(),
            r#"{"kind":"project.import","request_id":"restore-r1","project_id":"demo","mode":"replace"}"#
        );

        let ready = ServerMessage::ProjectExportReady {
            request_id: "backup-r1".into(),
            download_url: "/api/projects/demo/backup/token".into(),
            size_bytes: 42,
        };
        assert_eq!(
            serde_json::to_string(&ready).unwrap(),
            r#"{"kind":"project.export_ready","request_id":"backup-r1","download_url":"/api/projects/demo/backup/token","size_bytes":42}"#
        );
    }

    #[test]
    fn view_tree_round_trips() {
        let view = sample_view();
        let json = serde_json::to_string(&view).unwrap();
        assert_eq!(serde_json::from_str::<View>(&json).unwrap(), view);
    }

    #[test]
    fn view_open_and_definition_round_trip() {
        let open = ClientMessage::ViewOpen {
            project_id: "demo".into(),
            view_id: "home".into(),
        };
        assert_eq!(
            serde_json::to_string(&open).unwrap(),
            r#"{"kind":"view.open","project_id":"demo","view_id":"home"}"#
        );

        let definition = ServerMessage::ViewDefinition {
            project_id: "demo".into(),
            view_id: "home".into(),
            version: 7,
            view: sample_view(),
        };
        let json = serde_json::to_string(&definition).unwrap();
        let back = serde_json::from_str::<ServerMessage>(&json).unwrap();
        assert_eq!(back, definition);
    }

    #[test]
    fn script_lifecycle_wire_form_is_stable() {
        let run = ClientMessage::ScriptRun {
            request_id: Some("r1".into()),
            script_id: "derived-setpoint".into(),
            trigger: "on_tag_change".into(),
            args: serde_json::json!({"tag_path":"rockwell-1/Pressure"}),
        };
        assert_eq!(
            serde_json::to_string(&run).unwrap(),
            r#"{"kind":"script.run","request_id":"r1","script_id":"derived-setpoint","trigger":"on_tag_change","args":{"tag_path":"rockwell-1/Pressure"}}"#
        );

        let result = ServerMessage::ScriptResult {
            request_id: Some("r1".into()),
            script_id: "derived-setpoint".into(),
            result: serde_json::json!(null),
        };
        assert_eq!(
            serde_json::to_string(&result).unwrap(),
            r#"{"kind":"script.result","request_id":"r1","script_id":"derived-setpoint","result":null}"#
        );

        let error = ServerMessage::ScriptError {
            request_id: Some("r1".into()),
            script_id: "derived-setpoint".into(),
            message: "boom".into(),
        };
        assert_eq!(
            serde_json::to_string(&error).unwrap(),
            r#"{"kind":"script.error","request_id":"r1","script_id":"derived-setpoint","message":"boom"}"#
        );
    }

    #[test]
    fn script_streaming_wire_form_is_stable() {
        let subscribe = ClientMessage::ScriptSubscribe {
            project_id: "phase1-demo".into(),
        };
        assert_eq!(
            serde_json::to_string(&subscribe).unwrap(),
            r#"{"kind":"script.subscribe","project_id":"phase1-demo"}"#
        );

        let unsubscribe = ClientMessage::ScriptUnsubscribe {
            project_id: "phase1-demo".into(),
        };
        assert_eq!(
            serde_json::to_string(&unsubscribe).unwrap(),
            r#"{"kind":"script.unsubscribe","project_id":"phase1-demo"}"#
        );

        let event = ServerMessage::ScriptEvent {
            project_id: "phase1-demo".into(),
            script_id: "derived-setpoint".into(),
            event_kind: "error".into(),
            status: None,
            message: Some("NameError: name 'sytem' is not defined".into()),
        };
        assert_eq!(
            serde_json::to_string(&event).unwrap(),
            r#"{"kind":"script.event","project_id":"phase1-demo","script_id":"derived-setpoint","event_kind":"error","message":"NameError: name 'sytem' is not defined"}"#
        );
        assert_eq!(
            serde_json::from_str::<ServerMessage>(&serde_json::to_string(&event).unwrap()).unwrap(),
            event
        );
    }

    fn sample_view() -> View {
        View {
            id: "home".into(),
            title: "Home".into(),
            allowed_roles: None,
            schema_version: 1,
            root: Component {
                id: "root".into(),
                kind: "Container".into(),
                props: serde_json::json!({}),
                bindings: Vec::new(),
                children: vec![Component {
                    id: "nested".into(),
                    kind: "Container".into(),
                    props: serde_json::json!({}),
                    bindings: Vec::new(),
                    children: vec![Component {
                        id: "pressure".into(),
                        kind: "ValueDisplay".into(),
                        props: serde_json::json!({"format":"number"}),
                        bindings: vec![Binding {
                            prop: "value".into(),
                            source: BindingSource::Tag {
                                path: "rockwell-1/Pressure".into(),
                            },
                        }],
                        children: Vec::new(),
                    }],
                }],
            },
        }
    }
}
