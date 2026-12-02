//! Pemantau notifikasi Toast Windows via WinRT `UserNotificationListener`.
// [Diubah oleh Gemini - 2026-11-29] Implementasi modul v4 `notify` sesuai CONTRACT.md v4.
// [Diubah oleh Gemini - 2026-11-29] Optimasi v4.1: deteksi perubahan database WPN (wpndatabase.db-wal/shm) saat event NotificationChanged tidak tersedia untuk proses unpackaged agar CPU idle ~0%.

use image::codecs::png::PngEncoder;
use image::imageops::FilterType;
use image::{ColorType, ImageEncoder};
use serde::{Deserialize, Serialize};
#[cfg(windows)]
use std::collections::HashMap;
use std::collections::{HashSet, VecDeque};
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
#[cfg(windows)]
use std::sync::{Mutex, OnceLock};
use std::time::UNIX_EPOCH;

/// Jumlah detik 100-nanodetik antara epoch FILETIME (1601-01-01) dan epoch Unix (1970-01-01).
const FILETIME_UNIX_EPOCH_TICKS: i64 = 116_444_736_000_000_000;
const DEFAULT_MAX_SEEN_IDS: usize = 4096;
const LOGO_TARGET_PX: u32 = 32;

/// Item notifikasi Toast masuk (CONTRACT.md v4 — `notify://new`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationItem {
    /// ID unik notifikasi Windows (string dari `UserNotification.Id`).
    pub id: String,
    /// Nama tampilan aplikasi pengirim notifikasi.
    pub app_name: String,
    /// AUMID asli Windows, bila tersedia.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_id: Option<String>,
    /// Data URL ikon aplikasi (`data:image/png;base64,...`) atau `None`.
    pub app_icon: Option<String>,
    /// Judul notifikasi (baris teks pertama binding `ToastGeneric`).
    pub title: String,
    /// Isi notifikasi (baris teks berikutnya digabung `\n`, boleh `""`).
    pub body: String,
    /// Epoch milidetik UTC saat notifikasi dibuat.
    pub time: u64,
}

#[cfg(windows)]
fn logo_cache() -> &'static Mutex<HashMap<String, Option<String>>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Cek status izin `UserNotificationListener`; meminta izin lewat `RequestAccessAsync` bila masih
/// `"unspecified"`.
///
/// Mengembalikan salah satu: `"allowed" | "denied" | "unspecified" | "unsupported"`.
pub fn access() -> crate::Result<String> {
    #[cfg(windows)]
    {
        let caller_sta = crate::com::ensure_mta()?;
        win_impl::access_impl(caller_sta)
    }
    #[cfg(not(windows))]
    {
        Ok("unsupported".to_string())
    }
}

/// Pelacak ID notifikasi murni agar panggilan pertama melewati backlog lama dan panggilan
/// berikutnya hanya meloloskan ID baru tanpa duplikasi.
#[derive(Debug)]
struct IdDeduper {
    initialized: bool,
    seen: HashSet<u32>,
    order: VecDeque<u32>,
    max_seen: usize,
}

impl IdDeduper {
    fn new(max_seen: usize) -> Self {
        Self {
            initialized: false,
            seen: HashSet::new(),
            order: VecDeque::new(),
            max_seen: max_seen.max(1),
        }
    }

    fn is_initialized(&self) -> bool {
        self.initialized
    }

    /// Catat batch ID saat ini. Pada panggilan pertama semua ID dicatat sebagai backlog dan
    /// mengembalikan `Vec::new()`. Pada panggilan berikutnya mengembalikan ID baru saja.
    fn record_batch(&mut self, current_ids: &[u32]) -> Vec<u32> {
        if !self.initialized {
            for &id in current_ids {
                if self.seen.insert(id) {
                    self.order.push_back(id);
                }
            }
            self.initialized = true;
            self.trim(current_ids);
            return Vec::new();
        }

        let mut new_ids = Vec::new();
        for &id in current_ids {
            if self.seen.insert(id) {
                self.order.push_back(id);
                new_ids.push(id);
            }
        }
        self.trim(current_ids);
        new_ids
    }

    fn trim(&mut self, active_ids: &[u32]) {
        if self.seen.len() <= self.max_seen {
            return;
        }
        let active_set: HashSet<u32> = active_ids.iter().copied().collect();
        let mut attempts = self.order.len();
        while self.seen.len() > self.max_seen && attempts > 0 {
            attempts -= 1;
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            if active_set.contains(&oldest) {
                // Jangan buang ID yang masih aktif di Action Center agar tidak muncul ulang.
                self.order.push_back(oldest);
            } else {
                self.seen.remove(&oldest);
            }
        }
    }
}

/// Pemantau notifikasi Toast Windows baru secara inkremental (polling).
pub struct NotificationWatcher {
    deduper: IdDeduper,
    #[cfg(windows)]
    unsupported: bool,
    #[cfg(windows)]
    subscription: Option<win_impl::Subscription>,
}

impl Default for NotificationWatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl NotificationWatcher {
    /// Buat watcher baru. Panggilan `poll()` pertama mencatat backlog yang sudah ada dan
    /// mengembalikan daftar kosong.
    pub fn new() -> Self {
        Self {
            deduper: IdDeduper::new(DEFAULT_MAX_SEEN_IDS),
            #[cfg(windows)]
            unsupported: false,
            #[cfg(windows)]
            subscription: None,
        }
    }

    /// True setelah listener berhasil membaca snapshot notifikasi.
    #[cfg(windows)]
    pub fn is_listening(&self) -> bool {
        self.subscription.is_some() && self.deduper.is_initialized()
    }

    /// Ambil daftar notifikasi Toast baru sejak panggilan `poll()` sebelumnya.
    /// Panggilan pertama selalu mengembalikan `Ok(vec![])` (tidak mengembalikan backlog lama).
    pub fn poll(&mut self) -> crate::Result<Vec<NotificationItem>> {
        #[cfg(windows)]
        {
            if self.unsupported {
                return Ok(Vec::new());
            }
            let initialized = self.deduper.is_initialized();
            let batch = crate::com::run_in_mta(|| {
                win_impl::poll_impl(&mut self.subscription, &self.deduper)
            })?;

            let (ids, mut items) = match batch {
                win_impl::PollResult::Snapshot(ids, items) => (ids, items),
                win_impl::PollResult::Unchanged => return Ok(Vec::new()),
                win_impl::PollResult::Unsupported => {
                    self.unsupported = true;
                    return Ok(Vec::new());
                }
                win_impl::PollResult::NoAccess => {
                    if initialized {
                        self.deduper = IdDeduper::new(DEFAULT_MAX_SEEN_IDS);
                    }
                    return Ok(Vec::new());
                }
            };
            self.deduper.record_batch(&ids);
            items.sort_by(|a, b| {
                a.time.cmp(&b.time).then_with(|| {
                    a.id.parse::<u32>()
                        .unwrap_or(0)
                        .cmp(&b.id.parse::<u32>().unwrap_or(0))
                })
            });
            Ok(items)
        }

        #[cfg(not(windows))]
        {
            let _ = self.deduper.record_batch(&[]);
            Ok(Vec::new())
        }
    }
}

/// Pecah elemen teks `ToastGeneric` menjadi `(title, body)`.
/// Baris kosong/spasi diabaikan; elemen pertama jadi `title`, sisanya digabung `\n` jadi `body`.
fn split_title_body(raw_lines: &[String]) -> (String, String) {
    let mut cleaned = raw_lines.iter().map(|s| s.trim()).filter(|s| !s.is_empty());

    let Some(first) = cleaned.next() else {
        return (String::new(), String::new());
    };
    let rest: Vec<&str> = cleaned.collect();
    (first.to_string(), rest.join("\n"))
}

/// Konversi WinRT `DateTime.UniversalTime` (ticks 100 ns sejak 1601-01-01) ke epoch ms UTC.
fn filetime_ticks_to_unix_ms(universal_time: i64, fallback_ms: u64) -> u64 {
    if universal_time <= FILETIME_UNIX_EPOCH_TICKS {
        return fallback_ms;
    }
    let ms = ((universal_time - FILETIME_UNIX_EPOCH_TICKS) / 10_000) as u64;
    if ms == 0 || ms > fallback_ms.saturating_add(86_400_000) {
        fallback_ms
    } else {
        ms
    }
}

/// Petakan nilai enum `UserNotificationListenerAccessStatus` (i32) ke string CONTRACT v4.
fn access_status_to_str(raw: i32) -> &'static str {
    match raw {
        1 => "allowed",
        2 => "denied",
        _ => "unspecified",
    }
}

/// Cek apakah HRESULT menandakan API/identitas paket tidak didukung oleh sistem ini.
fn is_unsupported_hresult(hr: i32) -> bool {
    const APPMODEL_ERROR_NO_PACKAGE: u32 = 0x8007_3D54;
    const REGDB_E_CLASSNOTREG: u32 = 0x8004_0154;
    const E_NOTIMPL: u32 = 0x8000_4001;
    matches!(
        hr as u32,
        APPMODEL_ERROR_NO_PACKAGE | REGDB_E_CLASSNOTREG | E_NOTIMPL
    )
}

/// Sidik jari ringan database Windows Push Notifications (`wpndatabase.db`, `-wal`, `-shm`).
/// Membaca metadata + 48 byte header WAL-index (`iChange`/`mxFrame`/checksum) tanpa mengunci layanan WPN.
#[derive(Debug, Clone, PartialEq, Eq)]
struct WpnDbFingerprint {
    db_meta: Option<(u64, u128)>,
    wal_meta: Option<(u64, u128)>,
    shm_head: Option<([u8; 48], usize)>,
}

fn file_size_and_mtime(path: &Path) -> Option<(u64, u128)> {
    let meta = fs::metadata(path).ok()?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    Some((meta.len(), mtime))
}

fn read_shm_header(path: &Path) -> Option<([u8; 48], usize)> {
    let mut file = File::open(path).ok()?;
    let mut buf = [0u8; 48];
    let n = file.read(&mut buf).ok()?;
    if n == 0 {
        None
    } else {
        Some((buf, n))
    }
}

fn read_wpn_db_fingerprint(dir: &Path) -> Option<WpnDbFingerprint> {
    let db_meta = file_size_and_mtime(&dir.join("wpndatabase.db"));
    let wal_meta = file_size_and_mtime(&dir.join("wpndatabase.db-wal"));
    let shm_head = read_shm_header(&dir.join("wpndatabase.db-shm"));
    if db_meta.is_none() && wal_meta.is_none() && shm_head.is_none() {
        None
    } else {
        Some(WpnDbFingerprint {
            db_meta,
            wal_meta,
            shm_head,
        })
    }
}

/// Normalisasi stream logo WinRT menjadi PNG berukuran kecil (maks `LOGO_TARGET_PX` × `LOGO_TARGET_PX`).
fn normalize_logo_to_small_png(raw: &[u8]) -> Option<Vec<u8>> {
    if let Ok(img) = image::load_from_memory(raw) {
        let resized = if img.width() > LOGO_TARGET_PX || img.height() > LOGO_TARGET_PX {
            img.resize(LOGO_TARGET_PX, LOGO_TARGET_PX, FilterType::Triangle)
        } else {
            img
        };
        let rgba = resized.to_rgba8();
        let mut out = Vec::new();
        let encoder = PngEncoder::new(&mut out);
        encoder
            .write_image(
                rgba.as_raw(),
                rgba.width(),
                rgba.height(),
                ColorType::Rgba8.into(),
            )
            .ok()?;
        return Some(out);
    }

    None
}

#[cfg(windows)]
mod win_impl {
    use super::*;
    use base64::Engine;
    use windows::core::HSTRING;
    use windows::ApplicationModel::AppDisplayInfo;
    use windows::Foundation::Metadata::ApiInformation;
    use windows::Foundation::Size;
    use windows::Storage::Streams::{DataReader, RandomAccessStreamReference};
    use windows::UI::Notifications::Management::{
        UserNotificationListener, UserNotificationListenerAccessStatus,
    };
    use windows::UI::Notifications::{
        KnownNotificationBindings, NotificationKinds, UserNotification,
    };

    const LISTENER_TYPE_NAME: &str = "Windows.UI.Notifications.Management.UserNotificationListener";
    const MAX_LOGO_BYTES: usize = 512 * 1024;
    const MAX_LOGO_CACHE: usize = 256;

    // HRESULT dapat muncul saat aktivasi, pemeriksaan izin, atau penyelesaian operasi async.
    fn access_error(e: windows::core::Error) -> crate::Result<String> {
        match e.code() {
            hr if is_unsupported_hresult(hr.0) => Ok("unsupported".into()),
            windows::Win32::Foundation::E_ACCESSDENIED => Ok("denied".into()),
            _ => Err(format!("UserNotificationListener: {e}")),
        }
    }

    fn listener() -> windows::core::Result<Option<UserNotificationListener>> {
        if ApiInformation::IsTypePresent(&HSTRING::from(LISTENER_TYPE_NAME))? {
            UserNotificationListener::Current().map(Some)
        } else {
            Ok(None)
        }
    }

    // Build 26300 dapat menyediakan Current() namun menolak GetAccessStatus()
    // pada proses tanpa identitas paket. Periksa identitas hanya untuk kegagalan ini.
    fn listener_status(
        listener: &UserNotificationListener,
    ) -> windows::core::Result<UserNotificationListenerAccessStatus> {
        use windows::Win32::Foundation::{APPMODEL_ERROR_NO_PACKAGE, E_INVALIDARG};
        use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;

        listener.GetAccessStatus().map_err(|error| {
            if error.code() == E_INVALIDARG {
                let mut length = 0;
                if unsafe { GetCurrentPackageFullName(&mut length, None) }
                    == APPMODEL_ERROR_NO_PACKAGE
                {
                    return windows::core::Error::from_hresult(windows::core::HRESULT::from_win32(
                        APPMODEL_ERROR_NO_PACKAGE.0,
                    ));
                }
            }
            error
        })
    }

    pub(super) fn access_impl(caller_sta: bool) -> crate::Result<String> {
        let status = (|| {
            let Some(listener) = listener()? else {
                return Ok("unsupported");
            };
            let mut status = listener_status(&listener)?;
            if status == UserNotificationListenerAccessStatus::Unspecified {
                match listener.RequestAccessAsync().and_then(|op| {
                    if caller_sta {
                        // Kembalikan kontrol ke message loop agar dialog izin dapat diproses.
                        op.when(|_| {})?;
                        listener_status(&listener)
                    } else {
                        op.join()
                    }
                }) {
                    Ok(requested) => status = requested,
                    // Permintaan izin pertama dapat memerlukan thread UI.
                    Err(e) if e.code() == windows::Win32::Foundation::RPC_E_WRONG_THREAD => {}
                    Err(e) => return Err(e),
                }
            }
            Ok(access_status_to_str(status.0))
        })();
        status.map(String::from).or_else(access_error)
    }

    pub(super) enum PollResult {
        Unchanged,
        Unsupported,
        NoAccess,
        Snapshot(Vec<u32>, Vec<NotificationItem>),
    }

    pub(super) struct Subscription {
        listener: UserNotificationListener,
        token: Option<i64>,
        dirty: std::sync::Arc<std::sync::atomic::AtomicBool>,
        wpn_dir: Option<std::path::PathBuf>,
        last_wpn_fp: Option<WpnDbFingerprint>,
        last_access_check: std::time::Instant,
        last_fallback_poll: Option<std::time::Instant>,
    }

    const ACCESS_RECHECK_INTERVAL: std::time::Duration = std::time::Duration::from_secs(60);
    const FALLBACK_POLL_INTERVAL: std::time::Duration = std::time::Duration::from_secs(3);

    fn default_wpn_dir() -> Option<std::path::PathBuf> {
        let local = std::env::var_os("LOCALAPPDATA")?;
        let dir = std::path::PathBuf::from(local)
            .join("Microsoft")
            .join("Windows")
            .join("Notifications");
        dir.is_dir().then_some(dir)
    }

    impl Subscription {
        fn new(listener: UserNotificationListener) -> Self {
            use std::sync::{
                atomic::{AtomicBool, Ordering},
                Arc,
            };
            use windows::Foundation::TypedEventHandler;

            let dirty = Arc::new(AtomicBool::new(true));
            let signal = Arc::clone(&dirty);
            // Sebagian proses unpackaged dapat membaca toast tetapi ditolak saat mendaftar event (0x80070490).
            let token = listener
                .NotificationChanged(&TypedEventHandler::new(move |_, _| {
                    signal.store(true, Ordering::Release);
                    Ok(())
                }))
                .ok();
            let wpn_dir = if token.is_none() {
                default_wpn_dir()
            } else {
                None
            };
            Self {
                listener,
                token,
                dirty,
                wpn_dir,
                last_wpn_fp: None,
                last_access_check: std::time::Instant::now(),
                last_fallback_poll: None,
            }
        }
    }

    impl Drop for Subscription {
        fn drop(&mut self) {
            if let Some(token) = self.token {
                let _ = self.listener.RemoveNotificationChanged(token);
            }
        }
    }

    pub(super) fn poll_impl(
        subscription: &mut Option<Subscription>,
        deduper: &IdDeduper,
    ) -> crate::Result<PollResult> {
        let result = poll_snapshot(subscription, deduper);
        if result.is_err() || matches!(result, Ok(PollResult::NoAccess)) {
            *subscription = None;
        }
        match result {
            Err(e) if is_unsupported_hresult(e.code().0) => Ok(PollResult::Unsupported),
            Err(e) if e.code() == windows::Win32::Foundation::E_ACCESSDENIED => {
                Ok(PollResult::NoAccess)
            }
            result => result.map_err(|e| format!("Pembacaan notifikasi gagal: {e}")),
        }
    }

    fn poll_snapshot(
        subscription: &mut Option<Subscription>,
        deduper: &IdDeduper,
    ) -> windows::core::Result<PollResult> {
        let now = std::time::Instant::now();
        if let Some(sub) = subscription.as_mut() {
            if deduper.is_initialized() {
                // Jalur 1: event NotificationChanged aktif (paket MSIX / identitas penuh).
                if sub.token.is_some() {
                    if !sub.dirty.swap(false, std::sync::atomic::Ordering::AcqRel) {
                        if now.saturating_duration_since(sub.last_access_check)
                            >= ACCESS_RECHECK_INTERVAL
                        {
                            sub.last_access_check = now;
                            if listener_status(&sub.listener)?
                                != UserNotificationListenerAccessStatus::Allowed
                            {
                                return Ok(PollResult::NoAccess);
                            }
                        }
                        return Ok(PollResult::Unchanged);
                    }
                } else if let Some(fp) = sub.wpn_dir.as_deref().and_then(read_wpn_db_fingerprint) {
                    // Jalur 2: proses unpackaged — hanya panggil GetNotificationsAsync saat DB WPN berubah.
                    if sub.last_wpn_fp.as_ref() == Some(&fp) {
                        if now.saturating_duration_since(sub.last_access_check)
                            >= ACCESS_RECHECK_INTERVAL
                        {
                            sub.last_access_check = now;
                            if listener_status(&sub.listener)?
                                != UserNotificationListenerAccessStatus::Allowed
                            {
                                return Ok(PollResult::NoAccess);
                            }
                        }
                        return Ok(PollResult::Unchanged);
                    }
                    // Simpan sidik jari sebelum snapshot agar perubahan selama pembacaan tidak terlewat.
                    sub.last_wpn_fp = Some(fp);
                } else if sub
                    .last_fallback_poll
                    .is_some_and(|last| now.saturating_duration_since(last) < FALLBACK_POLL_INTERVAL)
                {
                    // Jalur 3: fallback bila direktori WPN tidak tersedia.
                    return Ok(PollResult::Unchanged);
                }
            }
        }

        let listener = match subscription {
            Some(sub) => sub.listener.clone(),
            None => {
                let Some(listener) = listener()? else {
                    return Ok(PollResult::Unsupported);
                };
                listener
            }
        };
        if listener_status(&listener)? != UserNotificationListenerAccessStatus::Allowed {
            return Ok(PollResult::NoAccess);
        }
        let sub = subscription.get_or_insert_with(|| Subscription::new(listener.clone()));
        sub.last_access_check = now;
        sub.last_fallback_poll = Some(now);
        if sub.token.is_some() {
            sub.dirty.store(false, std::sync::atomic::Ordering::Release);
        } else if sub.last_wpn_fp.is_none() {
            // Seed sidik jari awal sebelum snapshot pertama.
            sub.last_wpn_fp = sub.wpn_dir.as_deref().and_then(read_wpn_db_fingerprint);
        }

        let list = listener
            .GetNotificationsAsync(NotificationKinds::Toast)?
            .join()?;
        let count = list.Size()?;
        let mut all_ids = Vec::with_capacity(count as usize);
        let mut new_items = Vec::new();
        let mut seen_in_batch = HashSet::new();
        let now_ms = crate::com::unix_now_ms();

        for idx in 0..count {
            let Ok(notif) = list.GetAt(idx) else {
                continue;
            };
            let Ok(id) = notif.Id() else {
                continue;
            };
            all_ids.push(id);

            if !deduper.is_initialized() || deduper.seen.contains(&id) || !seen_in_batch.insert(id)
            {
                continue;
            }

            if let Some(item) = extract_notification_item(&notif, id, now_ms) {
                new_items.push(item);
            }
        }

        Ok(PollResult::Snapshot(all_ids, new_items))
    }

    fn extract_notification_item(
        notif: &UserNotification,
        id: u32,
        now_ms: u64,
    ) -> Option<NotificationItem> {
        let time = notif
            .CreationTime()
            .map(|dt| filetime_ticks_to_unix_ms(dt.UniversalTime, now_ms))
            .unwrap_or(now_ms);

        let (app_name, app_id, app_icon) = match notif.AppInfo() {
            Ok(app_info) => {
                let aumid = app_info
                    .AppUserModelId()
                    .map(|s| s.to_string())
                    .unwrap_or_default();
                let display_info = app_info.DisplayInfo().ok();
                let name = display_info
                    .as_ref()
                    .and_then(|d| d.DisplayName().ok())
                    .map(|s| s.to_string().trim().to_string())
                    .filter(|s| !s.is_empty())
                    .or_else(|| {
                        let trimmed = aumid.trim();
                        if trimmed.is_empty() {
                            None
                        } else {
                            Some(trimmed.to_string())
                        }
                    })
                    .unwrap_or_else(|| "Windows".to_string());

                let app_id = (!aumid.trim().is_empty()).then_some(aumid);
                let icon = read_or_cached_logo(app_id.as_deref().unwrap_or(&name), display_info.as_ref());
                (name, app_id, icon)
            }
            Err(_) => ("Windows".to_string(), None, None),
        };

        let (title, body) = extract_toast_texts(notif);

        Some(NotificationItem {
            id: id.to_string(),
            app_name,
            app_id,
            app_icon,
            title,
            body,
            time,
        })
    }

    fn extract_toast_texts(notif: &UserNotification) -> (String, String) {
        let Ok(inner) = notif.Notification() else {
            return (String::new(), String::new());
        };
        let Ok(visual) = inner.Visual() else {
            return (String::new(), String::new());
        };

        let binding = KnownNotificationBindings::ToastGeneric()
            .ok()
            .and_then(|name| visual.GetBinding(&name).ok())
            .or_else(|| {
                visual.Bindings().ok().and_then(|bindings| {
                    if bindings.Size().unwrap_or(0) > 0 {
                        bindings.GetAt(0).ok()
                    } else {
                        None
                    }
                })
            });

        let Some(binding) = binding else {
            return (String::new(), String::new());
        };

        let Ok(elements) = binding.GetTextElements() else {
            return (String::new(), String::new());
        };

        let count = elements.Size().unwrap_or(0);
        let mut lines = Vec::with_capacity(count as usize);
        for i in 0..count {
            if let Ok(el) = elements.GetAt(i) {
                if let Ok(txt) = el.Text() {
                    lines.push(txt.to_string());
                }
            }
        }
        split_title_body(&lines)
    }

    fn read_or_cached_logo(
        cache_key: &str,
        display_info: Option<&AppDisplayInfo>,
    ) -> Option<String> {
        if let Ok(guard) = logo_cache().lock() {
            if let Some(cached) = guard.get(cache_key) {
                return cached.clone();
            }
        }

        let icon = display_info.and_then(|info| {
            let logo_ref = info
                .GetLogo(Size {
                    Width: LOGO_TARGET_PX as f32,
                    Height: LOGO_TARGET_PX as f32,
                })
                .ok()?;
            read_logo_as_png_data_url(&logo_ref)
        });

        if let Ok(mut guard) = logo_cache().lock() {
            if guard.len() >= MAX_LOGO_CACHE {
                guard.clear();
            }
            guard.insert(cache_key.to_string(), icon.clone());
        }

        icon
    }

    fn read_logo_as_png_data_url(logo_ref: &RandomAccessStreamReference) -> Option<String> {
        let stream = logo_ref.OpenReadAsync().ok()?.join().ok()?;
        let size = stream.Size().ok()? as usize;
        if size == 0 || size > MAX_LOGO_BYTES {
            return None;
        }

        let reader = DataReader::CreateDataReader(&stream).ok()?;
        let mut bytes = Vec::with_capacity(size);
        let mut remaining = size;
        while remaining > 0 {
            let chunk = remaining.min(64 * 1024) as u32;
            let loaded = reader.LoadAsync(chunk).ok()?.join().ok()? as usize;
            if loaded == 0 {
                break;
            }
            let mut part = vec![0u8; loaded];
            reader.ReadBytes(&mut part).ok()?;
            bytes.extend_from_slice(&part);
            remaining = remaining.saturating_sub(loaded);
        }
        let _ = reader.DetachStream();

        if bytes.is_empty() {
            return None;
        }

        let png_bytes = normalize_logo_to_small_png(&bytes)?;
        let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
        Some(format!("data:image/png;base64,{b64}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deduper_skips_initial_backlog_and_emits_only_new_ids() {
        let mut deduper = IdDeduper::new(16);

        // Panggilan pertama: backlog 100, 101, 102 dicatat tapi TIDAK dikembalikan
        assert_eq!(deduper.record_batch(&[100, 101, 102]), Vec::<u32>::new());
        assert!(deduper.is_initialized());

        // Panggilan kedua dengan backlog sama -> kosong
        assert_eq!(deduper.record_batch(&[100, 101, 102]), Vec::<u32>::new());

        // Panggilan ketiga: muncul 103 dan 104 (100 sudah dibuang user) -> hanya [103, 104]
        assert_eq!(deduper.record_batch(&[101, 102, 103, 104]), vec![103, 104]);

        // Panggilan keempat: sama + duplikat ID dalam satu batch -> kosong
        assert_eq!(
            deduper.record_batch(&[101, 103, 104, 104]),
            Vec::<u32>::new()
        );

        // Panggilan kelima: 105 baru (meski duplikat di input, keluar sekali saja)
        assert_eq!(deduper.record_batch(&[104, 105, 105]), vec![105]);
    }

    #[test]
    fn deduper_trim_preserves_currently_active_ids() {
        let mut deduper = IdDeduper::new(3);
        assert!(deduper.record_batch(&[1, 2, 3]).is_empty());
        // ID 1 tetap aktif di Action Center, sementara 2 dan 3 sudah hilang; 4 dan 5 masuk
        assert_eq!(deduper.record_batch(&[1, 4, 5]), vec![4, 5]);
        assert_eq!(deduper.seen.len(), 3);
        // ID 1 tidak boleh dianggap baru pada poll berikutnya!
        assert!(deduper.record_batch(&[1, 4, 5]).is_empty());
    }

    #[test]
    fn split_title_body_handles_empty_single_and_multiline_toast() {
        assert_eq!(split_title_body(&[]), ("".to_string(), "".to_string()));
        assert_eq!(
            split_title_body(&["  ".to_string(), "".to_string()]),
            ("".to_string(), "".to_string())
        );
        assert_eq!(
            split_title_body(&["Budi".to_string()]),
            ("Budi".to_string(), "".to_string())
        );
        assert_eq!(
            split_title_body(&[
                "  Budi  ".to_string(),
                "".to_string(),
                "Halo dunia".to_string(),
                "Baris kedua".to_string()
            ]),
            ("Budi".to_string(), "Halo dunia\nBaris kedua".to_string())
        );
    }

    #[test]
    fn filetime_conversion_and_access_status_mapping() {
        let now_ms = 1_795_726_018_000_u64;
        let ticks = FILETIME_UNIX_EPOCH_TICKS + (now_ms as i64) * 10_000;
        assert_eq!(filetime_ticks_to_unix_ms(ticks, now_ms + 5_000), now_ms);
        assert_eq!(filetime_ticks_to_unix_ms(0, now_ms), now_ms);
        assert_eq!(
            filetime_ticks_to_unix_ms(FILETIME_UNIX_EPOCH_TICKS - 10, now_ms),
            now_ms
        );
        // Waktu jauh di masa depan (> 24 jam setelah fallback) jatuh ke fallback
        let far_future = FILETIME_UNIX_EPOCH_TICKS + ((now_ms + 200_000_000) as i64) * 10_000;
        assert_eq!(filetime_ticks_to_unix_ms(far_future, now_ms), now_ms);

        assert_eq!(access_status_to_str(0), "unspecified");
        assert_eq!(access_status_to_str(1), "allowed");
        assert_eq!(access_status_to_str(2), "denied");
        assert!(is_unsupported_hresult(0x8007_3D54_u32 as i32));
        assert!(!is_unsupported_hresult(0));
    }

    #[test]
    fn notification_item_serde_matches_contract_v4() {
        let item = NotificationItem {
            id: "123".to_string(),
            app_name: "WhatsApp".to_string(),
            app_id: Some("WhatsApp.Test".to_string()),
            app_icon: Some("data:image/png;base64,AAAA".to_string()),
            title: "Budi".to_string(),
            body: "Halo...".to_string(),
            time: 1_795_726_018_000,
        };
        let v = serde_json::to_value(&item).expect("serialize NotificationItem");
        assert_eq!(v["id"], "123");
        assert_eq!(v["appName"], "WhatsApp");
        assert_eq!(v["appId"], "WhatsApp.Test");
        assert_eq!(v["appIcon"], "data:image/png;base64,AAAA");
        assert_eq!(v["title"], "Budi");
        assert_eq!(v["body"], "Halo...");
        assert_eq!(v["time"], 1_795_726_018_000_u64);
        assert_eq!(v.as_object().unwrap().len(), 7);
    }

    #[test]
    fn normalize_logo_resizes_large_image_to_small_png() {
        let mut src = Vec::new();
        let img = image::RgbaImage::from_pixel(64, 64, image::Rgba([30, 144, 255, 255]));
        PngEncoder::new(&mut src)
            .write_image(img.as_raw(), 64, 64, ColorType::Rgba8.into())
            .expect("encode source png");

        let out = normalize_logo_to_small_png(&src).expect("normalize logo");
        let decoded = image::load_from_memory(&out).expect("decode output png");
        assert!(decoded.width() <= LOGO_TARGET_PX);
        assert!(decoded.height() <= LOGO_TARGET_PX);
        assert!(normalize_logo_to_small_png(b"not-an-image").is_none());
    }

    #[cfg(windows)]
    #[test]
    fn unsupported_watcher_stays_idle() {
        let mut watcher = NotificationWatcher::new();
        watcher.unsupported = true;
        for _ in 0..3 {
            assert!(watcher.poll().unwrap().is_empty());
        }
        assert!(!watcher.deduper.is_initialized());
    }

    #[test]
    fn wpn_db_fingerprint_detects_wal_and_shm_updates() {
        let dir = std::env::temp_dir().join(format!("glass-wpn-fp-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        assert!(read_wpn_db_fingerprint(&dir).is_none());

        fs::write(dir.join("wpndatabase.db"), b"sqlite-stub").unwrap();
        fs::write(dir.join("wpndatabase.db-wal"), b"wal-1").unwrap();
        fs::write(dir.join("wpndatabase.db-shm"), [1u8; 64]).unwrap();

        let fp1 = read_wpn_db_fingerprint(&dir).expect("fp1");
        let fp1_again = read_wpn_db_fingerprint(&dir).expect("fp1_again");
        assert_eq!(fp1, fp1_again);

        // Perubahan header WAL-index -shm (iChange/mxFrame) dengan ukuran tetap harus terdeteksi.
        let mut shm2 = [1u8; 64];
        shm2[16] = 2;
        fs::write(dir.join("wpndatabase.db-shm"), shm2).unwrap();
        let fp2 = read_wpn_db_fingerprint(&dir).expect("fp2");
        assert_ne!(fp1, fp2);

        // Penambahan byte di -wal juga harus terdeteksi.
        fs::write(dir.join("wpndatabase.db-wal"), b"wal-12345").unwrap();
        let fp3 = read_wpn_db_fingerprint(&dir).expect("fp3");
        assert_ne!(fp2, fp3);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn notification_watcher_is_send() {
        fn assert_send<T: Send>() {}
        assert_send::<NotificationWatcher>();
    }
}
