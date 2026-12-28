//! OPC UA driver implementation.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use futures_util::stream::{self, BoxStream, StreamExt};
use opcua::client::{
    ClientBuilder, ConnectionSource, IdentityToken, MonitoredItem, OnSubscriptionNotification,
    Session,
};
use opcua::core::comms::url::url_with_replaced_hostname;
use opcua::crypto::SecurityPolicy;
use opcua::types::{
    AttributeId, BrowseDescription, BrowseDescriptionResultMask, BrowseDirection, DataValue,
    DateTime, EndpointDescription, MessageSecurityMode, MonitoredItemCreateRequest, MonitoringMode,
    MonitoringParameters, NodeClass, NodeClassMask, NodeId, ObjectId, ReadValueId, ReferenceTypeId,
    StatusCode, TimestampsToReturn, UserTokenPolicy, Variant, WriteValue,
};
use openwebhmi_driver_api::{
    Capabilities, Driver, DriverError, DriverMetadata, DriverResult, DriverUpdate, TagAddress,
    TagNode, make_metadata,
};
use openwebhmi_protocol::{Quality, TagValue};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use crate::address::OpcUaAddress;
use crate::connection::{AuthMode, OpcUaConfig, Policy, SecurityMode};

struct LocalTransport(String);

impl ConnectionSource for LocalTransport {
    type Builder = String;

    fn get_connector(&self, _: &EndpointDescription) -> Result<String, opcua::types::Error> {
        Ok(self.0.clone())
    }
}

/// OPC UA client driver.
#[derive(Default)]
pub struct OpcUaDriver {
    session: Option<Arc<Session>>,
    event_loop: Option<JoinHandle<StatusCode>>,
    lifetime: Option<watch::Receiver<()>>,
    config: Option<OpcUaConfig>,
}

impl Drop for OpcUaDriver {
    fn drop(&mut self) {
        if let Some(handle) = self.event_loop.take() {
            handle.abort();
        }
    }
}

impl OpcUaDriver {
    /// Construct a disconnected OPC UA driver.
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl Driver for OpcUaDriver {
    fn metadata(&self) -> DriverMetadata {
        make_metadata(
            "OPC Foundation",
            "OPC UA",
            env!("CARGO_PKG_VERSION"),
            Capabilities::new(true, true, true, true),
        )
    }

    async fn connect(&mut self, config: serde_json::Value) -> DriverResult<()> {
        let config = OpcUaConfig::from_value(config)
            .map_err(|err| DriverError::Other(anyhow::anyhow!("invalid OPC UA config: {err}")))?;
        let endpoint = configured_endpoint(&config)?;
        if self.event_loop.is_some() {
            self.disconnect().await?;
        }
        let mut client = ClientBuilder::new()
            .application_name("OpenWebHMI OPC UA Client")
            .application_uri("urn:openwebhmi:driver-opcua")
            .create_sample_keypair(true)
            .trust_server_certs(config.trust_server_certs)
            .verify_server_certs(config.verify_server_certs)
            .pki_dir(&config.pki_dir)
            .session_retry_limit(0)
            .session_retry_initial(Duration::from_millis(250))
            .session_retry_max(Duration::from_secs(8))
            .client()
            .map_err(|errs| DriverError::Other(anyhow::anyhow!(errs.join("; "))))?;
        let identity = match &config.auth {
            AuthMode::Anonymous => IdentityToken::Anonymous,
            AuthMode::Username { username, password } => {
                IdentityToken::UserName(username.clone(), password.clone().into())
            }
        };
        let (session, event_loop) = if config.connect_via_loopback {
            // A local PLC can advertise a DNS-only certificate yet listen only on IPv4.
            let address = url_with_replaced_hostname(&config.endpoint, "127.0.0.1")
                .map_err(|error| DriverError::Other(error.into()))?;
            let endpoints = client
                .get_server_endpoints_from_url(address.clone())
                .await
                .map_err(map_opcua_error)?;
            client
                .session_builder()
                .with_endpoints(endpoints)
                .with_connector(LocalTransport(address))
                .connect_to_matching_endpoint(endpoint)
                .map_err(map_opcua_error)?
                .user_identity_token(identity)
                .build(client.certificate_store().clone())
        } else {
            client
                .connect_to_matching_endpoint(endpoint, identity)
                .await
        }
        .map_err(map_opcua_error)?;
        // A zero retry limit still permits a first reconnect. The gateway must
        // recreate monitored items when a PLC cannot transfer subscriptions.
        session.disable_reconnects();
        let (lifetime, mut ended) = watch::channel(());
        self.event_loop = Some(tokio::spawn(async move {
            let _lifetime = lifetime;
            event_loop.run().await
        }));
        let ready = tokio::select! {
            _ = ended.changed() => false,
            ready = tokio::time::timeout(Duration::from_secs(5), session.wait_for_connection()) => matches!(ready, Ok(true)),
        };
        if !ready {
            self.disconnect().await?;
            return Err(DriverError::NotConnected);
        }
        self.lifetime = Some(ended);
        self.session = Some(session);
        self.config = Some(config);
        Ok(())
    }

    async fn disconnect(&mut self) -> DriverResult<()> {
        if let Ok(session) = self.session() {
            // CloseSession deletes remaining subscriptions when streams outlive the driver.
            match tokio::time::timeout(Duration::from_secs(2), session.disconnect()).await {
                Ok(Ok(())) => (),
                result => tracing::debug!(?result, "OPC UA session close did not complete cleanly"),
            }
        }
        if let Some(handle) = self.event_loop.take() {
            handle.abort();
        }
        self.lifetime = None;
        self.session = None;
        self.config = None;
        Ok(())
    }

    async fn browse(&self, path: Option<&str>) -> DriverResult<Vec<TagNode>> {
        let session = self.session()?;
        let config = self.config.as_ref().ok_or(DriverError::NotConnected)?;
        let root = match path {
            Some(path) => parse_address(path)?,
            None => ObjectId::ObjectsFolder.into(),
        };
        browse_level(&session, root, config.browse_depth, config.browse_breadth).await
    }

    async fn read(&self, address: &TagAddress) -> DriverResult<TagValue> {
        let session = self.session()?;
        let node_id = parse_address(&address.raw)?;
        let values = session
            .read(
                &[ReadValueId::new_value(node_id)],
                TimestampsToReturn::Both,
                0.0,
            )
            .await
            .map_err(map_opcua_error)?;
        let data_value = values
            .into_iter()
            .next()
            .ok_or_else(|| DriverError::RemoteFault {
                code: "opcua.empty-read".to_string(),
                message: "OPC UA read returned no results".to_string(),
            })?;
        if !data_value.status().is_good() {
            return Err(map_status(data_value.status()));
        }
        data_value_to_tag_value(data_value)
    }

    async fn write(&self, address: &TagAddress, value: TagValue) -> DriverResult<()> {
        let session = self.session()?;
        let node_id = parse_address(&address.raw)?;
        let status = session
            .write(&[WriteValue {
                node_id,
                attribute_id: AttributeId::Value as u32,
                index_range: Default::default(),
                value: DataValue {
                    value: Some(tag_value_to_variant(value)?),
                    status: Some(StatusCode::Good),
                    source_timestamp: Some(DateTime::now()),
                    ..Default::default()
                },
            }])
            .await
            .map_err(map_opcua_error)?
            .into_iter()
            .next()
            .unwrap_or(StatusCode::BadNoData);
        if status.is_good() {
            Ok(())
        } else {
            Err(map_status(status))
        }
    }

    async fn subscribe(
        &self,
        addresses: Vec<TagAddress>,
    ) -> DriverResult<BoxStream<'static, DriverUpdate>> {
        if addresses.is_empty() {
            return Ok(Box::pin(stream::empty()));
        }

        let session = self.session()?;
        let config = self.config.as_ref().ok_or(DriverError::NotConnected)?;
        let mut ended = self.lifetime.clone().ok_or(DriverError::NotConnected)?;
        let mut invalid = Vec::new();
        let mut guard = None;
        let mut requested = Vec::new();
        let mut items = Vec::new();
        for address in addresses {
            let node_id = match parse_address(&address.raw) {
                Ok(node_id) => node_id,
                Err(error) => {
                    invalid.push(bad_node(address, error));
                    continue;
                }
            };
            // Zero asks the library to allocate a handle. Keep one-based indexes
            // so different configured spellings of one NodeId remain independent.
            let client_handle = u32::try_from(requested.len() + 1)
                .map_err(|_| DriverError::Other(anyhow::anyhow!("too many monitored items")))?;
            requested.push(address);
            items.push(MonitoredItemCreateRequest::new(
                ReadValueId::new_value(node_id),
                MonitoringMode::Reporting,
                MonitoringParameters {
                    client_handle,
                    sampling_interval: config.sampling_interval_ms as f64,
                    queue_size: 10,
                    discard_oldest: true,
                    ..Default::default()
                },
            ));
        }
        let (tx, rx) = mpsc::channel(1024);
        let updates: BoxStream<'static, DriverUpdate> = if items.is_empty() {
            stream::pending().boxed()
        } else {
            let sub_id = session
                .create_subscription(
                    Duration::from_millis(config.sampling_interval_ms),
                    100,
                    20,
                    items.len() as u32,
                    0,
                    true,
                    SubscriptionForwarder {
                        tx: Some(tx),
                        names: requested.clone(),
                    },
                )
                .await
                .map_err(map_opcua_error)?;
            guard = Some(SubscriptionGuard {
                session: session.clone(),
                subscription_id: sub_id,
                runtime: tokio::runtime::Handle::current(),
            });
            let results = session
                .create_monitored_items(sub_id, TimestampsToReturn::Both, items)
                .await
                .map_err(map_opcua_error)?;
            if results.len() != requested.len() {
                return Err(DriverError::NotConnected);
            }
            for (address, result) in requested.into_iter().zip(results) {
                if !result.result.status_code.is_good() {
                    invalid.push(bad_node(address, map_status(result.result.status_code)));
                }
            }
            tokio_stream::wrappers::ReceiverStream::new(rx).boxed()
        };
        Ok(stream::iter(invalid)
            .chain(updates)
            .take_until(async move {
                let _guard = guard;
                let _ = ended.changed().await;
            })
            .boxed())
    }
}

impl OpcUaDriver {
    fn session(&self) -> DriverResult<Arc<Session>> {
        if self.event_loop.as_ref().is_none_or(JoinHandle::is_finished) {
            return Err(DriverError::NotConnected);
        }
        self.session.clone().ok_or(DriverError::NotConnected)
    }
}

fn configured_endpoint(config: &OpcUaConfig) -> DriverResult<EndpointDescription> {
    let (policy, mode) = match (config.security_policy, config.message_security_mode) {
        (Policy::Basic256Sha256, SecurityMode::SignAndEncrypt) => (
            SecurityPolicy::Basic256Sha256,
            MessageSecurityMode::SignAndEncrypt,
        ),
        (Policy::None, SecurityMode::None) => (SecurityPolicy::None, MessageSecurityMode::None),
        _ => {
            return Err(DriverError::Other(anyhow::anyhow!(
                "incompatible OPC UA security policy and mode"
            )));
        }
    };
    if matches!(config.auth, AuthMode::Username { .. })
        && (mode == MessageSecurityMode::None
            || config.trust_server_certs
            || !config.verify_server_certs)
    {
        return Err(DriverError::Other(anyhow::anyhow!(
            "OPC UA username authentication requires encryption and a verified, pretrusted server"
        )));
    }
    Ok((
        config.endpoint.as_str(),
        policy.to_uri(),
        mode,
        UserTokenPolicy::anonymous(),
    )
        .into())
}

struct SubscriptionGuard {
    session: Arc<Session>,
    subscription_id: u32,
    runtime: tokio::runtime::Handle,
}

impl Drop for SubscriptionGuard {
    fn drop(&mut self) {
        let session = self.session.clone();
        let subscription_id = self.subscription_id;
        self.runtime.spawn(async move {
            // DeleteSubscriptions cascades to every monitored item on this subscription.
            match session.delete_subscription(subscription_id).await {
                Ok(status) if status.is_good() => (),
                result => tracing::debug!(
                    subscription_id,
                    ?result,
                    "OPC UA subscription cleanup failed"
                ),
            }
        });
    }
}

fn bad_node(address: TagAddress, error: DriverError) -> DriverUpdate {
    DriverUpdate {
        address,
        value: TagValue::String(error.to_string()),
        quality: Quality::Bad,
        ts_ms: now_ms(),
    }
}

fn notification_timestamp(notification: &DataValue) -> u64 {
    [
        notification.source_timestamp.as_ref(),
        notification.server_timestamp.as_ref(),
    ]
    .into_iter()
    .flatten()
    .filter(|timestamp| !timestamp.is_null())
    .find_map(|timestamp| u64::try_from(timestamp.as_chrono().timestamp_millis()).ok())
    .unwrap_or_else(now_ms)
}

struct SubscriptionForwarder {
    tx: Option<mpsc::Sender<DriverUpdate>>,
    names: Vec<TagAddress>,
}

impl OnSubscriptionNotification for SubscriptionForwarder {
    fn on_data_value(&mut self, notification: DataValue, item: &MonitoredItem) {
        let ts_ms = notification_timestamp(&notification);
        let Some(address) = item
            .client_handle()
            .checked_sub(1)
            .and_then(|index| self.names.get(index as usize))
            .cloned()
        else {
            return;
        };
        let quality = status_to_quality(notification.status());
        let update = match data_value_to_tag_value(notification) {
            Ok(value) => DriverUpdate {
                address,
                value,
                quality,
                ts_ms,
            },
            Err(error) => bad_node(address, error),
        };
        // On overload end the stream instead of silently leaving stale good samples.
        if let Some(tx) = &self.tx
            && let Err(error) = tx.try_send(update)
        {
            tracing::debug!(%error, "ending OPC UA subscription after failed delivery");
            self.tx = None;
        }
    }
}

/// Map an OPC UA status code to OpenWebHMI quality.
pub fn status_to_quality(status: StatusCode) -> Quality {
    if status.is_good() {
        Quality::Good
    } else if status.is_uncertain() {
        Quality::Uncertain
    } else {
        Quality::Bad
    }
}

fn parse_address(raw: &str) -> DriverResult<NodeId> {
    OpcUaAddress::parse(raw)
        .and_then(|address| address.to_node_id())
        .map_err(|err| DriverError::InvalidAddress(err.to_string()))
}

fn data_value_to_tag_value(data_value: DataValue) -> DriverResult<TagValue> {
    let value = data_value.value.ok_or_else(|| DriverError::RemoteFault {
        code: "opcua.no-value".to_string(),
        message: "OPC UA DataValue did not contain a value".to_string(),
    })?;
    variant_to_tag_value(value)
}

fn variant_to_tag_value(value: Variant) -> DriverResult<TagValue> {
    match value {
        Variant::Boolean(value) => Ok(TagValue::Bool(value)),
        Variant::SByte(value) => Ok(TagValue::Int(value as i64)),
        Variant::Byte(value) => Ok(TagValue::Int(value as i64)),
        Variant::Int16(value) => Ok(TagValue::Int(value as i64)),
        Variant::UInt16(value) => Ok(TagValue::Int(value as i64)),
        Variant::Int32(value) => Ok(TagValue::Int(value as i64)),
        Variant::UInt32(value) => Ok(TagValue::Int(value as i64)),
        Variant::Int64(value) => Ok(TagValue::Int(value)),
        Variant::UInt64(value) if value <= i64::MAX as u64 => Ok(TagValue::Int(value as i64)),
        Variant::Float(value) => Ok(TagValue::Real(value as f64)),
        Variant::Double(value) => Ok(TagValue::Real(value)),
        Variant::String(value) => Ok(TagValue::String(value.to_string())),
        other => Err(DriverError::UnsupportedType {
            device_type: format!("{other:?}"),
        }),
    }
}

fn tag_value_to_variant(value: TagValue) -> DriverResult<Variant> {
    Ok(match value {
        TagValue::Bool(value) => Variant::Boolean(value),
        TagValue::Int(value) if (i32::MIN as i64..=i32::MAX as i64).contains(&value) => {
            Variant::Int32(value as i32)
        }
        TagValue::Int(value) => Variant::Int64(value),
        TagValue::Real(value) => Variant::Double(value),
        TagValue::String(value) => Variant::String(value.into()),
    })
}

async fn browse_level(
    session: &Arc<Session>,
    root: NodeId,
    depth: usize,
    breadth: usize,
) -> DriverResult<Vec<TagNode>> {
    if depth == 0 {
        return Ok(Vec::new());
    }
    let results = session
        .browse(
            &[BrowseDescription {
                node_id: root,
                browse_direction: BrowseDirection::Forward,
                reference_type_id: ReferenceTypeId::HierarchicalReferences.into(),
                include_subtypes: true,
                node_class_mask: (NodeClassMask::OBJECT | NodeClassMask::VARIABLE).bits(),
                result_mask: BrowseDescriptionResultMask::all().bits(),
            }],
            breadth as u32,
            None,
        )
        .await
        .map_err(map_opcua_error)?;
    let Some(result) = results.into_iter().next() else {
        return Ok(Vec::new());
    };
    if !result.status_code.is_good() {
        return Err(map_status(result.status_code));
    }

    let mut nodes = Vec::new();
    for reference in result
        .references
        .unwrap_or_default()
        .into_iter()
        .take(breadth)
    {
        let node_id = reference.node_id.node_id.clone();
        let address =
            if reference.node_id.server_index == 0 && reference.node_id.namespace_uri.is_null() {
                Some(TagAddress::new(format!("{node_id}")))
            } else {
                None
            };
        let children = if reference.node_class == NodeClass::Object {
            Box::pin(browse_level(session, node_id, depth - 1, breadth)).await?
        } else {
            Vec::new()
        };
        nodes.push(TagNode {
            name: reference.display_name.text.to_string(),
            address,
            data_type: Some(format!("{:?}", reference.node_class)),
            children,
        });
    }
    Ok(nodes)
}

fn map_status(status: StatusCode) -> DriverError {
    if status == StatusCode::BadNodeIdUnknown || status == StatusCode::BadAttributeIdInvalid {
        DriverError::InvalidAddress(status.to_string())
    } else {
        DriverError::RemoteFault {
            code: format!("0x{:08X}", status.bits()),
            message: status.to_string(),
        }
    }
}

fn map_opcua_error(error: opcua::types::Error) -> DriverError {
    map_status(error.status())
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use openwebhmi_driver_api::Driver;

    #[test]
    fn subscription_retains_source_time_before_server_time() {
        let mut sample = DataValue::from(true);
        sample.source_timestamp = Some(DateTime::ymd(2000, 1, 1));
        sample.server_timestamp = Some(DateTime::ymd(2001, 1, 1));
        assert_eq!(notification_timestamp(&sample), 946_684_800_000);
        sample.source_timestamp = Some(DateTime::null());
        assert_eq!(notification_timestamp(&sample), 978_307_200_000);
        sample.source_timestamp = None;
        assert_eq!(notification_timestamp(&sample), 978_307_200_000);
    }

    #[test]
    fn quality_mapping_covers_good_bad_uncertain() {
        assert_eq!(status_to_quality(StatusCode::Good), Quality::Good);
        assert_eq!(status_to_quality(StatusCode::Bad), Quality::Bad);
        assert_eq!(status_to_quality(StatusCode::Uncertain), Quality::Uncertain);
    }

    #[tokio::test]
    async fn metadata_matches_opcua_capabilities() {
        let driver = OpcUaDriver::new();
        let metadata = driver.metadata();
        assert!(metadata.capabilities.native_subscribe);
        assert!(metadata.capabilities.browse);
        assert!(metadata.capabilities.batch_read);
        assert!(metadata.capabilities.batch_write);
    }

    #[test]
    fn secure_defaults() {
        let value = serde_json::to_value(OpcUaConfig::default()).unwrap();
        assert_eq!(value["security_policy"], "Basic256Sha256");
        assert_eq!(value["message_security_mode"], "SignAndEncrypt");
        assert_eq!(value["trust_server_certs"], false);
        assert_eq!(value["verify_server_certs"], true);
    }

    #[test]
    fn incompatible_or_unverified_credentials_are_rejected() {
        let mut config = OpcUaConfig::default();
        let endpoint = configured_endpoint(&config).unwrap();
        assert_eq!(endpoint.security_mode, MessageSecurityMode::SignAndEncrypt);
        assert_eq!(
            SecurityPolicy::from_uri(endpoint.security_policy_uri.as_ref()),
            SecurityPolicy::Basic256Sha256
        );
        config.auth = AuthMode::Username {
            username: "user".into(),
            password: "".into(),
        };
        assert!(configured_endpoint(&config).is_ok());
        config.trust_server_certs = true;
        assert!(configured_endpoint(&config).is_err());
        config.trust_server_certs = false;
        config.verify_server_certs = false;
        assert!(configured_endpoint(&config).is_err());
        config.verify_server_certs = true;
        config.security_policy = Policy::None;
        assert!(configured_endpoint(&config).is_err());
        config.message_security_mode = SecurityMode::None;
        assert!(configured_endpoint(&config).is_err());
    }

    #[cfg(feature = "sim-tests")]
    #[tokio::test]
    async fn transport_loss_ends_stream_before_any_internal_reconnect() {
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = socket.local_addr().unwrap();
        let sim = sim_opcua::start_with_listener(socket).await.unwrap();
        let mut driver = OpcUaDriver::new();
        driver
            .connect(serde_json::json!({
                "endpoint": sim.endpoint(),
                "security_policy": "None",
                "message_security_mode": "None",
                "pki_dir": "./target/opcua-loss-pki"
            }))
            .await
            .unwrap();
        let address = TagAddress::new(format!("ns={};s=Pressure", sim.namespace_index()));
        let mut updates = driver.subscribe(vec![address]).await.unwrap();
        tokio::time::timeout(Duration::from_secs(10), async {
            assert!(updates.next().await.is_some());
            sim.stop_and_wait().await.unwrap();
            let socket = tokio::net::TcpListener::bind(endpoint).await.unwrap();
            tokio::select! {
                result = socket.accept() => panic!("unexpected internal reconnect: {result:?}"),
                () = async { while updates.next().await.is_some() {} } => {}
            }
            assert!(driver.session().is_err());
        })
        .await
        .unwrap();
    }

    #[cfg(feature = "sim-tests")]
    #[tokio::test]
    async fn dropping_stream_deletes_only_its_subscription() {
        let sim = sim_opcua::start_ephemeral().await.unwrap();
        let mut driver = OpcUaDriver::new();
        let config = serde_json::json!({
            "endpoint": sim.endpoint(),
            "security_policy": "None",
            "message_security_mode": "None",
            "pki_dir": "./target/opcua-guard-pki"
        });
        driver.connect(config).await.unwrap();
        let session = driver.session().unwrap();
        let ids = || session.subscription_state().lock().subscription_ids();
        let addresses = vec![TagAddress::new(format!(
            "ns={};s=Pressure",
            sim.namespace_index()
        ))];
        let first = driver.subscribe(addresses.clone()).await.unwrap();
        let first_id = ids().unwrap()[0];
        let second = driver.subscribe(addresses).await.unwrap();
        assert_eq!(ids().unwrap().len(), 2);
        drop(second);
        tokio::time::timeout(Duration::from_secs(3), async {
            while ids() != Some(vec![first_id]) {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        drop(first);
        tokio::time::timeout(Duration::from_secs(3), async {
            while ids().is_some() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        driver.disconnect().await.unwrap();
        sim.stop_and_wait().await.unwrap();
    }
}
