//! Windows TwinCAT-router ADS backend using Beckhoff `TcAdsDll.dll`.

use std::collections::HashMap;
use std::ffi::{CString, OsStr, c_char, c_void};
use std::os::windows::ffi::OsStrExt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, LazyLock, Mutex as StdMutex};

use async_trait::async_trait;
use openwebhmi_driver_api::{DriverError, DriverResult, DriverUpdate};
use tokio::sync::mpsc;

use crate::connection::{AdsConfig, parse_ams_net_id};
use crate::driver::{
    AdsClientLike, SubscriptionEntry, SubscriptionGuard, now_ms, spawn_blocking_driver,
    update_from_result,
};
use crate::symbols::{AdsDataType, SymbolEntry, SymbolTable};

const ADSIGRP_SYM_HNDBYNAME: u32 = 0xF003;
const ADSIGRP_SYM_VALBYHND: u32 = 0xF005;
const ADSIGRP_SYM_RELEASEHND: u32 = 0xF006;
const ADSIGRP_SYM_UPLOAD: u32 = 0xF00B;
const ADSIGRP_SYM_UPLOADINFO: u32 = 0xF00C;
const ADSIGRP_SYM_UPLOADINFO2: u32 = 0xF00F;

#[repr(C)]
#[derive(Clone, Copy)]
struct AmsNetId {
    b: [u8; 6],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct AmsAddr {
    net_id: AmsNetId,
    port: u16,
}

type AdsReadState = unsafe extern "system" fn(i32, *const AmsAddr, *mut u16, *mut u16) -> i32;
type AdsPortOpenEx = unsafe extern "system" fn() -> i32;
type AdsPortCloseEx = unsafe extern "system" fn(i32) -> i32;
type AdsSyncReadReqEx2 =
    unsafe extern "system" fn(i32, *const AmsAddr, u32, u32, u32, *mut c_void, *mut u32) -> i32;
type AdsSyncWriteReqEx =
    unsafe extern "system" fn(i32, *const AmsAddr, u32, u32, u32, *const c_void) -> i32;
type AdsSyncReadWriteReqEx2 = unsafe extern "system" fn(
    i32,
    *const AmsAddr,
    u32,
    u32,
    u32,
    *mut c_void,
    u32,
    *const c_void,
    *mut u32,
) -> i32;
type AdsNotificationCallback =
    unsafe extern "system" fn(*const AmsAddr, *const AdsNotificationHeader, u32);
type AdsSyncAddDeviceNotificationReqEx = unsafe extern "system" fn(
    i32,
    *const AmsAddr,
    u32,
    u32,
    *const AdsNotificationAttrib,
    AdsNotificationCallback,
    u32,
    *mut u32,
) -> i32;
type AdsSyncDelDeviceNotificationReqEx = unsafe extern "system" fn(i32, *const AmsAddr, u32) -> i32;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct AdsNotificationAttrib {
    cb_length: u32,
    trans_mode: u32,
    max_delay: u32,
    cycle_time: u32,
}

// TcAdsDef.h packs the callback header at one-byte alignment. Its trailing
// data array starts directly after cbSampleSize.
#[repr(C, packed)]
#[derive(Clone, Copy, Debug)]
struct AdsNotificationHeader {
    notification_handle: u32,
    timestamp: i64,
    sample_size: u32,
}

const ADS_NOTIFICATION_TRANS_SERVER_ON_CHANGE: u32 = 4;

static NOTIFICATION_REGISTRY: LazyLock<StdMutex<HashMap<u32, Arc<NotificationContext>>>> =
    LazyLock::new(|| StdMutex::new(HashMap::new()));
static NOTIFICATION_ID_COUNTER: AtomicU32 = AtomicU32::new(1);

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
    fn FreeLibrary(module: *mut c_void) -> i32;
}

struct LibraryHandle(*mut c_void);

unsafe impl Send for LibraryHandle {}
unsafe impl Sync for LibraryHandle {}

impl Drop for LibraryHandle {
    fn drop(&mut self) {
        let _ = unsafe { FreeLibrary(self.0) };
    }
}

struct TcAdsApi {
    _library: LibraryHandle,
    read_state: AdsReadState,
    port_open: AdsPortOpenEx,
    port_close: AdsPortCloseEx,
    read: AdsSyncReadReqEx2,
    write: AdsSyncWriteReqEx,
    read_write: AdsSyncReadWriteReqEx2,
    add_notification: AdsSyncAddDeviceNotificationReqEx,
    del_notification: AdsSyncDelDeviceNotificationReqEx,
}

impl TcAdsApi {
    fn load() -> DriverResult<Self> {
        let mut errors = Vec::new();
        for path in tc_ads_dll_candidates() {
            let encoded = wide_null(&path);
            let module = unsafe { LoadLibraryW(encoded.as_ptr()) };
            if module.is_null() {
                errors.push(path);
            } else {
                return unsafe { Self::from_library(LibraryHandle(module)) };
            }
        }

        Err(DriverError::Other(anyhow::anyhow!(
            "could not load Beckhoff TcAdsDll.dll from candidates: {}",
            errors.join("; ")
        )))
    }

    unsafe fn from_library(library: LibraryHandle) -> DriverResult<Self> {
        unsafe {
            let port_open = load_symbol::<AdsPortOpenEx>(&library, "AdsPortOpenEx")?;
            let port_close = load_symbol::<AdsPortCloseEx>(&library, "AdsPortCloseEx")?;
            let read = load_symbol::<AdsSyncReadReqEx2>(&library, "AdsSyncReadReqEx2")?;
            let write = load_symbol::<AdsSyncWriteReqEx>(&library, "AdsSyncWriteReqEx")?;
            let read_write =
                load_symbol::<AdsSyncReadWriteReqEx2>(&library, "AdsSyncReadWriteReqEx2")?;
            let add_notification = load_symbol::<AdsSyncAddDeviceNotificationReqEx>(
                &library,
                "AdsSyncAddDeviceNotificationReqEx",
            )?;
            let del_notification = load_symbol::<AdsSyncDelDeviceNotificationReqEx>(
                &library,
                "AdsSyncDelDeviceNotificationReqEx",
            )?;

            Ok(Self {
                read_state: load_symbol::<AdsReadState>(&library, "AdsSyncReadStateReqEx")?,
                _library: library,
                port_open,
                port_close,
                read,
                write,
                read_write,
                add_notification,
                del_notification,
            })
        }
    }
}

unsafe fn load_symbol<T>(library: &LibraryHandle, name: &str) -> DriverResult<T>
where
    T: Copy,
{
    unsafe {
        let raw = CString::new(name).expect("static export names do not contain nul");
        let symbol = GetProcAddress(library.0, raw.as_ptr());
        if symbol.is_null() {
            return Err(DriverError::Other(anyhow::anyhow!(
                "TcAdsDll.dll does not export {name}"
            )));
        }
        Ok(std::mem::transmute_copy(&symbol))
    }
}

fn tc_ads_dll_candidates() -> Vec<String> {
    vec![
        "TcAdsDll.dll".to_string(),
        r"C:\TwinCAT\Common64\TcAdsDll.dll".to_string(),
        r"C:\TwinCAT\AdsApi\TcAdsDll\x64\TcAdsDll.dll".to_string(),
        r"C:\TwinCAT\Common32\TcAdsDll.dll".to_string(),
        r"C:\TwinCAT\AdsApi\TcAdsDll\TcAdsDll.dll".to_string(),
    ]
}

fn wide_null(path: &str) -> Vec<u16> {
    OsStr::new(path).encode_wide().chain(Some(0)).collect()
}

/// ADS client routed through the locally installed TwinCAT router.
pub(crate) struct TcAdsClient {
    api: Arc<TcAdsApi>,
    call_lock: Arc<StdMutex<()>>,
    port: i32,
    target_net_id: [u8; 6],
}

impl TcAdsClient {
    pub(crate) fn connect(config: AdsConfig) -> DriverResult<Self> {
        let api = Arc::new(TcAdsApi::load()?);
        let port = unsafe { (api.port_open)() };
        if port <= 0 {
            return Err(DriverError::RemoteFault {
                code: "ads-dll-open-port".to_string(),
                message: format!("AdsPortOpenEx returned {port}"),
            });
        }

        Ok(Self {
            api,
            call_lock: Arc::new(StdMutex::new(())),
            port,
            target_net_id: parse_ams_net_id(&config.ams_net_id)?,
        })
    }

    fn target(&self, port: u16) -> AmsAddr {
        AmsAddr {
            net_id: AmsNetId {
                b: self.target_net_id,
            },
            port,
        }
    }
}

impl Drop for TcAdsClient {
    fn drop(&mut self) {
        let _ = unsafe { (self.api.port_close)(self.port) };
    }
}

#[async_trait]
impl AdsClientLike for TcAdsClient {
    async fn ensure_running(self: Arc<Self>, port: u16) -> DriverResult<()> {
        spawn_blocking_driver(move || {
            let _guard = self
                .call_lock
                .lock()
                .map_err(|_| DriverError::Other(anyhow::anyhow!("TcAdsDll mutex poisoned")))?;
            let mut state = 0;
            let mut device = 0;
            // SAFETY: The client keeps the DLL and port alive throughout the blocking call.
            ads_result(unsafe {
                (self.api.read_state)(self.port, &self.target(port), &mut state, &mut device)
            })?;
            if state == ads::AdsState::Run as u16 {
                Ok(())
            } else {
                Err(DriverError::NotConnected)
            }
        })
        .await
    }

    async fn symbol_table(&self, port: u16) -> DriverResult<SymbolTable> {
        let api = self.api.clone();
        let call_lock = self.call_lock.clone();
        let ads_port = self.port;
        let target = self.target(port);
        spawn_blocking_driver(move || {
            let _guard = call_lock
                .lock()
                .map_err(|_| DriverError::Other(anyhow::anyhow!("TcAdsDll mutex poisoned")))?;
            read_symbol_table(&api, ads_port, &target)
        })
        .await
    }

    async fn read_symbol(&self, port: u16, symbol: &str, size: usize) -> DriverResult<Vec<u8>> {
        let api = self.api.clone();
        let call_lock = self.call_lock.clone();
        let ads_port = self.port;
        let target = self.target(port);
        let symbol = symbol.to_string();
        spawn_blocking_driver(move || {
            let _guard = call_lock
                .lock()
                .map_err(|_| DriverError::Other(anyhow::anyhow!("TcAdsDll mutex poisoned")))?;
            read_symbol_value(&api, ads_port, &target, &symbol, size)
        })
        .await
    }

    async fn write_symbol(&self, port: u16, symbol: &str, data: Vec<u8>) -> DriverResult<()> {
        let api = self.api.clone();
        let call_lock = self.call_lock.clone();
        let ads_port = self.port;
        let target = self.target(port);
        let symbol = symbol.to_string();
        spawn_blocking_driver(move || {
            let _guard = call_lock
                .lock()
                .map_err(|_| DriverError::Other(anyhow::anyhow!("TcAdsDll mutex poisoned")))?;
            write_symbol_value(&api, ads_port, &target, &symbol, &data)
        })
        .await
    }

    async fn subscribe_symbols(
        &self,
        entries: Vec<SubscriptionEntry>,
        poll_rate_ms: u64,
        updates: mpsc::UnboundedSender<openwebhmi_driver_api::DriverUpdate>,
    ) -> DriverResult<SubscriptionGuard> {
        let api = self.api.clone();
        let call_lock = self.call_lock.clone();
        let ads_port = self.port;
        let target_net_id = self.target_net_id;
        spawn_blocking_driver(move || {
            let mut registrations: Vec<NotificationRegistration> =
                Vec::with_capacity(entries.len());
            for entry in entries {
                let id = next_notification_id();
                let target = AmsAddr {
                    net_id: AmsNetId { b: target_net_id },
                    port: entry.port,
                };
                let context = Arc::new(NotificationContext {
                    entry,
                    updates: updates.clone(),
                    notification_handle: AtomicU32::new(0),
                });
                insert_notification_context(id, context.clone())?;

                let attributes = notification_attrib(context.entry.size, poll_rate_ms);
                let mut notification_handle = 0_u32;
                let result = call_lock
                    .lock()
                    .map_err(|_| DriverError::Other(anyhow::anyhow!("TcAdsDll mutex poisoned")))
                    .and_then(|_guard| {
                        ads_result(unsafe {
                            (api.add_notification)(
                                ads_port,
                                &target,
                                context.entry.index_group,
                                context.entry.index_offset,
                                &attributes,
                                ads_notification_trampoline,
                                id,
                                &mut notification_handle,
                            )
                        })
                    });

                if let Err(err) = result {
                    remove_notification_context(id);
                    for registration in registrations {
                        remove_notification_context(registration.id);
                        registration.delete(&api, ads_port);
                    }
                    return Err(err);
                }

                context
                    .notification_handle
                    .store(notification_handle, Ordering::Release);
                registrations.push(NotificationRegistration {
                    id,
                    target,
                    notification_handle,
                });
            }

            Ok(SubscriptionGuard::backend(NotificationGuard {
                api,
                port: ads_port,
                registrations,
            }))
        })
        .await
    }
}

struct NotificationContext {
    entry: SubscriptionEntry,
    updates: mpsc::UnboundedSender<DriverUpdate>,
    notification_handle: AtomicU32,
}

#[derive(Clone, Copy)]
struct NotificationRegistration {
    id: u32,
    target: AmsAddr,
    notification_handle: u32,
}

impl NotificationRegistration {
    fn delete(self, api: &TcAdsApi, port: i32) {
        let handle = self.notification_handle;
        if handle == 0 {
            return;
        }
        let err = unsafe { (api.del_notification)(port, &self.target, handle) };
        if err != 0 {
            tracing::warn!(
                "TcAdsDll failed to delete ADS notification {} for registry id {}: {}",
                handle,
                self.id,
                err
            );
        }
    }
}

struct NotificationGuard {
    api: Arc<TcAdsApi>,
    port: i32,
    registrations: Vec<NotificationRegistration>,
}

impl Drop for NotificationGuard {
    fn drop(&mut self) {
        for registration in std::mem::take(&mut self.registrations) {
            remove_notification_context(registration.id);
            registration.delete(&self.api, self.port);
        }
    }
}

fn next_notification_id() -> u32 {
    let id = NOTIFICATION_ID_COUNTER.fetch_add(1, Ordering::Relaxed);
    if id == 0 {
        NOTIFICATION_ID_COUNTER.fetch_add(1, Ordering::Relaxed)
    } else {
        id
    }
}

fn insert_notification_context(id: u32, context: Arc<NotificationContext>) -> DriverResult<()> {
    let mut registry = NOTIFICATION_REGISTRY
        .lock()
        .map_err(|_| DriverError::Other(anyhow::anyhow!("ADS notification registry poisoned")))?;
    registry.insert(id, context);
    Ok(())
}

fn lookup_notification_context(id: u32) -> Option<Arc<NotificationContext>> {
    NOTIFICATION_REGISTRY
        .lock()
        .ok()
        .and_then(|registry| registry.get(&id).cloned())
}

fn remove_notification_context(id: u32) -> Option<Arc<NotificationContext>> {
    NOTIFICATION_REGISTRY
        .lock()
        .ok()
        .and_then(|mut registry| registry.remove(&id))
}

fn notification_attrib(size: usize, poll_rate_ms: u64) -> AdsNotificationAttrib {
    AdsNotificationAttrib {
        cb_length: size as u32,
        trans_mode: ADS_NOTIFICATION_TRANS_SERVER_ON_CHANGE,
        max_delay: 0,
        cycle_time: poll_rate_ms.saturating_mul(10_000).min(u32::MAX as u64) as u32,
    }
}

unsafe extern "system" fn ads_notification_trampoline(
    _addr: *const AmsAddr,
    notification: *const AdsNotificationHeader,
    user: u32,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        dispatch_notification_for_user(user, notification)
    }));
}

unsafe fn dispatch_notification_for_user(user: u32, notification: *const AdsNotificationHeader) {
    #[cfg(test)]
    if FORCE_NOTIFICATION_DISPATCH_PANIC.load(Ordering::SeqCst) == user {
        panic!("forced notification dispatch panic");
    }

    let Some(context) = lookup_notification_context(user) else {
        return;
    };
    if notification.is_null() {
        return;
    }

    let header = unsafe { std::ptr::read_unaligned(notification) };
    let length = header.sample_size as usize;
    if length != context.entry.size {
        let error = DriverError::RemoteFault {
            code: "ads-notification-size".into(),
            message: format!("expected {} bytes, received {length}", context.entry.size),
        };
        let _ = context.updates.send(update_from_result(
            context.entry.raw.clone(),
            Err(error),
            now_ms(),
        ));
        return;
    }
    // SAFETY: TcAdsDll provides the packed header followed by the sample for
    // the duration of the callback. The length matches the registered symbol.
    let payload = unsafe {
        std::slice::from_raw_parts(
            notification
                .cast::<u8>()
                .add(std::mem::size_of::<AdsNotificationHeader>()),
            length,
        )
    };
    dispatch_notification(&context, payload);
}

fn dispatch_notification(context: &NotificationContext, payload: &[u8]) {
    let result = crate::symbols::decode_ads_value(context.entry.data_type, payload);
    let update = update_from_result(context.entry.raw.clone(), result, now_ms());
    tracing::trace!(
        address = %update.address.raw,
        quality = ?update.quality,
        "ADS native device notification update"
    );
    let _ = context.updates.send(update);
}

fn read_symbol_table(api: &TcAdsApi, port: i32, target: &AmsAddr) -> DriverResult<SymbolTable> {
    let mut info = [0_u8; 24];
    let mut bytes_read = 0_u32;
    let err = unsafe {
        (api.read)(
            port,
            target,
            ADSIGRP_SYM_UPLOADINFO2,
            0,
            info.len() as u32,
            info.as_mut_ptr().cast(),
            &mut bytes_read,
        )
    };
    if err != 0 {
        let mut legacy = [0_u8; 8];
        read_raw(api, port, target, ADSIGRP_SYM_UPLOADINFO, 0, &mut legacy)?;
        info[..8].copy_from_slice(&legacy);
    } else if bytes_read < 8 {
        return Err(short_read("ADS symbol upload info", bytes_read as usize, 8));
    }

    let symbol_bytes = u32::from_le_bytes(info[4..8].try_into().expect("slice len")) as usize;
    let mut data = vec![0; symbol_bytes];
    read_raw(api, port, target, ADSIGRP_SYM_UPLOAD, 0, &mut data)?;
    parse_symbol_upload(&data)
}

fn parse_symbol_upload(data: &[u8]) -> DriverResult<SymbolTable> {
    let mut offset = 0_usize;
    let mut symbols = Vec::new();
    while offset + 30 <= data.len() {
        let entry = &data[offset..];
        let entry_len = u32_at(entry, 0)? as usize;
        if entry_len == 0 || offset + entry_len > data.len() || entry_len < 30 {
            return Err(DriverError::RemoteFault {
                code: "ads-symbol-upload".to_string(),
                message: format!("invalid symbol entry length {entry_len} at offset {offset}"),
            });
        }

        let index_group = u32_at(entry, 4)?;
        let index_offset = u32_at(entry, 8)?;
        let size = u32_at(entry, 12)? as usize;
        let base_type = u32_at(entry, 16)?;
        let name_len = u16_at(entry, 24)? as usize;
        let type_len = u16_at(entry, 26)? as usize;
        let comment_len = u16_at(entry, 28)? as usize;
        let strings = &entry[30..entry_len];
        let required = name_len + type_len + comment_len + 3;
        if strings.len() < required {
            return Err(DriverError::RemoteFault {
                code: "ads-symbol-upload".to_string(),
                message: format!("truncated symbol strings at offset {offset}"),
            });
        }

        let name = string_field(strings, 0, name_len)?;
        let type_start = name_len + 1;
        let type_name = string_field(strings, type_start, type_len)?;
        symbols.push(SymbolEntry {
            data_type: AdsDataType::from_ads(base_type, &type_name),
            name,
            index_group,
            index_offset,
            type_name,
            size,
            base_type,
        });
        offset += entry_len;
    }

    Ok(SymbolTable::new(symbols))
}

fn read_symbol_value(
    api: &TcAdsApi,
    port: i32,
    target: &AmsAddr,
    symbol: &str,
    size: usize,
) -> DriverResult<Vec<u8>> {
    let handle = symbol_handle(api, port, target, symbol)?;
    let result = read_symbol_indexed(api, port, target, ADSIGRP_SYM_VALBYHND, handle, size);
    let release = release_handle(api, port, target, handle);
    match (result, release) {
        (Ok(bytes), Ok(())) => Ok(bytes),
        (Err(err), _) | (_, Err(err)) => Err(err),
    }
}

fn write_symbol_value(
    api: &TcAdsApi,
    port: i32,
    target: &AmsAddr,
    symbol: &str,
    data: &[u8],
) -> DriverResult<()> {
    let handle = symbol_handle(api, port, target, symbol)?;
    let result = write_raw(api, port, target, ADSIGRP_SYM_VALBYHND, handle, data);
    let release = release_handle(api, port, target, handle);
    result.and(release)
}

fn symbol_handle(api: &TcAdsApi, port: i32, target: &AmsAddr, symbol: &str) -> DriverResult<u32> {
    let mut name = symbol.as_bytes().to_vec();
    name.push(0);
    let mut handle = [0_u8; 4];
    let mut bytes_read = 0_u32;
    let err = unsafe {
        (api.read_write)(
            port,
            target,
            ADSIGRP_SYM_HNDBYNAME,
            0,
            handle.len() as u32,
            handle.as_mut_ptr().cast(),
            name.len() as u32,
            name.as_ptr().cast(),
            &mut bytes_read,
        )
    };
    ads_result(err)?;
    if bytes_read < 4 {
        return Err(short_read("ADS symbol handle", bytes_read as usize, 4));
    }
    Ok(u32::from_le_bytes(handle))
}

fn release_handle(api: &TcAdsApi, port: i32, target: &AmsAddr, handle: u32) -> DriverResult<()> {
    write_raw(
        api,
        port,
        target,
        ADSIGRP_SYM_RELEASEHND,
        0,
        &handle.to_le_bytes(),
    )
}

fn read_symbol_indexed(
    api: &TcAdsApi,
    port: i32,
    target: &AmsAddr,
    index_group: u32,
    index_offset: u32,
    size: usize,
) -> DriverResult<Vec<u8>> {
    let mut data = vec![0; size];
    read_raw(api, port, target, index_group, index_offset, &mut data)?;
    Ok(data)
}

fn read_raw(
    api: &TcAdsApi,
    port: i32,
    target: &AmsAddr,
    index_group: u32,
    index_offset: u32,
    data: &mut [u8],
) -> DriverResult<()> {
    let mut bytes_read = 0_u32;
    let err = unsafe {
        (api.read)(
            port,
            target,
            index_group,
            index_offset,
            data.len() as u32,
            data.as_mut_ptr().cast(),
            &mut bytes_read,
        )
    };
    ads_result(err)?;
    if bytes_read < data.len() as u32 {
        return Err(short_read("ADS read", bytes_read as usize, data.len()));
    }
    Ok(())
}

fn write_raw(
    api: &TcAdsApi,
    port: i32,
    target: &AmsAddr,
    index_group: u32,
    index_offset: u32,
    data: &[u8],
) -> DriverResult<()> {
    ads_result(unsafe {
        (api.write)(
            port,
            target,
            index_group,
            index_offset,
            data.len() as u32,
            data.as_ptr().cast(),
        )
    })
}

fn ads_result(err: i32) -> DriverResult<()> {
    if err == 0 {
        Ok(())
    } else {
        Err(DriverError::RemoteFault {
            code: format!("ads-dll-0x{err:x}"),
            message: format!("TcAdsDll returned ADS error {err}"),
        })
    }
}

fn short_read(context: &str, actual: usize, expected: usize) -> DriverError {
    DriverError::RemoteFault {
        code: "ads-short-read".to_string(),
        message: format!("{context}: expected {expected} bytes, got {actual}"),
    }
}

fn u32_at(bytes: &[u8], offset: usize) -> DriverResult<u32> {
    let slice = bytes
        .get(offset..offset + 4)
        .ok_or_else(|| DriverError::RemoteFault {
            code: "ads-symbol-upload".to_string(),
            message: format!("truncated u32 at offset {offset}"),
        })?;
    Ok(u32::from_le_bytes(slice.try_into().expect("slice len")))
}

fn u16_at(bytes: &[u8], offset: usize) -> DriverResult<u16> {
    let slice = bytes
        .get(offset..offset + 2)
        .ok_or_else(|| DriverError::RemoteFault {
            code: "ads-symbol-upload".to_string(),
            message: format!("truncated u16 at offset {offset}"),
        })?;
    Ok(u16::from_le_bytes(slice.try_into().expect("slice len")))
}

fn string_field(bytes: &[u8], start: usize, len: usize) -> DriverResult<String> {
    let field = bytes
        .get(start..start + len)
        .ok_or_else(|| DriverError::RemoteFault {
            code: "ads-symbol-upload".to_string(),
            message: format!("truncated string at offset {start}"),
        })?;
    String::from_utf8(field.to_vec()).map_err(|err| DriverError::RemoteFault {
        code: "ads-symbol-upload".to_string(),
        message: err.to_string(),
    })
}

#[cfg(test)]
static FORCE_NOTIFICATION_DISPATCH_PANIC: AtomicU32 = AtomicU32::new(0);

#[cfg(test)]
mod tests {
    use std::mem::offset_of;
    use std::sync::atomic::Ordering;

    use openwebhmi_driver_api::TagAddress;
    use openwebhmi_protocol::{Quality, TagValue};

    use super::*;

    #[test]
    fn notification_registry_insert_lookup_remove() {
        let (context, _rx) = test_notification_context(AdsDataType::Real);
        let id = next_notification_id();

        insert_notification_context(id, context.clone()).unwrap();
        let found = lookup_notification_context(id).unwrap();
        assert!(Arc::ptr_eq(&context, &found));

        let removed = remove_notification_context(id).unwrap();
        assert!(Arc::ptr_eq(&context, &removed));
        assert!(lookup_notification_context(id).is_none());
    }

    #[test]
    fn notification_callback_reads_packed_sdk_bytes() {
        let (context, mut receiver) = test_notification_context(AdsDataType::Dint);
        let id = next_notification_id();
        insert_notification_context(id, context).unwrap();
        let mut bytes = [0_u8; 28];
        bytes[12..16].copy_from_slice(&4_u32.to_le_bytes());
        bytes[16..20].copy_from_slice(&4_i32.to_le_bytes());
        unsafe { ads_notification_trampoline(std::ptr::null(), bytes.as_ptr().cast(), id) };
        let sample = receiver.try_recv().unwrap();
        assert_eq!(sample.value, TagValue::Int(4));
        assert_eq!(sample.quality, Quality::Good);

        for length in [0_u32, 3, 5] {
            bytes[12..16].copy_from_slice(&length.to_le_bytes());
            unsafe { ads_notification_trampoline(std::ptr::null(), bytes.as_ptr().cast(), id) };
            assert_eq!(receiver.try_recv().unwrap().quality, Quality::Bad);
        }
        remove_notification_context(id);
    }

    #[test]
    fn notification_dispatch_decodes_payload() {
        let (context, mut rx) = test_notification_context(AdsDataType::Real);

        dispatch_notification(&context, &12.5_f32.to_le_bytes());

        let update = rx.try_recv().unwrap();
        assert_eq!(update.address.raw, "851:MAIN.Speed");
        assert_eq!(update.value, TagValue::Real(12.5));
        assert_eq!(update.quality, Quality::Good);
    }

    #[test]
    fn notification_dispatch_swallows_panic() {
        let (context, _rx) = test_notification_context(AdsDataType::Real);
        let id = next_notification_id();
        insert_notification_context(id, context).unwrap();
        FORCE_NOTIFICATION_DISPATCH_PANIC.store(id, Ordering::SeqCst);

        unsafe {
            ads_notification_trampoline(std::ptr::null(), std::ptr::null(), id);
        }

        FORCE_NOTIFICATION_DISPATCH_PANIC.store(0, Ordering::SeqCst);
        remove_notification_context(id);
    }

    #[test]
    fn notification_dispatch_stale_id() {
        let id = next_notification_id();
        remove_notification_context(id);

        unsafe {
            ads_notification_trampoline(std::ptr::null(), std::ptr::null(), id);
        }
    }

    #[test]
    fn notification_attrib_layout() {
        assert_eq!(std::mem::size_of::<AdsNotificationAttrib>(), 16);
        assert_eq!(offset_of!(AdsNotificationAttrib, cb_length), 0);
        assert_eq!(offset_of!(AdsNotificationAttrib, trans_mode), 4);
        assert_eq!(offset_of!(AdsNotificationAttrib, max_delay), 8);
        assert_eq!(offset_of!(AdsNotificationAttrib, cycle_time), 12);

        assert_eq!(offset_of!(AdsNotificationHeader, notification_handle), 0);
        assert_eq!(offset_of!(AdsNotificationHeader, timestamp), 4);
        assert_eq!(offset_of!(AdsNotificationHeader, sample_size), 12);
        assert_eq!(std::mem::size_of::<AdsNotificationHeader>(), 16);
        assert_eq!(std::mem::align_of::<AdsNotificationHeader>(), 1);
    }

    fn test_notification_context(
        data_type: AdsDataType,
    ) -> (
        Arc<NotificationContext>,
        mpsc::UnboundedReceiver<DriverUpdate>,
    ) {
        let (tx, rx) = mpsc::unbounded_channel();
        (
            Arc::new(NotificationContext {
                entry: SubscriptionEntry {
                    raw: TagAddress::new("851:MAIN.Speed"),
                    port: 851,
                    index_group: 0x4020,
                    index_offset: 0,
                    size: 4,
                    data_type,
                },
                updates: tx,
                notification_handle: AtomicU32::new(0),
            }),
            rx,
        )
    }
}
