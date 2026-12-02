//! Sesi audio per proses via WASAPI (IAudioSessionManager2 + IAudioMeterInformation). Kerangka [Claude]; implementasi Gemini B.
// [Diubah oleh Gemini - 2026-11-28] Implementasi penuh WASAPI sessions(), resolusi nama proses/FileDescription, dan cache ikon PNG 32px.
// [Diubah oleh Gemini - 2026-11-29] Tambah v2: volume & muted di AudioSession (ISimpleAudioVolume) serta audio::set_volume().
// [Diubah oleh Gemini - 2026-11-29] Optimasi v4.1: cache IMMDeviceEnumerator & metadata PID pada SessionList, refresh sesi tiap 3 dtk.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioSession {
    pub pid: u32,
    pub process_name: String,
    pub display_name: String,
    /// 0..1
    pub peak: f32,
    pub active: bool,
    /// diisi app crate (bandingkan dengan MediaState); fungsi ini selalu mengisi false
    pub is_media_source: bool,
    /// data URL ikon exe 32px atau None (cache per pid)
    pub icon: Option<String>,
    /// v2: 0..1, ISimpleAudioVolume sesi aplikasi
    pub volume: f32,
    /// v2: status bisu sesi aplikasi
    pub muted: bool,
}

#[derive(Clone)]
struct CachedExeMeta {
    file_description: Option<String>,
    icon_data_url: Option<String>,
}

fn exe_cache() -> &'static Mutex<HashMap<String, CachedExeMeta>> {
    static CACHE: OnceLock<Mutex<HashMap<String, CachedExeMeta>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Semua sesi di perangkat output default, tanpa sesi sistem (pid 0) kecuali sedang berbunyi.
/// Urut: peak tertinggi dulu.

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MixerSession {
    pub id: String,
    pub display_name: String,
    pub icon: Option<String>,
    pub volume: f32,
    pub muted: bool,
}

pub fn mixer_sessions() -> crate::Result<Vec<MixerSession>> {
    #[cfg(windows)]
    {
        crate::com::ensure_mta()?;
        win_impl::mixer_sessions()
    }
    #[cfg(not(windows))]
    { Ok(Vec::new()) }
}

pub fn set_mixer_session(id: &str, volume: Option<f32>, muted: Option<bool>) -> crate::Result<()> {
    #[cfg(windows)]
    {
        crate::com::ensure_mta()?;
        win_impl::set_mixer_session(id, volume.map(clamp_volume), muted)
    }
    #[cfg(not(windows))]
    {
        let _ = (id, volume, muted);
        Err("WASAPI hanya tersedia di Windows".into())
    }
}

#[cfg(any(windows, test))]
fn mixer_session(id: String, display_name: String, icon: Option<String>, volume: f32, muted: bool) -> MixerSession {
    MixerSession { id, display_name, icon, volume: clamp_volume(volume), muted }
}

pub fn sessions() -> crate::Result<Vec<AudioSession>> {
    AudioMonitor::default().sample()
}

/// Daftar sesi dan metadata relatif stabil. Meter, mute dan volume dibaca setiap sampel.
#[derive(Default)]
pub struct AudioMonitor {
    #[cfg(windows)]
    sessions: win_impl::SessionList,
}

impl AudioMonitor {
    pub fn sample(&mut self) -> crate::Result<Vec<AudioSession>> {
        #[cfg(windows)]
        {
            crate::com::ensure_mta()?;
            self.sessions.sample()
        }
        #[cfg(not(windows))]
        {
            Ok(Vec::new())
        }
    }
}

// [Diubah oleh Gemini - 2026-11-29] Tambah audio::set_volume() untuk mengatur volume (0..1) dan mute semua sesi milik pid.
/// Atur volume (di-clamp 0.0..=1.0) dan status mute pada semua sesi audio WASAPI milik `pid`.
pub fn set_volume(pid: u32, volume: f32, muted: bool) -> crate::Result<()> {
    let clamped = clamp_volume(volume);
    #[cfg(windows)]
    {
        crate::com::ensure_mta()?;
        win_impl::set_volume_impl(pid, clamped, muted)
    }
    #[cfg(not(windows))]
    {
        let _ = (pid, clamped, muted);
        Err("WASAPI hanya tersedia di Windows".into())
    }
}

fn clamp_volume(volume: f32) -> f32 {
    if volume.is_nan() {
        0.0
    } else {
        volume.clamp(0.0, 1.0)
    }
}

fn strip_exe_suffix(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".exe") && name.len() > 4 {
        name[..name.len() - 4].to_string()
    } else {
        name.to_string()
    }
}

fn clean_session_display_name(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with('@') {
        None
    } else {
        Some(trimmed.to_string())
    }
}

#[cfg(windows)]
mod win_impl {
    use super::*;
    use base64::Engine;
    use image::codecs::png::PngEncoder;
    use image::imageops::FilterType;
    use image::{ColorType, ImageBuffer, ImageEncoder, Rgba};
    use std::ffi::c_void;
    use std::mem::size_of;
    use windows::core::{Interface, PCWSTR, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, ERROR_NOT_FOUND};
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ,
    };
    use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
    use windows::Win32::Media::Audio::{
        eMultimedia, eRender, AudioSessionStateActive, AudioSessionStateInactive,
        IAudioSessionControl, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
        ISimpleAudioVolume, MMDeviceEnumerator,
    };
    use windows::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, FILE_ATTRIBUTE_NORMAL,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL};
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::Shell::{
        ExtractIconExW, SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON,
    };
    use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};

    const SYSTEM_PEAK_THRESHOLD: f32 = 0.001;
    const MAX_EXE_CACHE: usize = 256;

    struct Session {
        pid: u32,
        ctrl: IAudioSessionControl,
        meter: Option<IAudioMeterInformation>,
        volume: Option<ISimpleAudioVolume>,
        process_name: String,
        display_name: String,
        icon: Option<String>,
    }

    #[derive(Default)]
    pub(super) struct SessionList {
        enumerator: Option<IMMDeviceEnumerator>,
        pid_meta: HashMap<u32, (String, String, Option<String>)>,
        entries: Vec<Session>,
        refreshed: Option<std::time::Instant>,
    }

    impl SessionList {
        pub(super) fn sample(&mut self) -> crate::Result<Vec<AudioSession>> {
            // Temukan sesi baru dan pergantian endpoint setiap tiga detik.
            if self
                .refreshed
                .is_none_or(|last| last.elapsed() >= std::time::Duration::from_secs(3))
            {
                match enumerate_sessions(&mut self.enumerator, &mut self.pid_meta) {
                    Ok(entries) => {
                        self.entries = entries;
                        self.refreshed = Some(std::time::Instant::now());
                    }
                    Err(e) => {
                        self.enumerator = None;
                        self.entries.clear();
                        return Err(e);
                    }
                }
            }
            Ok(read_levels(&self.entries))
        }
    }

    fn enumerate_sessions(
        enumerator_slot: &mut Option<IMMDeviceEnumerator>,
        pid_meta: &mut HashMap<u32, (String, String, Option<String>)>,
    ) -> crate::Result<Vec<Session>> {
        unsafe {
            let enumerator = match enumerator_slot.as_ref() {
                Some(e) => e.clone(),
                None => {
                    let e: IMMDeviceEnumerator =
                        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                            .map_err(|err| format!("IMMDeviceEnumerator gagal: {err}"))?;
                    *enumerator_slot = Some(e.clone());
                    e
                }
            };

            let device = match enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) {
                Ok(d) => d,
                Err(e) if e.code() == ERROR_NOT_FOUND.to_hresult() => {
                    pid_meta.clear();
                    return Ok(vec![]);
                }
                Err(e) => return Err(format!("GetDefaultAudioEndpoint gagal: {e}")),
            };

            let manager: IAudioSessionManager2 = device
                .Activate(CLSCTX_ALL, None)
                .map_err(|e| format!("IAudioSessionManager2 Activate gagal: {e}"))?;

            let session_enum = manager
                .GetSessionEnumerator()
                .map_err(|e| format!("GetSessionEnumerator gagal: {e}"))?;

            let count = session_enum
                .GetCount()
                .map_err(|e| format!("GetCount gagal: {e}"))?;

            let mut entries = Vec::with_capacity(count.max(0) as usize);
            let mut active_pids = std::collections::HashSet::with_capacity(count.max(0) as usize);
            for i in 0..count {
                let Ok(ctrl) = session_enum.GetSession(i) else {
                    continue;
                };
                let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else {
                    continue;
                };

                let pid = ctrl2.GetProcessId().unwrap_or(0);
                active_pids.insert(pid);

                let (process_name, display_name, icon) = if pid == 0 {
                    let session_display = read_session_display_name(&ctrl);
                    (
                        "System".to_string(),
                        session_display.unwrap_or_else(|| "System Sounds".to_string()),
                        None,
                    )
                } else if let Some(cached) = pid_meta.get(&pid) {
                    cached.clone()
                } else {
                    let session_display = read_session_display_name(&ctrl);
                    let resolved = resolve_process_info(pid, session_display);
                    pid_meta.insert(pid, resolved.clone());
                    resolved
                };

                entries.push(Session {
                    pid,
                    meter: ctrl.cast().ok(),
                    volume: ctrl.cast().ok(),
                    ctrl,
                    process_name,
                    display_name,
                    icon,
                });
            }
            pid_meta.retain(|pid, _| active_pids.contains(pid));
            Ok(entries)
        }
    }


    thread_local! {
        static MIXER_CACHE: std::cell::RefCell<MixerCache> = std::cell::RefCell::new(MixerCache::default());
    }

    #[derive(Default)]
    struct MixerCache {
        enumerator: Option<IMMDeviceEnumerator>,
        pid_meta: HashMap<u32, (String, String, Option<String>)>,
    }

    fn mixer_entries() -> crate::Result<Vec<Session>> {
        MIXER_CACHE.with_borrow_mut(|cache| enumerate_sessions(&mut cache.enumerator, &mut cache.pid_meta))
    }

    fn session_id(ctrl: &IAudioSessionControl) -> Option<String> {
        unsafe {
            let id = ctrl.cast::<IAudioSessionControl2>().ok()?.GetSessionInstanceIdentifier().ok()?;
            let text = id.to_string().ok();
            CoTaskMemFree(Some(id.0.cast()));
            text.filter(|text| !text.is_empty())
        }
    }

    pub(super) fn mixer_sessions() -> crate::Result<Vec<MixerSession>> {
        let mut rows = Vec::new();
        for entry in mixer_entries()? {
            unsafe {
                if entry.ctrl.GetState().ok() != Some(AudioSessionStateActive) { continue; }
                let (Some(id), Some(control)) = (session_id(&entry.ctrl), entry.volume) else { continue };
                let (Ok(volume), Ok(muted)) = (control.GetMasterVolume(), control.GetMute()) else { continue };
                rows.push(mixer_session(id, entry.display_name, entry.icon, volume, muted.as_bool()));
            }
        }
        rows.sort_by(|a, b| a.display_name.cmp(&b.display_name).then_with(|| a.id.cmp(&b.id)));
        Ok(rows)
    }

    pub(super) fn set_mixer_session(id: &str, volume: Option<f32>, muted: Option<bool>) -> crate::Result<()> {
        let control = mixer_entries()?.into_iter().find_map(|entry| {
            (session_id(&entry.ctrl).as_deref() == Some(id)).then_some(entry.volume).flatten()
        }).ok_or("Sesi audio sudah tidak tersedia.")?;
        unsafe {
            if let Some(volume) = volume {
                control.SetMasterVolume(volume, std::ptr::null()).map_err(|e| e.to_string())?;
            }
            if let Some(muted) = muted {
                control.SetMute(muted, std::ptr::null()).map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }

    fn read_levels(entries: &[Session]) -> Vec<AudioSession> {
        let mut by_pid: HashMap<u32, AudioSession> = HashMap::new();
        unsafe {
            for session in entries {
                let pid = session.pid;
                let state = session.ctrl.GetState().unwrap_or(AudioSessionStateInactive);
                let active = state == AudioSessionStateActive;
                let peak = session
                    .meter
                    .as_ref()
                    .and_then(|m| m.GetPeakValue().ok())
                    .unwrap_or(0.0)
                    .clamp(0.0, 1.0);
                if pid == 0 && peak <= SYSTEM_PEAK_THRESHOLD {
                    continue;
                }
                let (volume, muted) = match &session.volume {
                    Some(vol) => (
                        vol.GetMasterVolume()
                            .ok()
                            .filter(|v| v.is_finite())
                            .map(clamp_volume)
                            .unwrap_or(1.0),
                        vol.GetMute().is_ok_and(|v| v.as_bool()),
                    ),
                    None => (1.0, false),
                };
                by_pid
                    .entry(pid)
                    .and_modify(|existing| {
                        let prefer_new = (active && !existing.active)
                            || (active == existing.active && peak > existing.peak);
                        if prefer_new {
                            existing.volume = volume;
                            existing.muted = muted;
                        }
                        if peak > existing.peak {
                            existing.peak = peak;
                        }
                        existing.active |= active;
                        if existing.display_name.is_empty() && !session.display_name.is_empty() {
                            existing.display_name = session.display_name.clone();
                        }
                        if existing.icon.is_none() && session.icon.is_some() {
                            existing.icon = session.icon.clone();
                        }
                    })
                    .or_insert_with(|| AudioSession {
                        pid,
                        process_name: session.process_name.clone(),
                        display_name: session.display_name.clone(),
                        peak,
                        active,
                        is_media_source: false,
                        icon: session.icon.clone(),
                        volume,
                        muted,
                    });
            }

            let mut out: Vec<AudioSession> = by_pid.into_values().collect();
            out.sort_by(|a, b| {
                b.peak
                    .total_cmp(&a.peak)
                    .then_with(|| b.active.cmp(&a.active))
                    .then_with(|| a.display_name.cmp(&b.display_name))
            });
            out
        }
    }

    // [Diubah oleh Gemini - 2026-11-29] Set ISimpleAudioVolume (volume 0..1 & mute) semua sesi milik pid.
    pub(super) fn set_volume_impl(pid: u32, volume: f32, muted: bool) -> crate::Result<()> {
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| format!("IMMDeviceEnumerator gagal: {e}"))?;

            let device = match enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) {
                Ok(d) => d,
                Err(e) if e.code() == ERROR_NOT_FOUND.to_hresult() => {
                    return Err("tidak ada perangkat audio output default".into())
                }
                Err(e) => return Err(format!("GetDefaultAudioEndpoint gagal: {e}")),
            };

            let manager: IAudioSessionManager2 = device
                .Activate(CLSCTX_ALL, None)
                .map_err(|e| format!("IAudioSessionManager2 Activate gagal: {e}"))?;

            let session_enum = manager
                .GetSessionEnumerator()
                .map_err(|e| format!("GetSessionEnumerator gagal: {e}"))?;

            let count = session_enum
                .GetCount()
                .map_err(|e| format!("GetCount gagal: {e}"))?;

            let mut matched: u32 = 0;
            let mut updated: u32 = 0;
            let mut last_err: Option<String> = None;

            for i in 0..count {
                let Ok(ctrl) = session_enum.GetSession(i) else {
                    continue;
                };
                let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else {
                    continue;
                };
                let Ok(sess_pid) = ctrl2.GetProcessId() else {
                    continue;
                };
                if sess_pid != pid {
                    continue;
                }
                matched += 1;

                match ctrl.cast::<ISimpleAudioVolume>() {
                    Ok(vol_ctrl) => {
                        let res_vol = vol_ctrl.SetMasterVolume(volume, std::ptr::null());
                        let res_mute = vol_ctrl.SetMute(muted, std::ptr::null());
                        match (res_vol, res_mute) {
                            (Ok(()), Ok(())) => updated += 1,
                            (Err(e), _) => {
                                last_err = Some(format!("SetMasterVolume gagal: {e}"));
                            }
                            (_, Err(e)) => {
                                last_err = Some(format!("SetMute gagal: {e}"));
                            }
                        }
                    }
                    Err(e) => {
                        last_err = Some(format!("ISimpleAudioVolume tidak tersedia: {e}"));
                    }
                }
            }

            if matched == 0 {
                Err(format!("tidak ada sesi audio untuk pid {pid}"))
            } else if updated == 0 {
                Err(last_err.unwrap_or_else(|| format!("gagal mengatur volume untuk pid {pid}")))
            } else {
                Ok(())
            }
        }
    }

    unsafe fn read_session_display_name(
        ctrl: &windows::Win32::Media::Audio::IAudioSessionControl,
    ) -> Option<String> {
        let pwstr = ctrl.GetDisplayName().ok()?;
        if pwstr.is_null() {
            return None;
        }
        let s = pwstr.to_string().ok();
        CoTaskMemFree(Some(pwstr.0 as *const c_void));
        s.and_then(|v| clean_session_display_name(&v))
    }

    fn resolve_process_info(
        pid: u32,
        session_display: Option<String>,
    ) -> (String, String, Option<String>) {
        let exe_path = query_process_image_path(pid);
        let Some(path) = exe_path else {
            let fallback = session_display
                .clone()
                .unwrap_or_else(|| format!("PID {pid}"));
            return (format!("pid-{pid}.exe"), fallback, None);
        };

        let process_name = path.rsplit(['\\', '/']).next().unwrap_or(&path).to_string();

        let meta = get_or_load_exe_meta(&path);

        let display_name = session_display
            .or_else(|| meta.file_description.clone())
            .unwrap_or_else(|| strip_exe_suffix(&process_name));

        (process_name, display_name, meta.icon_data_url)
    }

    fn query_process_image_path(pid: u32) -> Option<String> {
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut buf = vec![0u16; 1024];
            let mut size = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_WIN32,
                PWSTR(buf.as_mut_ptr()),
                &mut size,
            )
            .is_ok();
            let _ = CloseHandle(handle);
            if !ok || size == 0 {
                return None;
            }
            Some(String::from_utf16_lossy(&buf[..size as usize]))
        }
    }

    fn get_or_load_exe_meta(exe_path: &str) -> CachedExeMeta {
        let key = exe_path.to_ascii_lowercase();
        if let Ok(guard) = exe_cache().lock() {
            if let Some(cached) = guard.get(&key) {
                return cached.clone();
            }
        }

        let wide: Vec<u16> = exe_path.encode_utf16().chain(std::iter::once(0)).collect();
        let file_description = read_file_description(&wide);
        let icon_data_url = extract_exe_icon_png(&wide);

        let meta = CachedExeMeta {
            file_description,
            icon_data_url,
        };

        if let Ok(mut guard) = exe_cache().lock() {
            if guard.len() >= MAX_EXE_CACHE {
                guard.clear();
            }
            guard.insert(key, meta.clone());
        }
        meta
    }

    fn read_file_description(wide_path: &[u16]) -> Option<String> {
        unsafe {
            let mut handle = 0u32;
            let size = GetFileVersionInfoSizeW(PCWSTR(wide_path.as_ptr()), Some(&mut handle));
            if size == 0 {
                return None;
            }
            let mut buf = vec![0u8; size as usize];
            GetFileVersionInfoW(
                PCWSTR(wide_path.as_ptr()),
                Some(0),
                size,
                buf.as_mut_ptr() as *mut c_void,
            )
            .ok()?;

            // Cari pasangan (lang, codepage) di \VarFileInfo\Translation
            let mut subblocks = Vec::new();
            let trans_query: Vec<u16> = "\\VarFileInfo\\Translation\0".encode_utf16().collect();
            let mut ptr: *mut c_void = std::ptr::null_mut();
            let mut len: u32 = 0;
            if VerQueryValueW(
                buf.as_ptr() as *const c_void,
                PCWSTR(trans_query.as_ptr()),
                &mut ptr,
                &mut len,
            )
            .as_bool()
                && !ptr.is_null()
                && len >= 4
            {
                let pair = std::slice::from_raw_parts(ptr as *const u16, 2);
                subblocks.push(format!(
                    "\\StringFileInfo\\{:04x}{:04x}\\FileDescription\0",
                    pair[0], pair[1]
                ));
            }
            subblocks.push("\\StringFileInfo\\040904b0\\FileDescription\0".to_string());
            subblocks.push("\\StringFileInfo\\040904e4\\FileDescription\0".to_string());

            for sub in subblocks {
                let sub_w: Vec<u16> = sub.encode_utf16().collect();
                let mut val_ptr: *mut c_void = std::ptr::null_mut();
                let mut val_len: u32 = 0;
                if VerQueryValueW(
                    buf.as_ptr() as *const c_void,
                    PCWSTR(sub_w.as_ptr()),
                    &mut val_ptr,
                    &mut val_len,
                )
                .as_bool()
                    && !val_ptr.is_null()
                    && val_len > 1
                {
                    let slice = std::slice::from_raw_parts(
                        val_ptr as *const u16,
                        (val_len as usize).saturating_sub(1),
                    );
                    let desc = String::from_utf16_lossy(slice)
                        .trim_matches('\0')
                        .trim()
                        .to_string();
                    if !desc.is_empty() {
                        return Some(desc);
                    }
                }
            }
            None
        }
    }

    struct IconGuard(HICON);
    impl Drop for IconGuard {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                unsafe {
                    let _ = DestroyIcon(self.0);
                }
            }
        }
    }

    struct GdiObjGuard(HGDIOBJ);
    impl Drop for GdiObjGuard {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                unsafe {
                    let _ = DeleteObject(self.0);
                }
            }
        }
    }

    fn extract_exe_icon_png(wide_path: &[u16]) -> Option<String> {
        unsafe {
            let mut shfi = SHFILEINFOW::default();
            let res = SHGetFileInfoW(
                PCWSTR(wide_path.as_ptr()),
                FILE_ATTRIBUTE_NORMAL,
                Some(&mut shfi),
                size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_LARGEICON,
            );

            let hicon = if res != 0 && !shfi.hIcon.is_invalid() {
                shfi.hIcon
            } else {
                let mut large = HICON::default();
                let extracted =
                    ExtractIconExW(PCWSTR(wide_path.as_ptr()), 0, Some(&mut large), None, 1);
                if extracted == 0 || large.is_invalid() {
                    return None;
                }
                large
            };
            let _icon_guard = IconGuard(hicon);

            let mut info = ICONINFO::default();
            GetIconInfo(hicon, &mut info).ok()?;
            let _color_guard = GdiObjGuard(HGDIOBJ(info.hbmColor.0));
            let _mask_guard = GdiObjGuard(HGDIOBJ(info.hbmMask.0));

            if info.hbmColor.is_invalid() {
                return None;
            }

            let mut bmp = BITMAP::default();
            if GetObjectW(
                HGDIOBJ(info.hbmColor.0),
                size_of::<BITMAP>() as i32,
                Some(&mut bmp as *mut BITMAP as *mut c_void),
            ) == 0
            {
                return None;
            }
            let width = bmp.bmWidth;
            let height = bmp.bmHeight.abs();
            if width <= 0 || height <= 0 || width > 512 || height > 512 {
                return None;
            }

            let hdc = CreateCompatibleDC(None);
            if hdc.is_invalid() {
                return None;
            }

            let mut bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height, // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };

            let pixel_count = (width as usize) * (height as usize);
            let mut bgra = vec![0u8; pixel_count * 4];
            let lines = GetDIBits(
                hdc,
                info.hbmColor,
                0,
                height as u32,
                Some(bgra.as_mut_ptr() as *mut c_void),
                &mut bmi,
                DIB_RGB_COLORS,
            );

            // Jika seluruh kanal alpha 0 (ikon lama tanpa alpha), pakai hbmMask untuk transparansi.
            let any_alpha = bgra.as_chunks::<4>().0.iter().any(|px| px[3] != 0);
            if lines > 0 && !any_alpha && !info.hbmMask.is_invalid() {
                let mut mask_bgra = vec![0u8; pixel_count * 4];
                let mask_lines = GetDIBits(
                    hdc,
                    info.hbmMask,
                    0,
                    height as u32,
                    Some(mask_bgra.as_mut_ptr() as *mut c_void),
                    &mut bmi,
                    DIB_RGB_COLORS,
                );
                if mask_lines > 0 {
                    for (px, mpx) in bgra
                        .as_chunks_mut::<4>()
                        .0
                        .iter_mut()
                        .zip(mask_bgra.as_chunks::<4>().0.iter())
                    {
                        px[3] = if mpx[0] == 0 { 255 } else { 0 };
                    }
                } else {
                    for px in bgra.as_chunks_mut::<4>().0 {
                        px[3] = 255;
                    }
                }
            }

            let _ = DeleteDC(hdc);
            if lines == 0 {
                return None;
            }

            // Konversi BGRA -> RGBA
            let mut rgba = vec![0u8; pixel_count * 4];
            for (dst, src) in rgba
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(bgra.as_chunks::<4>().0.iter())
            {
                dst[0] = src[2];
                dst[1] = src[1];
                dst[2] = src[0];
                dst[3] = src[3];
            }

            let img: ImageBuffer<Rgba<u8>, Vec<u8>> =
                ImageBuffer::from_raw(width as u32, height as u32, rgba)?;
            let resized = if width != 32 || height != 32 {
                image::imageops::resize(&img, 32, 32, FilterType::Triangle)
            } else {
                img
            };

            let mut png_bytes = Vec::new();
            let encoder = PngEncoder::new(&mut png_bytes);
            encoder
                .write_image(resized.as_raw(), 32, 32, ColorType::Rgba8.into())
                .ok()?;

            let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
            Some(format!("data:image/png;base64,{b64}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixer_mapping_keeps_two_sessions_separate_and_clamps_levels() {
        let first = mixer_session("a".into(), "Uji".into(), None, 2.0, true);
        let second = mixer_session("b".into(), "Uji".into(), None, -1.0, false);
        assert_eq!((first.id.as_str(), first.volume, first.muted), ("a", 1.0, true));
        assert_eq!((second.id.as_str(), second.volume, second.muted), ("b", 0.0, false));
    }

    #[test]
    fn strip_exe_suffix_works() {
        assert_eq!(strip_exe_suffix("Discord.exe"), "Discord");
        assert_eq!(strip_exe_suffix("SPOTIFY.EXE"), "SPOTIFY");
        assert_eq!(strip_exe_suffix("System"), "System");
    }

    #[test]
    fn clean_session_display_name_ignores_resource_refs() {
        assert_eq!(
            clean_session_display_name("@%SystemRoot%\\System32\\AudioSrv.Dll,-202"),
            None
        );
        assert_eq!(clean_session_display_name("   "), None);
        assert_eq!(
            clean_session_display_name("  Discord  "),
            Some("Discord".to_string())
        );
    }

    // [Diubah oleh Gemini - 2026-11-29] Unit test v2: clamp volume 0..1 dan serialisasi AudioSession v2.
    #[test]
    fn clamp_volume_handles_bounds_and_nan() {
        assert_eq!(clamp_volume(-0.25), 0.0);
        assert_eq!(clamp_volume(0.0), 0.0);
        assert_eq!(clamp_volume(0.65), 0.65);
        assert_eq!(clamp_volume(1.5), 1.0);
        assert_eq!(clamp_volume(f32::NAN), 0.0);
        assert_eq!(clamp_volume(f32::INFINITY), 1.0);
        assert_eq!(clamp_volume(f32::NEG_INFINITY), 0.0);
    }

    #[test]
    fn audio_session_v2_serde_camel_case() {
        let sess = AudioSession {
            pid: 1234,
            process_name: "Spotify.exe".to_string(),
            display_name: "Spotify".to_string(),
            peak: 0.42,
            active: true,
            is_media_source: false,
            icon: None,
            volume: 0.75,
            muted: true,
        };
        let v = serde_json::to_value(&sess).unwrap();
        assert_eq!(v["volume"], serde_json::json!(0.75));
        assert_eq!(v["muted"], serde_json::json!(true));
        assert_eq!(v["isMediaSource"], serde_json::json!(false));
    }
}
