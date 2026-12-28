//! ADS driver implementation.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex as StdMutex, Weak};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use futures_util::stream::{self, BoxStream};
use futures_util::{Stream, StreamExt};
use openwebhmi_driver_api::{
    Capabilities, Driver, DriverError, DriverMetadata, DriverResult, DriverUpdate, TagAddress,
    TagNode, make_metadata,
};
use openwebhmi_protocol::{Quality, TagValue};
use tokio::sync::mpsc;
use tokio_stream::wrappers::UnboundedReceiverStream;

use crate::address::AdsAddress;
use crate::connection::{AdsBackend, AdsConfig, SourceAms, parse_ams_net_id};
use crate::symbols::{
    AdsDataType, SymbolEntry, SymbolTable, decode_ads_value, encode_ads_value, table_from_ads,
};

type SharedClient = Arc<dyn AdsClientLike>;

#[async_trait]
pub(crate) trait AdsClientLike: Send + Sync {
    async fn ensure_running(self: Arc<Self>, port: u16) -> DriverResult<()>;
    async fn symbol_table(&self, port: u16) -> DriverResult<SymbolTable>;
    async fn read_symbol(&self, port: u16, symbol: &str, size: usize) -> DriverResult<Vec<u8>>;
    async fn write_symbol(&self, port: u16, symbol: &str, data: Vec<u8>) -> DriverResult<()>;
    async fn subscribe_symbols(
        &self,
        entries: Vec<SubscriptionEntry>,
        poll_rate_ms: u64,
        updates: mpsc::UnboundedSender<DriverUpdate>,
    ) -> DriverResult<SubscriptionGuard>;
}

struct RealAdsClient {
    client: Arc<StdMutex<ads::Client>>,
    target_net_id: ads::AmsNetId,
    notifications: Arc<NotificationRegistry>,
}

impl RealAdsClient {
    fn connect(config: AdsConfig) -> DriverResult<Self> {
        let target_net_id = ads::AmsNetId(parse_ams_net_id(&config.ams_net_id)?);
        let source = source_from_config(&config.source)?;
        let timeouts = ads::Timeouts::new(Duration::from_millis(config.timeout_ms));
        let endpoint = (config.host.as_str(), config.tcp_port);
        let client = ads::Client::new(endpoint, timeouts, source).map_err(map_ads_error)?;
        // ads-rs clones one competing receiver. Only this thread consumes it.
        // It owns no client reference, so closing the socket ends the loop.
        let receiver = client.get_notification_channel();
        let notifications = Arc::new(NotificationRegistry::default());
        let registry = notifications.clone();
        std::thread::Builder::new()
            .name("ads-notifications".into())
            .spawn(move || {
                while let Ok(notification) = receiver.recv() {
                    for sample in notification.samples() {
                        registry.route(sample.handle, sample.data, sample.timestamp);
                    }
                }
                if let Ok(_registration) = registry.registration.lock()
                    && let Ok(mut state) = registry.state.lock()
                {
                    state.close();
                }
            })
            .map_err(|error| DriverError::Other(error.into()))?;
        Ok(Self {
            client: Arc::new(StdMutex::new(client)),
            target_net_id,
            notifications,
        })
    }

    fn target(&self, port: u16) -> ads::AmsAddr {
        ads::AmsAddr::new(self.target_net_id, port)
    }
}

#[async_trait]
impl AdsClientLike for RealAdsClient {
    async fn ensure_running(self: Arc<Self>, port: u16) -> DriverResult<()> {
        spawn_blocking_driver(move || {
            let guard = self
                .client
                .lock()
                .map_err(|_| DriverError::Other(anyhow::anyhow!("ADS client mutex poisoned")))?;
            let (state, _) = guard
                .device(self.target(port))
                .get_state()
                .map_err(map_ads_error)?;
            if matches!(state, ads::AdsState::Run) {
                Ok(())
            } else {
                Err(DriverError::NotConnected)
            }
        })
        .await
    }

    async fn symbol_table(&self, port: u16) -> DriverResult<SymbolTable> {
        let client = self.client.clone();
        let target = self.target(port);
        spawn_blocking_driver(move || {
            let guard = client
                .lock()
                .map_err(|_| DriverError::Other(anyhow::anyhow!("ADS client mutex poisoned")))?;
            let device = guard.device(target);
            let (symbols, _types) = ads::symbol::get_symbol_info(device).map_err(map_ads_error)?;
            Ok(table_from_ads(symbols))
        })
        .await
    }

    async fn read_symbol(&self, port: u16, symbol: &str, size: usize) -> DriverResult<Vec<u8>> {
        let client = self.client.clone();
        let target = self.target(port);
        let symbol = symbol.to_string();
        spawn_blocking_driver(move || {
            let guard = client
                .lock()
                .map_err(|_| DriverError::Other(anyhow::anyhow!("ADS client mutex poisoned")))?;
            let device = guard.device(target);
            let handle = ads::Handle::new(device, &symbol).map_err(map_ads_error)?;
            let mut bytes = vec![0; size];
            handle.read(&mut bytes).map_err(map_ads_error)?;
            Ok(bytes)
        })
        .await
    }

    async fn write_symbol(&self, port: u16, symbol: &str, data: Vec<u8>) -> DriverResult<()> {
        let client = self.client.clone();
        let target = self.target(port);
        let symbol = symbol.to_string();
        spawn_blocking_driver(move || {
            let guard = client
                .lock()
                .map_err(|_| DriverError::Other(anyhow::anyhow!("ADS client mutex poisoned")))?;
            let device = guard.device(target);
            let handle = ads::Handle::new(device, &symbol).map_err(map_ads_error)?;
            handle.write(&data).map_err(map_ads_error)
        })
        .await
    }

    async fn subscribe_symbols(
        &self,
        entries: Vec<SubscriptionEntry>,
        poll_rate_ms: u64,
        updates: mpsc::UnboundedSender<DriverUpdate>,
    ) -> DriverResult<SubscriptionGuard> {
        let client = self.client.clone();
        let target_net_id = self.target_net_id;
        let notifications = self.notifications.clone();
        spawn_blocking_driver(move || {
            let mut subscription = TcpSubscription {
                client: Arc::downgrade(&client),
                target_net_id,
                notifications,
                handles: Vec::with_capacity(entries.len()),
            };
            let guard = client
                .lock()
                .map_err(|_| DriverError::Other(anyhow::anyhow!("ADS client mutex poisoned")))?;
            for entry in entries {
                subscription.register(entry, &updates, |entry| {
                    let device = guard.device(ads::AmsAddr::new(target_net_id, entry.port));
                    let attributes = ads::notif::Attributes::new(
                        entry.size,
                        ads::notif::TransmissionMode::ServerOnChange,
                        Duration::from_millis(poll_rate_ms),
                        Duration::from_millis(poll_rate_ms),
                    );
                    device
                        .add_notification(entry.index_group, entry.index_offset, &attributes)
                        .map_err(map_ads_error)
                })?;
            }
            Ok(SubscriptionGuard::backend(subscription))
        })
        .await
    }
}

/// Beckhoff TwinCAT ADS client driver.
#[derive(Default)]
pub struct AdsDriver {
    client: Option<SharedClient>,
    config: Option<AdsConfig>,
    symbols_by_port: BTreeMap<u16, SymbolTable>,
}

impl AdsDriver {
    /// Construct a disconnected ADS driver.
    pub fn new() -> Self {
        Self::default()
    }

    #[cfg(test)]
    fn with_client(client: Arc<dyn AdsClientLike>, config: AdsConfig, table: SymbolTable) -> Self {
        Self {
            client: Some(client),
            config: Some(config),
            symbols_by_port: BTreeMap::from([(851, table)]),
        }
    }

    fn client(&self) -> DriverResult<SharedClient> {
        self.client.clone().ok_or(DriverError::NotConnected)
    }

    async fn resolve(&self, address: &TagAddress) -> DriverResult<ResolvedSymbol> {
        let address = parse_address(address)?;
        let table = self.symbols_by_port.get(&address.port).ok_or_else(|| {
            DriverError::InvalidAddress(format!("ADS port {} was not browsed", address.port))
        })?;
        let entry = table
            .get(&address.symbol)
            .ok_or_else(|| DriverError::InvalidAddress(address.symbol.clone()))?;
        let data_type = entry
            .data_type
            .ok_or_else(|| DriverError::UnsupportedType {
                device_type: entry.type_name.clone(),
            })?;
        Ok(ResolvedSymbol {
            port: address.port,
            symbol: address.symbol,
            entry: entry.clone(),
            data_type,
        })
    }
}

#[async_trait]
impl Driver for AdsDriver {
    fn metadata(&self) -> DriverMetadata {
        make_metadata(
            "Beckhoff",
            "TwinCAT ADS",
            env!("CARGO_PKG_VERSION"),
            Capabilities::new(true, true, true, true),
        )
    }

    async fn connect(&mut self, config: serde_json::Value) -> DriverResult<()> {
        let config = AdsConfig::from_value(config)?;
        let client = connect_client(config.clone())?;
        let mut symbols_by_port = BTreeMap::new();
        for port in &config.ports {
            symbols_by_port.insert(*port, client.symbol_table(*port).await?);
        }
        self.symbols_by_port = symbols_by_port;
        self.client = Some(client);
        self.config = Some(config);
        Ok(())
    }

    async fn disconnect(&mut self) -> DriverResult<()> {
        self.client = None;
        self.symbols_by_port.clear();
        Ok(())
    }

    async fn browse(&self, path: Option<&str>) -> DriverResult<Vec<TagNode>> {
        Ok(self
            .symbols_by_port
            .iter()
            .flat_map(|(port, table)| {
                table.browse(path).into_iter().map(move |mut node| {
                    if let Some(address) = &node.address {
                        node.address = Some(TagAddress::new(format!("{port}:{}", address.raw)));
                    }
                    node
                })
            })
            .collect())
    }

    async fn read(&self, address: &TagAddress) -> DriverResult<TagValue> {
        let resolved = self.resolve(address).await?;
        let bytes = self
            .client()?
            .read_symbol(resolved.port, &resolved.symbol, resolved.entry.size)
            .await?;
        decode_ads_value(resolved.data_type, &bytes)
    }

    async fn write(&self, address: &TagAddress, value: TagValue) -> DriverResult<()> {
        let resolved = self.resolve(address).await?;
        let bytes = encode_ads_value(resolved.data_type, value, resolved.entry.size)?;
        let client = self.client()?;
        client.clone().ensure_running(resolved.port).await?;
        client
            .write_symbol(resolved.port, &resolved.symbol, bytes)
            .await
    }

    async fn subscribe(
        &self,
        addresses: Vec<TagAddress>,
    ) -> DriverResult<BoxStream<'static, DriverUpdate>> {
        if addresses.is_empty() {
            return Ok(Box::pin(stream::empty()));
        }

        let (tx, rx) = mpsc::unbounded_channel();
        let mut entries = Vec::with_capacity(addresses.len());
        for address in addresses {
            let resolved = match self.resolve(&address).await {
                Ok(resolved) => resolved,
                Err(
                    error @ (DriverError::InvalidAddress(_) | DriverError::UnsupportedType { .. }),
                ) => {
                    let _ = tx.send(update_from_result(address, Err(error), now_ms()));
                    continue;
                }
                Err(error) => return Err(error),
            };
            entries.push(SubscriptionEntry {
                raw: address,
                port: resolved.port,
                index_group: resolved.entry.index_group,
                index_offset: resolved.entry.index_offset,
                size: resolved.entry.size,
                data_type: resolved.data_type,
            });
        }

        if entries.is_empty() {
            return Ok(Box::pin(stream::unfold(
                (rx, tx),
                |(mut rx, tx)| async move { rx.recv().await.map(|update| (update, (rx, tx))) },
            )));
        }
        let poll_rate_ms = self
            .config
            .as_ref()
            .map(|config| config.poll_rate_ms)
            .unwrap_or(250)
            .max(10);
        let client = self.client()?;
        let ports = entries
            .iter()
            .map(|entry| entry.port)
            .collect::<BTreeSet<_>>();
        for &port in &ports {
            client.clone().ensure_running(port).await?;
        }
        let guard = client.subscribe_symbols(entries, poll_rate_ms, tx).await?;
        let client = Arc::downgrade(&client);
        // On-change callbacks can stay silent indefinitely, including after PLC STOP.
        // Ending the stream lets the gateway invalidate all tags and re-browse symbols.
        let lost = async move {
            loop {
                for &port in &ports {
                    let Some(client) = client.upgrade() else {
                        return;
                    };
                    if let Err(error) = client.ensure_running(port).await {
                        tracing::warn!(port, %error, "ADS runtime unavailable or not running");
                        return;
                    }
                }
                tokio::time::sleep(Duration::from_millis(poll_rate_ms.clamp(250, 1000))).await;
            }
        };
        Ok(Box::pin(
            GuardedUpdateStream {
                inner: UnboundedReceiverStream::new(rx),
                _guard: guard,
            }
            .take_until(lost),
        ))
    }
}

#[derive(Clone)]
pub(crate) struct SubscriptionEntry {
    pub(crate) raw: TagAddress,
    pub(crate) port: u16,
    pub(crate) index_group: u32,
    pub(crate) index_offset: u32,
    pub(crate) size: usize,
    pub(crate) data_type: AdsDataType,
}

pub(crate) struct SubscriptionGuard {
    _backend: Box<dyn Send + Sync>,
}

impl SubscriptionGuard {
    pub(crate) fn backend(guard: impl Send + Sync + 'static) -> Self {
        Self {
            _backend: Box::new(guard),
        }
    }
}

struct NotificationRoute {
    entry: SubscriptionEntry,
    updates: mpsc::UnboundedSender<DriverUpdate>,
}

#[derive(Default)]
struct NotificationRegistry {
    // The first sample can precede the add reply. Only the blocking receiver
    // waits for that reply; stream Drop never waits for network I/O.
    registration: StdMutex<()>,
    state: StdMutex<NotificationState>,
}

#[derive(Default)]
struct NotificationState {
    closed: bool,
    routes: BTreeMap<ads::notif::Handle, Arc<NotificationRoute>>,
}

impl NotificationState {
    fn close(&mut self) {
        self.closed = true;
        self.routes.clear();
    }
}

impl NotificationRegistry {
    fn route(&self, handle: ads::notif::Handle, data: &[u8], filetime: u64) {
        let route = {
            let Ok(_registration) = self.registration.lock() else {
                return;
            };
            let Ok(state) = self.state.lock() else {
                return;
            };
            state.routes.get(&handle).cloned()
        };
        let Some(route) = route else {
            tracing::debug!(handle, "ignoring unregistered ADS notification");
            return;
        };
        let _ = route
            .updates
            .send(notification_update(&route.entry, data, filetime));
    }
}

struct TcpSubscription {
    client: Weak<StdMutex<ads::Client>>,
    target_net_id: ads::AmsNetId,
    notifications: Arc<NotificationRegistry>,
    handles: Vec<(u16, ads::notif::Handle)>,
}

impl TcpSubscription {
    fn register(
        &mut self,
        entry: SubscriptionEntry,
        updates: &mpsc::UnboundedSender<DriverUpdate>,
        add: impl FnOnce(&SubscriptionEntry) -> DriverResult<ads::notif::Handle>,
    ) -> DriverResult<()> {
        let _registration =
            self.notifications.registration.lock().map_err(|_| {
                DriverError::Other(anyhow::anyhow!("ADS registration mutex poisoned"))
            })?;
        let state = || {
            self.notifications
                .state
                .lock()
                .map_err(|_| DriverError::Other(anyhow::anyhow!("ADS routes mutex poisoned")))
        };
        if state()?.closed {
            return Err(DriverError::NotConnected);
        }
        let handle = add(&entry)?;
        let mut state = state()?;
        // ads-rs samples omit the source port. A duplicate handle cannot
        // unambiguously identify a route across two runtimes.
        if let Some(active) = state.routes.get(&handle) {
            if active.entry.port != entry.port {
                self.handles.push((entry.port, handle));
            }
            state.close();
            return Err(DriverError::Other(anyhow::anyhow!(
                "duplicate active ADS notification handle {handle} on port {}; reconnect required",
                entry.port
            )));
        }
        self.handles.push((entry.port, handle));
        state.routes.insert(
            handle,
            Arc::new(NotificationRoute {
                entry,
                updates: updates.clone(),
            }),
        );
        Ok(())
    }
}

impl Drop for TcpSubscription {
    fn drop(&mut self) {
        if let Ok(mut state) = self.notifications.state.lock() {
            for &(_, handle) in &self.handles {
                state.routes.remove(&handle);
            }
        }
        let Some(client) = self.client.upgrade() else {
            return;
        };
        let target_net_id = self.target_net_id;
        let handles = std::mem::take(&mut self.handles);
        std::thread::spawn(move || {
            let Ok(guard) = client.lock() else {
                return;
            };
            for (port, handle) in handles {
                let device = guard.device(ads::AmsAddr::new(target_net_id, port));
                let _ = device.delete_notification(handle);
            }
        });
    }
}

struct GuardedUpdateStream {
    inner: UnboundedReceiverStream<DriverUpdate>,
    _guard: SubscriptionGuard,
}

impl Stream for GuardedUpdateStream {
    type Item = DriverUpdate;

    fn poll_next(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Self::Item>> {
        std::pin::Pin::new(&mut self.inner).poll_next(cx)
    }
}

struct ResolvedSymbol {
    port: u16,
    symbol: String,
    entry: SymbolEntry,
    data_type: AdsDataType,
}

fn source_from_config(source: &SourceAms) -> DriverResult<ads::Source> {
    match source {
        SourceAms::Auto => Ok(ads::Source::Auto),
        SourceAms::Request => Ok(ads::Source::Request),
        SourceAms::Explicit { net_id, port } => Ok(ads::Source::Addr(ads::AmsAddr::new(
            ads::AmsNetId(parse_ams_net_id(net_id)?),
            port.unwrap_or(58_913),
        ))),
    }
}

fn connect_client(config: AdsConfig) -> DriverResult<SharedClient> {
    match config.backend {
        AdsBackend::AdsRsTcp => Ok(Arc::new(RealAdsClient::connect(config)?) as SharedClient),
        AdsBackend::TwincatRouter => connect_twin_cat_router(config),
        AdsBackend::Auto => connect_auto(config),
    }
}

fn connect_auto(config: AdsConfig) -> DriverResult<SharedClient> {
    #[cfg(windows)]
    {
        match connect_twin_cat_router(config.clone()) {
            Ok(client) => return Ok(client),
            Err(err) => {
                tracing::debug!(
                    "TwinCAT router ADS backend unavailable, falling back to ads-rs: {err}"
                );
            }
        }
    }

    Ok(Arc::new(RealAdsClient::connect(config)?) as SharedClient)
}

fn connect_twin_cat_router(config: AdsConfig) -> DriverResult<SharedClient> {
    #[cfg(windows)]
    {
        Ok(Arc::new(crate::twincat_router::TcAdsClient::connect(config)?) as SharedClient)
    }

    #[cfg(not(windows))]
    {
        let _ = config;
        Err(DriverError::UnsupportedType {
            device_type: "TwinCAT router backend requires Windows and Beckhoff TcAdsDll.dll"
                .to_string(),
        })
    }
}

pub(crate) async fn spawn_blocking_driver<T>(
    f: impl FnOnce() -> DriverResult<T> + Send + 'static,
) -> DriverResult<T>
where
    T: Send + 'static,
{
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|err| DriverError::Other(anyhow::anyhow!("ADS blocking task failed: {err}")))?
}

fn parse_address(address: &TagAddress) -> DriverResult<AdsAddress> {
    AdsAddress::parse(&address.raw).map_err(|err| DriverError::InvalidAddress(err.to_string()))
}

fn map_ads_error(error: ads::Error) -> DriverError {
    let message = error.to_string();
    if message.to_ascii_lowercase().contains("symbol") {
        DriverError::InvalidAddress(message)
    } else {
        DriverError::RemoteFault {
            code: "ads".to_string(),
            message,
        }
    }
}

// Both ADS transports carry Windows FILETIME (100 ns ticks since 1601 UTC).
// ads-rs exposes the raw stamp even though its Sample comment says nanoseconds.
fn filetime_unix_ms(filetime: u64) -> Option<u64> {
    const UNIX_EPOCH_TICKS: u64 = 116_444_736_000_000_000;
    if filetime > i64::MAX as u64 {
        return None;
    }
    Some(filetime.checked_sub(UNIX_EPOCH_TICKS)? / 10_000)
}

pub(crate) fn notification_update(
    entry: &SubscriptionEntry,
    data: &[u8],
    filetime: u64,
) -> DriverUpdate {
    if data.is_empty() || data.len() != entry.size {
        return invalid_notification_size(entry, data.len());
    }
    let result = decode_ads_value(entry.data_type, data);
    let observed = match &result {
        Ok(_) => filetime_unix_ms(filetime).unwrap_or_else(now_ms),
        Err(_) => now_ms(),
    };
    update_from_result(entry.raw.clone(), result, observed)
}

pub(crate) fn invalid_notification_size(entry: &SubscriptionEntry, length: usize) -> DriverUpdate {
    let error = DriverError::RemoteFault {
        code: "ads-notification-size".into(),
        message: format!("expected {} bytes, received {length}", entry.size),
    };
    update_from_result(entry.raw.clone(), Err(error), now_ms())
}

fn update_from_result(
    address: TagAddress,
    result: DriverResult<TagValue>,
    ts_ms: u64,
) -> DriverUpdate {
    match result {
        Ok(value) => DriverUpdate {
            address,
            value,
            quality: Quality::Good,
            ts_ms,
        },
        Err(error) => DriverUpdate {
            address,
            value: TagValue::String(error.to_string()),
            quality: error.into_quality(),
            ts_ms,
        },
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use futures_util::FutureExt;
    use openwebhmi_driver_api::DriverEvent;
    use std::collections::VecDeque;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::*;

    fn notification_entry(name: &str) -> SubscriptionEntry {
        SubscriptionEntry {
            raw: TagAddress::new(name),
            port: 851,
            index_group: 0x4020,
            index_offset: 0,
            size: 4,
            data_type: AdsDataType::Real,
        }
    }

    #[test]
    fn missing_ads_sample_is_bad_and_an_explicit_zero_recovers() {
        let mut entry = notification_entry("running");
        entry.data_type = AdsDataType::Bool;
        entry.size = 1;
        let filetime = 125_911_584_001_239_999;
        for malformed in [&[][..], &[0, 0][..]] {
            let invalid = notification_update(&entry, malformed, filetime);
            assert_eq!(invalid.quality, Quality::Bad, "{invalid:?}");
            assert_ne!(invalid.value, TagValue::Bool(false));
        }
        let recovered = notification_update(&entry, &[0], filetime);
        assert_eq!(recovered.quality, Quality::Good);
        assert_eq!(recovered.value, TagValue::Bool(false));
        assert_eq!(recovered.ts_ms, 946_684_800_123);
    }

    #[test]
    fn ads_filetime_distinguishes_missing_and_pre_epoch_stamps_from_unix_zero() {
        for unavailable in [0, 116_444_735_999_999_999, u64::MAX] {
            assert_eq!(filetime_unix_ms(unavailable), None);
        }
        assert_eq!(filetime_unix_ms(116_444_736_000_000_000), Some(0));
        assert_eq!(filetime_unix_ms(116_444_736_000_019_999), Some(1));
    }

    fn subscription(registry: &Arc<NotificationRegistry>) -> TcpSubscription {
        TcpSubscription {
            client: Weak::new(),
            target_net_id: ads::AmsNetId([0; 6]),
            notifications: registry.clone(),
            handles: Vec::new(),
        }
    }

    #[test]
    fn notification_handover_keeps_both_routes_live() {
        let registry = Arc::new(NotificationRegistry::default());
        let mut original = subscription(&registry);
        let mut replacement = subscription(&registry);
        let (first, mut old) = mpsc::unbounded_channel();
        let (second, mut new) = mpsc::unbounded_channel();
        original
            .register(notification_entry("speed"), &first, |_| Ok(11))
            .unwrap();
        let original = SubscriptionGuard::backend(original);
        std::thread::scope(|scope| {
            replacement
                .register(notification_entry("speed"), &second, |_| {
                    let (started, waiting) = std::sync::mpsc::channel();
                    let receiver = registry.clone();
                    scope.spawn(move || {
                        started.send(()).unwrap();
                        receiver.route(11, &1_f32.to_le_bytes(), 0);
                        receiver.route(22, &2_f32.to_le_bytes(), 0);
                    });
                    waiting.recv().unwrap();
                    Ok(22)
                })
                .unwrap();
        });
        drop(original);
        registry.route(22, &3_f32.to_le_bytes(), 0);
        assert_eq!(old.try_recv().unwrap().value, TagValue::Real(1.));
        assert_eq!(new.try_recv().unwrap().value, TagValue::Real(2.));
        assert_eq!(new.try_recv().unwrap().value, TagValue::Real(3.));
    }

    #[test]
    fn notification_drop_removes_only_its_routes() {
        let registry = Arc::new(NotificationRegistry::default());
        let mut original = subscription(&registry);
        let mut survivor = subscription(&registry);
        let (first, mut old) = mpsc::unbounded_channel();
        let (second, mut live) = mpsc::unbounded_channel();
        original
            .register(notification_entry("old"), &first, |_| Ok(11))
            .unwrap();
        survivor
            .register(notification_entry("live"), &second, |_| Ok(22))
            .unwrap();
        drop(SubscriptionGuard::backend(original));
        registry.route(11, &1_f32.to_le_bytes(), 0);
        registry.route(22, &2_f32.to_le_bytes(), 0);
        assert!(old.try_recv().is_err());
        assert_eq!(live.try_recv().unwrap().value, TagValue::Real(2.));
        assert!(live.try_recv().is_err());
    }

    #[test]
    fn notification_duplicate_port_handle_closes_all_routes_until_reconnect() {
        let registry = Arc::new(NotificationRegistry::default());
        let mut original = subscription(&registry);
        let mut rejected = subscription(&registry);
        let (first, mut live) = mpsc::unbounded_channel();
        let (second, mut other) = mpsc::unbounded_channel();
        original
            .register(notification_entry("live"), &first, |_| Ok(11))
            .unwrap();
        rejected
            .register(notification_entry("partial"), &second, |_| Ok(22))
            .unwrap();
        let mut entry = notification_entry("duplicate");
        entry.port = 852;
        assert!(rejected.register(entry, &second, |_| Ok(11)).is_err());
        drop(rejected);
        registry.route(11, &1_f32.to_le_bytes(), 0);
        registry.route(22, &2_f32.to_le_bytes(), 0);
        assert!(other.try_recv().is_err());
        assert!(live.try_recv().is_err());
        assert!(matches!(
            original.register(notification_entry("retry"), &first, |_| Ok(33)),
            Err(DriverError::NotConnected)
        ));
    }

    // Exercise the real ads-rs channel. A single packet is indivisible even when
    // two competing receiver threads are both waiting for their own handles.
    fn reply_to_registration(socket: &mut TcpStream, handle: u32) -> [u8; 38] {
        let mut header = [0; 38];
        socket.read_exact(&mut header).unwrap();
        assert_eq!(header[22..24], 6_u16.to_le_bytes());
        socket.read_exact(&mut [0; 40]).unwrap();
        header[6..22].rotate_left(8);
        header[2..6].copy_from_slice(&40_u32.to_le_bytes());
        header[24..26].copy_from_slice(&5_u16.to_le_bytes());
        header[26..30].copy_from_slice(&8_u32.to_le_bytes());
        socket.write_all(&header).unwrap();
        socket.write_all(&[0; 4]).unwrap();
        socket.write_all(&handle.to_le_bytes()).unwrap();
        header
    }

    #[tokio::test]
    async fn notification_fan_out_delivers_every_sample() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let config = AdsConfig {
            tcp_port: listener.local_addr().unwrap().port(),
            source: SourceAms::Auto,
            ..AdsConfig::default()
        };
        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            reply_to_registration(&mut socket, 11);
            let mut header = reply_to_registration(&mut socket, 22);
            let samples = [(11_u32, 1_f32), (22, 2.), (11, 3.), (22, 4.)];
            let mut payload = Vec::new();
            payload.extend(1_u32.to_le_bytes());
            payload.extend(125_911_584_001_239_999_u64.to_le_bytes());
            payload.extend((samples.len() as u32).to_le_bytes());
            for (handle, value) in samples {
                payload.extend(handle.to_le_bytes());
                payload.extend(4_u32.to_le_bytes());
                payload.extend(value.to_le_bytes());
            }
            let length = payload.len() as u32;
            header[2..6].copy_from_slice(&(36 + length).to_le_bytes());
            header[22..24].copy_from_slice(&8_u16.to_le_bytes());
            header[24..26].copy_from_slice(&4_u16.to_le_bytes());
            header[26..30].copy_from_slice(&(4 + length).to_le_bytes());
            socket.write_all(&header).unwrap();
            socket.write_all(&length.to_le_bytes()).unwrap();
            socket.write_all(&payload).unwrap();
        });
        let client = RealAdsClient::connect(config).unwrap();
        let (first, mut first_updates) = mpsc::unbounded_channel();
        let (second, mut second_updates) = mpsc::unbounded_channel();
        let _first = client
            .subscribe_symbols(vec![notification_entry("first")], 50, first)
            .await
            .unwrap();
        let _second = client
            .subscribe_symbols(vec![notification_entry("second")], 50, second)
            .await
            .unwrap();
        server.join().unwrap();
        for (name, updates, expected) in [
            ("first", &mut first_updates, [1., 3.]),
            ("second", &mut second_updates, [2., 4.]),
        ] {
            let mut received = Vec::new();
            while let Some(update) = updates.recv().await {
                assert_eq!(update.address.raw, name);
                assert_eq!(update.ts_ms, 946_684_800_123);
                received.push(update.value);
            }
            assert_eq!(received, expected.map(TagValue::Real));
        }
    }

    #[derive(Default)]
    struct MockAdsClient {
        stopped: AtomicBool,
        sender: StdMutex<Option<mpsc::UnboundedSender<DriverUpdate>>>,
        reads: StdMutex<VecDeque<Vec<u8>>>,
        writes: StdMutex<Vec<(u16, String, Vec<u8>)>>,
    }

    #[async_trait]
    impl AdsClientLike for MockAdsClient {
        async fn ensure_running(self: Arc<Self>, _port: u16) -> DriverResult<()> {
            if self.stopped.load(Ordering::SeqCst) {
                Err(DriverError::NotConnected)
            } else {
                Ok(())
            }
        }

        async fn symbol_table(&self, _port: u16) -> DriverResult<SymbolTable> {
            Ok(test_table())
        }

        async fn read_symbol(
            &self,
            _port: u16,
            _symbol: &str,
            _size: usize,
        ) -> DriverResult<Vec<u8>> {
            Ok(self.reads.lock().unwrap().pop_front().unwrap_or_default())
        }

        async fn write_symbol(&self, port: u16, symbol: &str, data: Vec<u8>) -> DriverResult<()> {
            self.writes
                .lock()
                .unwrap()
                .push((port, symbol.to_string(), data));
            Ok(())
        }

        async fn subscribe_symbols(
            &self,
            entries: Vec<SubscriptionEntry>,
            _poll_rate_ms: u64,
            updates: mpsc::UnboundedSender<DriverUpdate>,
        ) -> DriverResult<SubscriptionGuard> {
            *self.sender.lock().unwrap() = Some(updates.clone());
            for entry in entries {
                let _ = updates.send(update_from_result(
                    entry.raw,
                    Ok(TagValue::Real(12.5)),
                    now_ms(),
                ));
            }
            Ok(SubscriptionGuard::backend(()))
        }
    }

    #[tokio::test]
    async fn reads_symbol_by_handle_path() {
        let client = Arc::new(MockAdsClient::default());
        client
            .reads
            .lock()
            .unwrap()
            .push_back(12.5_f32.to_le_bytes().to_vec());
        let driver = AdsDriver::with_client(client, AdsConfig::default(), test_table());

        let value = driver
            .read(&TagAddress::new("851:MAIN.Speed"))
            .await
            .unwrap();

        assert_eq!(value, TagValue::Real(12.5));
    }

    #[tokio::test]
    async fn stopped_plc_rejects_writes_before_the_next_subscription_check() {
        let client = Arc::new(MockAdsClient::default());
        let driver = AdsDriver::with_client(client.clone(), AdsConfig::default(), test_table());
        client.stopped.store(true, Ordering::SeqCst);
        let result = driver
            .write(&TagAddress::new("851:MAIN.Speed"), TagValue::Real(10.0))
            .await;
        assert!(matches!(result, Err(DriverError::NotConnected)));
        assert!(client.writes.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn writes_symbol_bytes() {
        let client = Arc::new(MockAdsClient::default());
        let driver = AdsDriver::with_client(client.clone(), AdsConfig::default(), test_table());

        driver
            .write(&TagAddress::new("851:MAIN.Speed"), TagValue::Real(10.0))
            .await
            .unwrap();

        let writes = client.writes.lock().unwrap();
        assert_eq!(writes.len(), 1);
        assert_eq!(writes[0].0, 851);
        assert_eq!(writes[0].1, "MAIN.Speed");
        assert_eq!(writes[0].2, 10.0_f32.to_le_bytes());
    }

    #[tokio::test]
    async fn subscribes_with_native_updates() {
        let client = Arc::new(MockAdsClient::default());
        let driver = AdsDriver::with_client(client, AdsConfig::default(), test_table());
        let mut stream = driver
            .subscribe(vec![
                TagAddress::new("851:MAIN.Missing"),
                TagAddress::new("851:MAIN.Speed"),
            ])
            .await
            .unwrap();

        let bad = futures_util::StreamExt::next(&mut stream).await.unwrap();
        assert_eq!(bad.quality, Quality::Bad);
        assert_eq!(bad.address.raw, "851:MAIN.Missing");
        let update = futures_util::StreamExt::next(&mut stream).await.unwrap();
        assert_eq!(update.address.raw, "851:MAIN.Speed");
        assert_eq!(update.quality, Quality::Good);
    }

    #[tokio::test]
    async fn stopped_plc_disconnects_even_with_queued_good_notifications() {
        let client = Arc::new(MockAdsClient::default());
        let driver = AdsDriver::with_client(client.clone(), AdsConfig::default(), test_table());
        let address = TagAddress::new("851:MAIN.Speed");
        let mut events = driver
            .subscribe_events(vec![address.clone()])
            .await
            .unwrap();
        client.stopped.store(true, Ordering::SeqCst);
        let next = futures_util::StreamExt::next(&mut events).now_or_never();
        assert!(matches!(next, Some(Some(DriverEvent::Disconnected))));
        assert!(driver.subscribe(vec![address.clone()]).await.is_err());
        client.stopped.store(false, Ordering::SeqCst);
        let mut fresh = driver.subscribe(vec![address]).await.unwrap();
        assert_eq!(
            futures_util::StreamExt::next(&mut fresh)
                .await
                .unwrap()
                .quality,
            Quality::Good
        );
    }

    fn test_table() -> SymbolTable {
        SymbolTable::new([SymbolEntry {
            name: "MAIN.Speed".to_string(),
            index_group: 0x4020,
            index_offset: 0,
            type_name: "REAL".to_string(),
            size: 4,
            base_type: 4,
            data_type: Some(AdsDataType::Real),
        }])
    }
}
