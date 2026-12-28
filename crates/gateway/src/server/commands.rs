//! Deployment-owned machine commands. A project edit cannot install a policy.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use anyhow::{Context, ensure};
use openwebhmi_audit_log::{AuditEvent, AuditLog, CommandIntent};
use openwebhmi_auth::{Permission, Role, VerifiedSession};
use openwebhmi_driver_api::TagAddress;
use openwebhmi_project_store::{BindingSource, Component, Project, ProjectStore, View};
use openwebhmi_protocol::{
    CommandOutcome, CommandRequest, CommandStatus, CommandWatch, DriverId, ServerMessage,
    SetpointRequest, SetpointSpec,
};
use serde::Deserialize;
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use super::{AuthContext, Forwarder, OutboundTx, send_error, send_message, view_allows_roles};
use crate::project::{DriverHandles, MachineWrite};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Definition {
    action: String,
    view: String,
    roles: Vec<Role>,
    request: String,
    permissive: String,
    feedback: String,
    remote_mode: Option<String>,
    setpoint: Option<SetpointSpec>,
    timeout_ms: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Deployment {
    project: String,
    commands: Vec<Definition>,
}

struct Action {
    definition: Definition,
    driver: DriverId,
    write: MachineWrite,
    epoch: Arc<AtomicU64>,
}

// An even epoch is available. Odd epochs belong to one bounded dispatch.
// Advancing again on drop also invalidates offers issued during dispatch.
struct Ownership(Arc<AtomicU64>);

impl Ownership {
    fn acquire(epoch: &Arc<AtomicU64>, offered: u64) -> Result<Self, &'static str> {
        let current = epoch.load(Ordering::Acquire);
        if current % 2 == 1 {
            return Err("equipment_busy");
        }
        if current != offered
            || epoch
                .compare_exchange(
                    current,
                    current.wrapping_add(1),
                    Ordering::AcqRel,
                    Ordering::Acquire,
                )
                .is_err()
        {
            return Err("stale_offer");
        }
        Ok(Self(epoch.clone()))
    }
}

impl Drop for Ownership {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::Release);
    }
}

fn valid_unit(unit: &str) -> bool {
    (1..=32).contains(&unit.len()) && unit.trim() == unit && !unit.chars().any(char::is_control)
}

fn operand(
    spec: Option<&SetpointSpec>,
    input: Option<&SetpointRequest>,
) -> Result<Option<f64>, &'static str> {
    match (spec, input) {
        (None, None) => Ok(None),
        (Some(spec), Some(input)) => {
            if !input.confirmed {
                return Err("confirmation_required");
            }
            if input.unit != spec.unit {
                return Err("unit_mismatch");
            }
            if !(spec.min..=spec.max).contains(&input.value) {
                return Err("out_of_range");
            }
            let raw = input.value.mul_add(spec.scale, spec.offset);
            if !raw.is_finite() {
                return Err("invalid_setpoint");
            }
            Ok(Some(raw))
        }
        _ => Err("wrong_command_type"),
    }
}

pub(super) struct Policy {
    project: String,
    actions: HashMap<String, Action>,
    audit: AuditLog,
}

fn exposes(node: &Component, definition: &Definition) -> bool {
    let bound = |name: &str, path: &str| {
        node.bindings
            .iter()
            .rev()
            .find(|binding| binding.prop == name)
            .is_some_and(
                |binding| matches!(&binding.source,BindingSource::Tag{path:actual} if actual==path),
            )
    };
    (node.kind == "MachineCommand"
        && node.props.get("action").and_then(|value| value.as_str())
            == Some(definition.action.as_str())
        && bound("permitted", &definition.permissive)
        && bound("actual", &definition.feedback))
        || node.children.iter().any(|child| exposes(child, definition))
}

impl AuthContext {
    /// Install a trusted deployment policy and reserve WebSocket writes for named actions.
    pub fn with_machine_commands(
        mut self,
        project: &Project,
        json: &str,
        audit: AuditLog,
    ) -> anyhow::Result<Self> {
        let policy: Deployment = serde_json::from_str(json)?;
        ensure!(
            policy.project == project.id && !policy.commands.is_empty(),
            "invalid command deployment"
        );
        ensure!(
            project.scripts.is_empty(),
            "command deployments currently require a script-free project"
        );
        let mut actions = HashMap::new();
        let mut assets = HashMap::<String, Arc<AtomicU64>>::new();
        let mut targets = HashSet::new();
        let mut inputs = HashSet::new();
        for definition in policy.commands {
            ensure!(
                definition.action.len() <= 128
                    && definition
                        .action
                        .split_once('.')
                        .is_some_and(
                            |(equipment, action)| !equipment.is_empty() && !action.is_empty()
                        ),
                "expected equipment.action"
            );
            ensure!(
                (1..=5000).contains(&definition.timeout_ms),
                "invalid command timeout"
            );
            ensure!(
                !definition.roles.is_empty()
                    && definition
                        .roles
                        .iter()
                        .all(|role| role.allows(Permission::WriteTags)),
                "invalid command roles"
            );
            ensure!(
                project
                    .views
                    .iter()
                    .any(|view| view.id == definition.view && exposes(&view.root, &definition)),
                "missing matching MachineCommand"
            );
            let tag = |path: &str| {
                project
                    .tags
                    .iter()
                    .find(|tag| tag.path == path)
                    .context("unknown command tag")
            };
            let request = tag(&definition.request)?;
            let permissive = tag(&definition.permissive)?;
            let feedback = tag(&definition.feedback)?;
            let remote_mode = definition.remote_mode.as_deref().map(tag).transpose()?;
            for signal in [Some(permissive), Some(feedback), remote_mode]
                .into_iter()
                .flatten()
            {
                inputs.insert((&signal.driver, signal.address.to_ascii_lowercase()));
            }
            if let Some(remote) = remote_mode {
                ensure!(
                    remote.driver == request.driver
                        && [request, permissive, feedback]
                            .iter()
                            .all(|other| !remote.address.eq_ignore_ascii_case(&other.address)),
                    "invalid remote mode signal"
                );
            }
            if let Some(spec) = &definition.setpoint {
                // A finite f64 may overflow a PLC REAL during driver conversion.
                let fits_real =
                    |value: f64| (value.mul_add(spec.scale, spec.offset) as f32).is_finite();
                ensure!(
                    valid_unit(&spec.unit)
                        && spec.min <= spec.max
                        && spec.scale != 0.0
                        && fits_real(spec.min)
                        && fits_real(spec.max),
                    "invalid engineering range or conversion"
                );
            }
            ensure!(
                request.driver == permissive.driver && request.driver == feedback.driver,
                "cross-driver command"
            );
            ensure!(
                !request.address.eq_ignore_ascii_case(&permissive.address)
                    && !request.address.eq_ignore_ascii_case(&feedback.address)
                    && !permissive.address.eq_ignore_ascii_case(&feedback.address),
                "command signals must be distinct"
            );
            ensure!(
                targets.insert((&request.driver, request.address.to_ascii_lowercase())),
                "duplicate command request target"
            );
            let write = MachineWrite {
                remote_mode: remote_mode.map(|tag| TagAddress::new(tag.address.clone())),
                setpoint: None,
                guard: None,
                request: TagAddress::new(request.address.clone()),
                permissive: TagAddress::new(permissive.address.clone()),
                feedback: TagAddress::new(feedback.address.clone()),
                timeout: Duration::from_millis(definition.timeout_ms),
            };
            let (equipment, _) = definition
                .action
                .split_once('.')
                .context("missing equipment")?;
            ensure!(
                equipment.trim() == equipment,
                "invalid equipment identifier"
            );
            let action = Action {
                epoch: assets
                    .entry(equipment.to_ascii_lowercase())
                    .or_default()
                    .clone(),
                driver: DriverId::from(&request.driver),
                write,
                definition,
            };
            ensure!(
                actions
                    .insert(action.definition.action.clone(), action)
                    .is_none(),
                "duplicate command"
            );
        }
        ensure!(
            targets.is_disjoint(&inputs),
            "command request aliases a command input"
        );
        self.write_project = Some(policy.project.clone());
        self.commands = Some(Arc::new(Policy {
            project: policy.project,
            actions,
            audit,
        }));
        Ok(self)
    }
}

pub(super) struct Offer {
    id: String,
    view: String,
    revision: u64,
    actions: Vec<String>,
    visible: Vec<String>,
    epochs: HashMap<String, u64>,
}

impl Offer {
    pub(super) async fn issue(
        auth: Option<&AuthContext>,
        session: Option<&VerifiedSession>,
        project: &Project,
        view: &View,
        revision: u64,
        out: &OutboundTx,
    ) -> Option<Self> {
        let policy = auth?.commands.as_ref()?;
        let session = session?;
        if project.id != policy.project
            || !view_allows_roles(view.allowed_roles.as_deref(), &session.roles)
        {
            return None;
        }
        let visible = policy
            .actions
            .values()
            .filter(|action| {
                let definition = &action.definition;
                definition.view == view.id && exposes(&view.root, definition)
            })
            .map(|action| action.definition.action.clone())
            .collect::<Vec<_>>();
        if visible.is_empty() {
            return None;
        }
        let actions = visible
            .iter()
            .filter(|name| {
                policy.actions.get(*name).is_some_and(|action| {
                    action
                        .definition
                        .roles
                        .iter()
                        .any(|role| session.roles.contains(role))
                })
            })
            .cloned()
            .collect::<Vec<_>>();
        let mut offer = Self {
            id: String::new(),
            view: view.id.clone(),
            revision,
            actions,
            visible,
            epochs: HashMap::new(),
        };
        offer.renew(policy, out).await;
        Some(offer)
    }

    async fn renew(&mut self, policy: &Policy, out: &OutboundTx) {
        if self.actions.is_empty() {
            return;
        }
        self.epochs.clear();
        let mut setpoints = BTreeMap::new();
        for name in &self.actions {
            if let Some(action) = policy.actions.get(name) {
                self.epochs
                    .insert(name.clone(), action.epoch.load(Ordering::Acquire));
                if let Some(spec) = &action.definition.setpoint {
                    setpoints.insert(name.clone(), spec.clone());
                }
            }
        }
        self.id = Uuid::new_v4().to_string();
        send_message(
            out,
            ServerMessage::CommandReady {
                project_id: policy.project.clone(),
                view_id: self.view.clone(),
                request_id: self.id.clone(),
                actions: self.actions.clone(),
                setpoints,
            },
        )
        .await;
    }
}

pub(super) struct Connection<'a> {
    pub auth: &'a AuthContext,
    pub session: Option<&'a VerifiedSession>,
    pub token: Option<&'a str>,
    pub revoked: &'a CancellationToken,
    pub peer: SocketAddr,
    pub store: Option<&'a ProjectStore>,
    pub drivers: &'a DriverHandles,
    pub out: &'a OutboundTx,
}

fn outcome(reason: &str) -> CommandOutcome {
    match reason {
        "accepted" => CommandOutcome::Accepted,
        "timeout" | "audit_unavailable" | "unknown_request" => CommandOutcome::Timeout,
        _ => CommandOutcome::Rejected,
    }
}

impl Connection<'_> {
    pub(super) async fn lookup(&self, offer: Option<&Offer>, request: CommandRequest) {
        let Some((policy, grant)) =
            self.auth.commands.as_ref().zip(offer).filter(|(_, grant)| {
                grant.visible.contains(&request.action) && self.current(offer)
            })
        else {
            send_error(
                self.out,
                "command.denied",
                "open the current command view".into(),
            )
            .await;
            return;
        };
        let audit = policy.audit.clone();
        let project = policy.project.clone();
        let view = grant.view.clone();
        let action = request.action.clone();
        let id = request.request_id.clone();
        let decision = tokio::task::spawn_blocking(move || {
            audit.command_decision(&project, &view, &action, Some(&id))
        })
        .await;
        if !self.current(offer) || !self.live_identity().await {
            send_error(self.out, "command.denied", "authorization changed".into()).await;
            return;
        }
        let status = match decision {
            Ok(Ok(Some((_, status)))) => status,
            missing => CommandStatus {
                request_id: request.request_id,
                action: request.action,
                outcome: CommandOutcome::Timeout,
                reason: if matches!(missing, Ok(Ok(None))) {
                    "unknown_request"
                } else {
                    "audit_unavailable"
                }
                .into(),
                requested: None,
                accepted: None,
                unit: None,
            },
        };
        send_message(self.out, ServerMessage::CommandStatus(status)).await;
    }

    pub(super) async fn watch(
        &self,
        offer: Option<&Offer>,
        request: CommandWatch,
    ) -> Option<Forwarder> {
        let policy = self.auth.commands.as_ref()?;
        let grant = offer.filter(|grant| {
            grant.view == request.view_id
                && policy.project == request.project_id
                && self.current(offer)
        })?;
        if !self.live_identity().await {
            return None;
        }
        let audit = policy.audit.clone();
        let mut receiver = audit.subscribe();
        let visible = grant.visible.clone();
        let project = policy.project.clone();
        let view = grant.view.clone();
        let actions = visible.clone();
        let initial = tokio::task::spawn_blocking(move || {
            actions
                .iter()
                .filter_map(|action| {
                    audit
                        .command_decision(&project, &view, action, None)
                        .transpose()
                })
                .collect::<anyhow::Result<Vec<_>>>()
        })
        .await;
        let Ok(Ok(initial)) = initial else {
            send_error(
                self.out,
                "command.unavailable",
                "command history unavailable".into(),
            )
            .await;
            return None;
        };
        let out = self.out.clone();
        let store = self.store?.clone();
        let revision = grant.revision;
        let session = self.session?.clone();
        let users = self.auth.users.clone();
        Some(Forwarder::new(tokio::spawn(async move {
            let mut last = HashMap::new();
            for (id, status) in initial {
                if store.artifact_revision() != revision {
                    return;
                }
                last.insert(status.action.clone(), id);
                if out
                    .send(ServerMessage::CommandStatus(status))
                    .await
                    .is_err()
                {
                    return;
                }
            }
            loop {
                let entry = match receiver.recv().await {
                    Ok(entry) => entry,
                    Err(broadcast::error::RecvError::Lagged(_)) => {
                        let _ = out
                            .send(ServerMessage::Error {
                                code: "command.resync_required".into(),
                                message: "command decisions missed, reopen the view".into(),
                            })
                            .await;
                        return;
                    }
                    Err(broadcast::error::RecvError::Closed) => return,
                };
                let AuditEvent::MachineCommand {
                    project_id,
                    view_id,
                    decision: Some(status),
                    ..
                } = entry.kind
                else {
                    continue;
                };
                if project_id != request.project_id
                    || view_id != request.view_id
                    || !visible.contains(&status.action)
                    || last.get(&status.action).is_some_and(|id| *id >= entry.id)
                {
                    continue;
                }
                if store.artifact_revision() != revision
                    || !identity_matches(users.clone(), session.clone()).await
                {
                    return;
                }
                if out
                    .send(ServerMessage::CommandStatus(*status))
                    .await
                    .is_err()
                {
                    return;
                }
            }
        })))
    }

    async fn live_identity(&self) -> bool {
        let Some(session) = self.session else {
            return false;
        };
        identity_matches(self.auth.users.clone(), session.clone()).await
    }

    pub(super) async fn handle(
        &self,
        offer: &mut Option<Offer>,
        request: CommandRequest,
        input: Option<SetpointRequest>,
    ) {
        let Some(policy) = self.auth.commands.as_ref() else {
            return;
        };
        let valid_id = offer
            .as_ref()
            .is_some_and(|current| !current.id.is_empty() && current.id == request.request_id);
        let reason = self
            .execute(policy, offer.as_ref(), &request, input.as_ref())
            .await
            .unwrap_or_else(|error| {
                tracing::error!(%error,"command audit unavailable");
                "audit_unavailable"
            });
        let outcome = outcome(reason);
        send_message(
            self.out,
            ServerMessage::CommandResult {
                request_id: request.request_id,
                outcome,
                reason: reason.into(),
            },
        )
        .await;
        if valid_id && let Some(current) = offer.as_mut() {
            if reason == "audit_unavailable"
                || reason == "authorization_changed"
                || reason == "timeout"
            {
                current.id.clear();
            } else {
                current.renew(policy, self.out).await;
            }
        }
    }

    async fn execute(
        &self,
        policy: &Policy,
        offer: Option<&Offer>,
        request: &CommandRequest,
        input: Option<&SetpointRequest>,
    ) -> anyhow::Result<&'static str> {
        let record = |stage: &str,
                      reason: &str,
                      intent: Option<CommandIntent>,
                      decision: Option<CommandStatus>| {
            let audit = policy.audit.clone();
            let actor = self.session.map(|session| session.username.clone());
            let user = self.session.map(|session| session.user_id.clone());
            let ip = self.peer.ip().to_string();
            let event = AuditEvent::MachineCommand {
                project_id: policy.project.clone(),
                view_id: offer.map_or_else(String::new, |offer| offer.view.clone()),
                request_id: request.request_id.chars().take(36).collect(),
                action: request.action.chars().take(128).collect(),
                stage: stage.into(),
                reason: reason.into(),
                dispatch_intent: intent.map(Box::new),
                decision: decision.map(Box::new),
            };
            move || audit.append(actor, user, Some(ip), event)
        };
        let grant = offer.filter(|current| {
            !current.id.is_empty()
                && current.id == request.request_id
                && current.actions.contains(&request.action)
        });
        let action = grant.and_then(|_| policy.actions.get(&request.action));
        // Pin the live subscription and timeout before authorization and audit I/O.
        let prepared = action.map(|action| {
            let raw = operand(action.definition.setpoint.as_ref(), input)?;
            let mut write = action.write.clone();
            write.setpoint = raw;
            let store = self.store.cloned();
            let revision = grant.map(|offer| offer.revision);
            let sessions = self.auth.sessions.clone();
            let token = self.token.map(str::to_owned);
            let revoked = self.revoked.clone();
            write.guard = Some(Arc::new(move || {
                store
                    .as_ref()
                    .is_some_and(|store| Some(store.artifact_revision()) == revision)
                    && token
                        .as_ref()
                        .is_some_and(|token| sessions.verify(token).is_ok())
                    && !revoked.is_cancelled()
            }));
            self.drivers
                .get(&action.driver)
                .map(|driver| driver.dispatch(write))
                .ok_or("offline")
        });
        tokio::task::spawn_blocking(record("request", "received", None, None)).await??;
        let mut ownership = None;
        let reason = if let (Some(current), Some(action), Some(prepared)) =
            (grant, action, prepared)
        {
            if self.authorized(grant, action).await {
                // Only a validated, claimed offer can leave an unresolved
                // dispatch intent. The future still checks its original deadline.
                let claimed = prepared.and_then(|dispatch| {
                    if !self.current(grant) {
                        return Err("authorization_changed");
                    }
                    let epoch = current.epochs.get(&request.action).ok_or("stale_offer")?;
                    ownership = Some(Ownership::acquire(&action.epoch, *epoch)?);
                    Ok(dispatch)
                });
                let intent = claimed.is_ok().then(|| CommandIntent {
                    requested: input.map(|value| value.value),
                    unit: input.map(|value| value.unit.clone()),
                });
                tokio::task::spawn_blocking(record("authorization", "allowed", intent, None))
                    .await??;
                if !self.current(grant) {
                    "authorization_changed"
                } else {
                    match claimed {
                        Err(reason) => reason,
                        Ok(dispatch) => dispatch.await,
                    }
                }
            } else {
                tokio::task::spawn_blocking(record("authorization", "denied", None, None))
                    .await??;
                "authorization_changed"
            }
        } else {
            tokio::task::spawn_blocking(record("authorization", "denied", None, None)).await??;
            "not_authorized"
        };
        let input =
            input.filter(|_| action.is_some_and(|action| action.definition.setpoint.is_some()));
        let decision = grant.map(|_| CommandStatus {
            request_id: request.request_id.clone(),
            action: request.action.clone(),
            outcome: outcome(reason),
            reason: reason.into(),
            requested: input.map(|value| value.value),
            accepted: input
                .filter(|_| reason == "accepted")
                .map(|value| value.value),
            unit: input
                .filter(|value| valid_unit(&value.unit))
                .map(|value| value.unit.clone()),
        });
        let finish = record("result", reason, None, decision);
        // Cancellation must not release the equipment while its result is
        // still being journaled. A later dispatch could otherwise appear first.
        tokio::task::spawn_blocking(move || {
            let _ownership = ownership;
            finish()
        })
        .await??;
        Ok(reason)
    }

    fn current(&self, offer: Option<&Offer>) -> bool {
        !self.revoked.is_cancelled()
            && self
                .store
                .zip(offer)
                .is_some_and(|(store, current)| store.artifact_revision() == current.revision)
            && self
                .token
                .is_some_and(|token| self.auth.sessions.verify(token).is_ok())
    }

    async fn authorized(&self, offer: Option<&Offer>, action: &Action) -> bool {
        let Some(session) = self.session else {
            return false;
        };
        if !self.current(offer) {
            return false;
        }
        self.live_identity().await
            && action
                .definition
                .roles
                .iter()
                .any(|role| session.roles.contains(role))
    }
}

async fn identity_matches(users: openwebhmi_auth::UserStore, session: VerifiedSession) -> bool {
    let name = session.username;
    matches!(tokio::task::spawn_blocking(move || users.find_by_username(&name)).await,
        Ok(Ok(Some(user))) if user.id == session.user_id && user.roles == session.roles && user.session_revision == session.session_revision)
}
