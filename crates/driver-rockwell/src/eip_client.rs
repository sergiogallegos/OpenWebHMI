//! Internal abstraction over `rust-ethernet-ip` for unit tests.

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use async_trait::async_trait;
use rust_ethernet_ip::{
    EipClient, EtherNetIpError, PlcValue, RoutePath, TagGroupEvent, TagGroupEventKind,
    TagGroupFailureDiagnostic, TagGroupSnapshot, TagGroupSubscription,
};
use tokio::sync::{Mutex, Notify};
use tokio::time::timeout;

use crate::config::RockwellConfig;

/// Result alias for upstream EtherNet/IP operations.
pub type EipResult<T> = Result<T, EtherNetIpError>;

#[async_trait]
/// Minimal tag-group subscription surface used by the wrapper.
pub trait TagGroupSubscriptionLike: Send {
    /// Wait for the next upstream tag-group event.
    async fn wait_for_update(&self) -> Option<TagGroupEvent>;

    /// Stop the underlying subscription.
    fn stop(&self);
}

#[async_trait]
impl TagGroupSubscriptionLike for GroupPoller {
    async fn wait_for_update(&self) -> Option<TagGroupEvent> {
        self.events.wait_for_update().await
    }

    fn stop(&self) {
        self.events.stop();
        self.stopped.notify_one();
    }
}

#[async_trait]
/// Minimal upstream client surface used by `RockwellDriver`.
pub trait EipClientLike: Send + Sync {
    /// Read one tag from the PLC.
    async fn read_tag(&mut self, tag_name: &str) -> EipResult<PlcValue>;

    /// Write one tag to the PLC.
    async fn write_tag(&mut self, tag_name: &str, value: PlcValue) -> EipResult<()>;

    /// Register or update a polling tag group.
    async fn upsert_tag_group(
        &mut self,
        group_name: &str,
        tags: &[&str],
        update_rate_ms: u32,
    ) -> EipResult<()>;

    /// Subscribe to a previously registered tag group.
    async fn subscribe_tag_group(
        &mut self,
        group_name: &str,
    ) -> EipResult<Box<dyn TagGroupSubscriptionLike>>;
}

pub(crate) struct RealEipClient {
    inner: Arc<Mutex<EipClient>>,
}

impl RealEipClient {
    pub(crate) async fn connect(config: &RockwellConfig) -> EipResult<Self> {
        let endpoint = config.endpoint();
        let route = parse_route(config)?;
        let connect = async {
            match route {
                Some(route) => EipClient::with_route_path(&endpoint, route).await,
                None => EipClient::connect(&endpoint).await,
            }
        };

        let mut inner = timeout(
            Duration::from_millis(config.connection_timeout_ms.into()),
            connect,
        )
        .await
        .map_err(|_| {
            EtherNetIpError::Timeout(Duration::from_millis(config.connection_timeout_ms.into()))
        })??;

        if let Some(limit) = config.max_operations_per_packet {
            let mut batch = inner.get_batch_config().clone();
            batch.max_operations_per_packet = batch.max_operations_per_packet.min(limit.get());
            inner.configure_batch_operations(batch);
        }
        Ok(Self {
            inner: Arc::new(Mutex::new(inner)),
        })
    }
}

#[async_trait]
impl EipClientLike for RealEipClient {
    async fn read_tag(&mut self, tag_name: &str) -> EipResult<PlcValue> {
        self.inner.lock().await.read_tag(tag_name).await
    }

    async fn write_tag(&mut self, tag_name: &str, value: PlcValue) -> EipResult<()> {
        self.inner.lock().await.write_tag(tag_name, value).await
    }

    async fn upsert_tag_group(
        &mut self,
        group_name: &str,
        tags: &[&str],
        update_rate_ms: u32,
    ) -> EipResult<()> {
        self.inner
            .lock()
            .await
            .upsert_tag_group(group_name, tags, update_rate_ms)
            .await
    }

    async fn subscribe_tag_group(
        &mut self,
        group_name: &str,
    ) -> EipResult<Box<dyn TagGroupSubscriptionLike>> {
        let group = self
            .inner
            .lock()
            .await
            .list_tag_groups()
            .await
            .into_iter()
            .find(|group| group.name == group_name)
            .ok_or_else(|| EtherNetIpError::Protocol(format!("unknown group {group_name}")))?;
        let poller = GroupPoller {
            events: TagGroupSubscription::new(group.name, group.update_rate_ms),
            stopped: Arc::new(Notify::new()),
        };
        tokio::spawn(poller.clone().run(Arc::clone(&self.inner)));
        Ok(Box::new(poller))
    }
}

#[derive(Clone)]
struct GroupPoller {
    events: TagGroupSubscription,
    stopped: Arc<Notify>,
}

impl GroupPoller {
    async fn run(self, session: Arc<Mutex<EipClient>>) {
        let name = &self.events.group_name;
        let interval = Duration::from_millis(self.events.update_rate_ms.into());
        // The upstream 1.2.1 background poller checks for a poisoned stream
        // before taking the socket lock. A concurrent request can trip that
        // check mid-frame. Serialize whole exchanges, even across client clones.
        while self.events.is_active() {
            let result = {
                let client = session.lock().await;
                if !self.events.is_active() {
                    break;
                }
                // Finish an in-flight exchange even if the gateway drops the
                // stream or selects a command instead of polling for updates.
                client.read_tag_group_once(name).await
            };
            match result {
                Ok(snapshot) => {
                    if self.events.publish(snapshot).await.is_err() {
                        break;
                    }
                }
                Err(error) => {
                    let _ = self
                        .events
                        .publish_event(TagGroupEvent {
                            kind: TagGroupEventKind::ReadFailure,
                            snapshot: TagGroupSnapshot {
                                group_name: name.clone(),
                                sampled_at: SystemTime::now(),
                                values: Vec::new(),
                            },
                            failure: Some(TagGroupFailureDiagnostic::from_error(&error)),
                            error: Some(error.to_string()),
                        })
                        .await;
                    break;
                }
            }
            tokio::select! {
                _ = self.stopped.notified() => break,
                _ = tokio::time::sleep(interval) => {}
            }
        }
        session.lock().await.remove_tag_group(name).await;
    }
}

fn parse_route(config: &RockwellConfig) -> EipResult<Option<RoutePath>> {
    if let Some(route) = config
        .route
        .as_deref()
        .filter(|route| !route.trim().is_empty())
    {
        let parts = route
            .split(',')
            .map(|part| part.trim().parse::<u8>())
            .collect::<Result<Vec<_>, _>>()
            .map_err(|err| {
                EtherNetIpError::Protocol(format!("invalid route path '{}': {err}", route))
            })?;

        if parts.len() == 2 && parts[0] == 1 {
            return Ok(Some(RoutePath::new().add_slot(parts[1])));
        }

        return Err(EtherNetIpError::Protocol(format!(
            "unsupported route path '{}'; expected backplane form '1,<slot>'",
            route
        )));
    }

    if config.slot > 0 {
        Ok(Some(RoutePath::new().add_slot(config.slot)))
    } else {
        Ok(None)
    }
}
