//! Deployment-owned machine commands. A project edit cannot install a policy.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, ensure};
use openwebhmi_audit_log::{AuditEvent, AuditLog};
use openwebhmi_auth::{Permission, Role, VerifiedSession};
use openwebhmi_driver_api::TagAddress;
use openwebhmi_project_store::{BindingSource, Component, Project, ProjectStore, View};
use openwebhmi_protocol::{CommandOutcome, CommandRequest, DriverId, ServerMessage};
use serde::Deserialize;
use uuid::Uuid;

use super::{AuthContext, OutboundTx, try_send_message, view_allows_roles};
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
        let mut targets = std::collections::HashSet::new();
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
                request: TagAddress::new(request.address.clone()),
                permissive: TagAddress::new(permissive.address.clone()),
                feedback: TagAddress::new(feedback.address.clone()),
                timeout: Duration::from_millis(definition.timeout_ms),
            };
            let action = Action {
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
}

impl Offer {
    pub(super) fn issue(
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
        let actions = policy
            .actions
            .values()
            .filter(|action| {
                let definition = &action.definition;
                definition.view == view.id
                    && definition
                        .roles
                        .iter()
                        .any(|role| session.roles.contains(role))
                    && exposes(&view.root, definition)
            })
            .map(|action| action.definition.action.clone())
            .collect::<Vec<_>>();
        if actions.is_empty() {
            return None;
        }
        let mut offer = Self {
            id: String::new(),
            view: view.id.clone(),
            revision,
            actions,
        };
        offer.renew(policy, out);
        Some(offer)
    }

    fn renew(&mut self, policy: &Policy, out: &OutboundTx) {
        self.id = Uuid::new_v4().to_string();
        try_send_message(
            out,
            ServerMessage::CommandReady {
                project_id: policy.project.clone(),
                view_id: self.view.clone(),
                request_id: self.id.clone(),
                actions: self.actions.clone(),
            },
        );
    }
}

pub(super) struct Connection<'a> {
    pub auth: &'a AuthContext,
    pub session: Option<&'a VerifiedSession>,
    pub token: Option<&'a str>,
    pub peer: SocketAddr,
    pub store: Option<&'a ProjectStore>,
    pub drivers: &'a DriverHandles,
    pub out: &'a OutboundTx,
}

impl Connection<'_> {
    pub(super) async fn handle(&self, offer: &mut Option<Offer>, request: CommandRequest) {
        let Some(policy) = self.auth.commands.as_ref() else {
            return;
        };
        let valid_id = offer
            .as_ref()
            .is_some_and(|current| current.id == request.request_id);
        let reason = self
            .execute(policy, offer.as_ref(), &request)
            .await
            .unwrap_or_else(|error| {
                tracing::error!(%error,"command audit unavailable");
                "audit_unavailable"
            });
        let outcome = match reason {
            "accepted" => CommandOutcome::Accepted,
            "timeout" | "audit_unavailable" => CommandOutcome::Timeout,
            _ => CommandOutcome::Rejected,
        };
        try_send_message(
            self.out,
            ServerMessage::CommandResult {
                request_id: request.request_id,
                outcome,
                reason: reason.into(),
            },
        );
        if valid_id && let Some(current) = offer.as_mut() {
            if reason == "audit_unavailable"
                || reason == "authorization_changed"
                || reason == "timeout"
            {
                *offer = None;
            } else {
                current.renew(policy, self.out);
            }
        }
    }

    async fn execute(
        &self,
        policy: &Policy,
        offer: Option<&Offer>,
        request: &CommandRequest,
    ) -> anyhow::Result<&'static str> {
        let record = |stage: &str, reason: &str| {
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
            };
            tokio::task::spawn_blocking(move || audit.append(actor, user, Some(ip), event))
        };
        let action = policy.actions.get(&request.action);
        let dispatch = action.and_then(|action| {
            self.drivers
                .get(&action.driver)
                .map(|driver| driver.dispatch(action.write.clone()))
        });
        record("request", "received").await??;
        let valid = offer.is_some_and(|current| {
            current.id == request.request_id && current.actions.contains(&request.action)
        });
        let reason = if valid && let Some(action) = action {
            if self.authorized(offer, action).await {
                record("authorization", "allowed").await??;
                if !self.current(offer) {
                    "authorization_changed"
                } else if let Some(dispatch) = dispatch {
                    dispatch.await
                } else {
                    "offline"
                }
            } else {
                record("authorization", "denied").await??;
                "authorization_changed"
            }
        } else {
            record("authorization", "denied").await??;
            "not_authorized"
        };
        record("result", reason).await??;
        Ok(reason)
    }

    fn current(&self, offer: Option<&Offer>) -> bool {
        self.store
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
        let users = self.auth.users.clone();
        let name = session.username.clone();
        let Ok(Ok(Some(user))) =
            tokio::task::spawn_blocking(move || users.find_by_username(&name)).await
        else {
            return false;
        };
        user.id == session.user_id
            && user.roles == session.roles
            && action
                .definition
                .roles
                .iter()
                .any(|role| user.roles.contains(role))
    }
}
