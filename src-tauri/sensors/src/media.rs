//! Media yang sedang diputar via Windows GSMTC. Kerangka [Claude]; implementasi Gemini B.
// [Diubah oleh Gemini - 2026-11-28] Implementasi penuh GSMTC current(), control(), classify(), cache thumbnail & accent_color.
// [Diubah oleh Gemini - 2026-11-29] Tambah v2: shuffle/repeat/can_seek/can_shuffle/can_repeat, MediaAction::{ShuffleToggle, RepeatCycle}, dan media::seek().
// [Diubah oleh Gemini - 2026-11-29] Optimasi v4.1: tambah MediaMonitor dengan cache GSMTC SessionManager & cache klasifikasi jendela browser (hindari RequestAsync + EnumWindows tiap detik).

use image::imageops::FilterType;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    Spotify,
    YoutubeMusic,
    Youtube,
    MediaPlayer,
    Browser,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaAction {
    PlayPause,
    Next,
    Prev,
    ShuffleToggle,
    RepeatCycle,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaState {
    pub source_app_id: String,
    pub source_kind: SourceKind,
    pub source_name: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// data URL (PNG/JPEG base64) atau None
    pub thumbnail: Option<String>,
    /// "playing" | "paused" | "stopped"
    pub status: String,
    pub position_ms: Option<u64>,
    pub duration_ms: Option<u64>,
    /// epoch ms saat position_ms diukur
    pub updated_at: u64,
    pub can_prev: bool,
    pub can_next: bool,
    pub can_play_pause: bool,
    /// warna dominan sampul "#RRGGBB"
    pub accent_color: Option<String>,
    /// v2: status acak; None bila sumber tidak melaporkan
    pub shuffle: Option<bool>,
    /// v2: "none" | "track" | "list"; None bila sumber tidak melaporkan
    pub repeat: Option<String>,
    /// v2: izin kontrol dari GSMTC PlaybackInfo.Controls
    pub can_seek: bool,
    pub can_shuffle: bool,
    pub can_repeat: bool,
}

type ThumbEntry = (Option<String>, Option<String>);

fn thumb_cache() -> &'static Mutex<HashMap<(String, String), ThumbEntry>> {
    static CACHE: OnceLock<Mutex<HashMap<(String, String), ThumbEntry>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Sesi media terbaik saat ini (prioritas: sesi yang `playing`, lalu current session GSMTC). None = tidak ada.
/// Thumbnail boleh di-cache per (sourceAppId,title) agar tidak dibaca ulang tiap detik.
pub fn current() -> crate::Result<Option<MediaState>> {
    MediaMonitor::default().sample()
}

/// Pemantau media stateful yang menyimpan GSMTC SessionManager & cache klasifikasi jendela browser
/// agar sampling berkala tidak memanggil `RequestAsync` maupun `EnumWindows` tiap detik.
#[derive(Default)]
pub struct MediaMonitor {
    #[cfg(windows)]
    inner: win_impl::MonitorState,
}

impl MediaMonitor {
    pub fn sample(&mut self) -> crate::Result<Option<MediaState>> {
        #[cfg(windows)]
        {
            crate::com::run_in_mta(|| self.inner.sample())
        }
        #[cfg(not(windows))]
        {
            Ok(None)
        }
    }
}

/// Kirim perintah ke sesi yang sama dengan `current()`.
pub fn control(action: MediaAction) -> crate::Result<()> {
    #[cfg(windows)]
    {
        crate::com::run_in_mta(move || win_impl::control_impl(action))
    }
    #[cfg(not(windows))]
    {
        let _ = action;
        Err("GSMTC hanya tersedia di Windows".into())
    }
}

// [Diubah oleh Gemini - 2026-11-29] Tambah media::seek() serta helper murni siklus repeat & konversi 100 ns.
/// Geser posisi pemutaran sesi media aktif ke `position_ms` (TryChangePlaybackPositionAsync, satuan 100 ns).
pub fn seek(position_ms: u64) -> crate::Result<()> {
    #[cfg(windows)]
    {
        crate::com::run_in_mta(move || win_impl::seek_impl(position_ms))
    }
    #[cfg(not(windows))]
    {
        let _ = position_ms;
        Err("GSMTC hanya tersedia di Windows".into())
    }
}

/// Siklus mode repeat v2: none -> list -> track -> none (None/tak dikenal dianggap none -> list).
fn next_repeat_mode(current: Option<&str>) -> &'static str {
    match current {
        Some("list") => "track",
        Some("track") => "none",
        _ => "list",
    }
}

/// Konversi milidetik ke satuan 100 nanodetik GSMTC dengan saturasi aman i64.
fn ms_to_100ns_ticks(position_ms: u64) -> i64 {
    u128::from(position_ms)
        .saturating_mul(10_000)
        .min(i64::MAX as u128) as i64
}

/// Klasifikasi sumber dari AUMID + (opsional) judul jendela browser. Wajib diuji unit test.
pub fn classify(source_app_id: &str, window_titles: &[String], title: &str) -> SourceKind {
    let lower = source_app_id.trim().to_ascii_lowercase();

    // 1. Spotify
    if lower == "spotify.exe"
        || lower.starts_with("spotifyab.spotifymusic")
        || lower.contains("spotify")
    {
        return SourceKind::Spotify;
    }

    // 2. Windows Media Player (modern & legacy)
    if lower.starts_with("microsoft.zunemusic")
        || lower.starts_with("microsoft.zunevideo")
        || lower.starts_with("microsoft.media.player")
        || lower.contains("microsoft.zunemusic")
        || lower.contains("microsoft.zunevideo")
        || lower.contains("microsoft.media.player")
        || lower == "wmplayer.exe"
    {
        return SourceKind::MediaPlayer;
    }

    // 3. YouTube Music PWA (Chrome/Edge AUMID memuat "YouTube Music" atau ID aplikasi PWA resmi YT Music)
    if lower.contains("youtube music")
        || lower.contains("youtubemusic")
        || lower.contains("cinhimbnkkaeohfgghhklpknlkffjgod")
    {
        return SourceKind::YoutubeMusic;
    }

    // 4. Judul jendela browser: bedakan " - YouTube Music" vs " - YouTube"
    if let Some(kind) = classify_from_window_titles(window_titles, title) {
        return kind;
    }

    // 5. Browser lain tanpa kecocokan YouTube / YouTube Music
    if is_browser_aumid(&lower) {
        return SourceKind::Browser;
    }

    SourceKind::Other
}

fn is_browser_aumid(lower: &str) -> bool {
    const BROWSER_TOKENS: &[&str] = &[
        "chrome",
        "msedge",
        "microsoft.microsoftedge",
        "firefox",
        "mozilla",
        "brave",
        "opera",
        "vivaldi",
        "chromium",
        "waterfox",
        "librewolf",
        "308046b0af4a39cb", // AUMID baku Firefox 64-bit di Windows
        "e7cf176e110c211b", // AUMID baku Firefox 32-bit di Windows
    ];
    BROWSER_TOKENS.iter().any(|tok| lower.contains(tok))
}

/// Bersihkan sufiks nama browser umum di akhir judul jendela (termasuk zero-width space pada Edge).
fn strip_browser_suffix(raw: &str) -> String {
    let cleaned = raw.replace('\u{200b}', "");
    let mut s = cleaned.trim().to_string();

    // Hapus sufiks browser utama & pola profil Edge/Chrome (" - Personal - Microsoft Edge", dst.)
    let browser_endings = [
        " - google chrome",
        " - microsoft edge",
        " — mozilla firefox",
        " - mozilla firefox",
        " - firefox",
        " - brave",
        " - opera",
        " - opera gx",
        " - vivaldi",
        " - chromium",
    ];

    let mut stripped_browser = false;
    loop {
        let lower = s.to_ascii_lowercase();
        let mut matched = false;
        for end in &browser_endings {
            if lower.ends_with(end) {
                let new_len = s.len() - end.len();
                s.truncate(new_len);
                s = s.trim_end().to_string();
                matched = true;
                stripped_browser = true;
                break;
            }
        }
        if !matched {
            break;
        }
    }

    // Edge/Chrome multi-profil kadang menyisipkan " - Profile 1" / " - Personal" / " - Work" tepat sebelum nama browser.
    if stripped_browser {
        for sep in [" - ", " — "] {
            let lower = s.to_ascii_lowercase();
            if lower.ends_with(" - youtube music") || lower.ends_with(" - youtube") {
                break;
            }
            if let Some(pos) = s.rfind(sep) {
                let head = &s[..pos];
                let head_lower = head.to_ascii_lowercase();
                if head_lower.ends_with(" - youtube music") || head_lower.ends_with(" - youtube") {
                    s = head.trim_end().to_string();
                    break;
                }
            }
        }
    }

    s
}

fn match_yt_suffix(norm_title: &str) -> Option<SourceKind> {
    let lower = norm_title.to_ascii_lowercase();
    if lower == "youtube music" || lower.ends_with(" - youtube music") {
        Some(SourceKind::YoutubeMusic)
    } else if lower == "youtube" || lower.ends_with(" - youtube") {
        Some(SourceKind::Youtube)
    } else {
        None
    }
}

fn classify_from_window_titles(window_titles: &[String], track_title: &str) -> Option<SourceKind> {
    if window_titles.is_empty() {
        return None;
    }

    let needle = track_title.trim().to_ascii_lowercase();

    // Prioritas 1: jendela yang memuat judul lagu saat ini sekaligus berakhiran YouTube Music / YouTube.
    if !needle.is_empty() {
        for raw in window_titles {
            let norm = strip_browser_suffix(raw);
            if norm.to_ascii_lowercase().contains(&needle) {
                if let Some(kind) = match_yt_suffix(&norm) {
                    return Some(kind);
                }
            }
        }
    }

    // Prioritas 2: jendela mana pun yang berakhiran " - YouTube Music" (diutamakan atas " - YouTube").
    let mut found_youtube = false;
    for raw in window_titles {
        let norm = strip_browser_suffix(raw);
        match match_yt_suffix(&norm) {
            Some(SourceKind::YoutubeMusic) => return Some(SourceKind::YoutubeMusic),
            Some(SourceKind::Youtube) => found_youtube = true,
            _ => {}
        }
    }

    if found_youtube {
        Some(SourceKind::Youtube)
    } else {
        None
    }
}

fn source_display_name(kind: SourceKind, source_app_id: &str) -> String {
    match kind {
        SourceKind::Spotify => "Spotify".to_string(),
        SourceKind::YoutubeMusic => "YouTube Music".to_string(),
        SourceKind::Youtube => "YouTube".to_string(),
        SourceKind::MediaPlayer => "Media Player".to_string(),
        SourceKind::Browser => {
            let lower = source_app_id.to_ascii_lowercase();
            if lower.contains("msedge") || lower.contains("microsoftedge") {
                "Microsoft Edge".to_string()
            } else if lower.contains("chrome") {
                "Google Chrome".to_string()
            } else if lower.contains("firefox")
                || lower.contains("mozilla")
                || lower.contains("308046b0af4a39cb")
                || lower.contains("e7cf176e110c211b")
            {
                "Firefox".to_string()
            } else if lower.contains("brave") {
                "Brave".to_string()
            } else if lower.contains("opera") {
                "Opera".to_string()
            } else if lower.contains("vivaldi") {
                "Vivaldi".to_string()
            } else {
                "Browser".to_string()
            }
        }
        SourceKind::Other => clean_other_source_name(source_app_id),
    }
}

fn clean_other_source_name(source_app_id: &str) -> String {
    let trimmed = source_app_id.trim();
    if trimmed.is_empty() {
        return "Media".to_string();
    }
    // Jika path penuh, ambil nama file terakhir
    let base = trimmed.rsplit(['\\', '/']).next().unwrap_or(trimmed);
    // Hapus "!App" pada UWP AUMID
    let before_bang = base.split('!').next().unwrap_or(base);
    // Hapus publisher hash "_xxxx" pada UWP AUMID bila bukan exe
    let without_hash = if !before_bang.to_ascii_lowercase().ends_with(".exe") {
        if let Some((pkg, _hash)) = before_bang.rsplit_once('_') {
            pkg.rsplit('.').next().unwrap_or(pkg)
        } else {
            before_bang
        }
    } else {
        before_bang
    };
    let lower = without_hash.to_ascii_lowercase();
    let stripped = if lower.ends_with(".exe") && without_hash.len() > 4 {
        &without_hash[..without_hash.len() - 4]
    } else {
        without_hash
    };
    if stripped.is_empty() {
        "Media".to_string()
    } else {
        stripped.to_string()
    }
}

/// Deteksi MIME gambar dari magic bytes; fallback ke ContentType stream atau image/png.
fn detect_mime(bytes: &[u8], content_type: &str) -> &'static str {
    if bytes.len() >= 8 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" {
        return "image/png";
    }
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return "image/jpeg";
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return "image/webp";
    }
    if bytes.len() >= 6 && (&bytes[0..6] == b"GIF87a" || &bytes[0..6] == b"GIF89a") {
        return "image/gif";
    }
    let ct = content_type.to_ascii_lowercase();
    if ct.contains("jpeg") || ct.contains("jpg") {
        "image/jpeg"
    } else if ct.contains("webp") {
        "image/webp"
    } else {
        "image/png"
    }
}

/// Warna dominan sederhana dari sampul: resize kecil (24x24) lalu rata-rata berbobot saturasi.
fn extract_accent_color(bytes: &[u8]) -> Option<String> {
    let img = image::load_from_memory(bytes).ok()?;
    let small = img.resize_exact(24, 24, FilterType::Triangle).to_rgba8();

    let mut w_sum = 0.0_f64;
    let mut r_sum = 0.0_f64;
    let mut g_sum = 0.0_f64;
    let mut b_sum = 0.0_f64;

    let mut plain_count = 0.0_f64;
    let mut pr_sum = 0.0_f64;
    let mut pg_sum = 0.0_f64;
    let mut pb_sum = 0.0_f64;

    for px in small.pixels() {
        let [r, g, b, a] = px.0;
        if a < 128 {
            continue;
        }
        let rf = r as f64;
        let gf = g as f64;
        let bf = b as f64;

        plain_count += 1.0;
        pr_sum += rf;
        pg_sum += gf;
        pb_sum += bf;

        let max_c = rf.max(gf).max(bf);
        let min_c = rf.min(gf).min(bf);
        let val = max_c / 255.0;
        let sat = if max_c > 0.0 {
            (max_c - min_c) / max_c
        } else {
            0.0
        };

        // Beri bobot lebih tinggi pada warna jenuh dan tidak terlalu gelap/terang.
        let lum_factor = (1.0 - (val - 0.55).abs() * 1.4).clamp(0.05, 1.0);
        let weight = (sat * sat) * (0.2 + 0.8 * lum_factor);
        if weight > 0.001 {
            w_sum += weight;
            r_sum += rf * weight;
            g_sum += gf * weight;
            b_sum += bf * weight;
        }
    }

    if plain_count == 0.0 {
        return None;
    }

    let (mut r, mut g, mut b) = if w_sum > 0.02 {
        (r_sum / w_sum, g_sum / w_sum, b_sum / w_sum)
    } else {
        (
            pr_sum / plain_count,
            pg_sum / plain_count,
            pb_sum / plain_count,
        )
    };

    // Pastikan aksen tidak terlalu gelap di atas permukaan kaca gelap.
    let max_c = r.max(g).max(b);
    if max_c > 1.0 && max_c < 96.0 {
        let boost = (96.0 / max_c).min(2.2);
        r = (r * boost).min(255.0);
        g = (g * boost).min(255.0);
        b = (b * boost).min(255.0);
    }

    Some(format!(
        "#{:02X}{:02X}{:02X}",
        r.round().clamp(0.0, 255.0) as u8,
        g.round().clamp(0.0, 255.0) as u8,
        b.round().clamp(0.0, 255.0) as u8
    ))
}

#[cfg(windows)]
mod win_impl {
    use super::*;
    use base64::Engine;
    use windows::core::{BOOL, PWSTR};
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSession,
        GlobalSystemMediaTransportControlsSessionManager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus,
    };
    use windows::Media::MediaPlaybackAutoRepeatMode;
    use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
    use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
        IsWindowVisible,
    };

    const FILETIME_UNIX_EPOCH_TICKS: i64 = 116_444_736_000_000_000;
    const MAX_THUMB_BYTES: usize = 8 * 1024 * 1024;
    const MAX_THUMB_CACHE: usize = 64;

    fn pick_best_session(
        manager: &GlobalSystemMediaTransportControlsSessionManager,
    ) -> Option<GlobalSystemMediaTransportControlsSession> {
        let current = manager.GetCurrentSession().ok();
        if let Some(ref cur) = current {
            if is_session_playing(cur) {
                return Some(cur.clone());
            }
        }

        if let Ok(sessions) = manager.GetSessions() {
            let count = sessions.Size().unwrap_or(0);
            for i in 0..count {
                if let Ok(sess) = sessions.GetAt(i) {
                    if is_session_playing(&sess) {
                        return Some(sess);
                    }
                }
            }
        }

        current
    }

    fn is_session_playing(session: &GlobalSystemMediaTransportControlsSession) -> bool {
        session
            .GetPlaybackInfo()
            .and_then(|p| p.PlaybackStatus())
            .map(|s| s == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
            .unwrap_or(false)
    }

    fn repeat_mode_to_str(mode: MediaPlaybackAutoRepeatMode) -> Option<&'static str> {
        match mode {
            MediaPlaybackAutoRepeatMode::None => Some("none"),
            MediaPlaybackAutoRepeatMode::Track => Some("track"),
            MediaPlaybackAutoRepeatMode::List => Some("list"),
            _ => None,
        }
    }

    fn str_to_repeat_mode(mode: &str) -> MediaPlaybackAutoRepeatMode {
        match mode {
            "list" => MediaPlaybackAutoRepeatMode::List,
            "track" => MediaPlaybackAutoRepeatMode::Track,
            _ => MediaPlaybackAutoRepeatMode::None,
        }
    }

    const KIND_CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(15);

    #[derive(Default)]
    pub(super) struct MonitorState {
        manager: Option<GlobalSystemMediaTransportControlsSessionManager>,
        kind_cache: Option<(String, String, SourceKind, std::time::Instant)>,
    }

    impl MonitorState {
        fn get_manager(
            &mut self,
        ) -> crate::Result<GlobalSystemMediaTransportControlsSessionManager> {
            if let Some(ref mgr) = self.manager {
                return Ok(mgr.clone());
            }
            let mgr = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
                .map_err(|e| format!("GSMTC RequestAsync gagal: {e}"))?
                .join()
                .map_err(|e| format!("GSMTC manager gagal: {e}"))?;
            self.manager = Some(mgr.clone());
            Ok(mgr)
        }

        pub(super) fn sample(&mut self) -> crate::Result<Option<MediaState>> {
            let manager = self.get_manager()?;
            match sample_with_manager(&manager, &mut self.kind_cache) {
                Ok(state) => Ok(state),
                Err(_) => {
                    // Coba bangun ulang manager sekali bila RPC terputus.
                    self.manager = None;
                    let fresh = self.get_manager()?;
                    sample_with_manager(&fresh, &mut self.kind_cache)
                }
            }
        }
    }

    fn sample_with_manager(
        manager: &GlobalSystemMediaTransportControlsSessionManager,
        kind_cache: &mut Option<(String, String, SourceKind, std::time::Instant)>,
    ) -> crate::Result<Option<MediaState>> {
        let Some(session) = pick_best_session(manager) else {
            return Ok(None);
        };

        let source_app_id = session
            .SourceAppUserModelId()
            .map(|s| s.to_string())
            .unwrap_or_default();

        let media_props = session
            .TryGetMediaPropertiesAsync()
            .and_then(|op| op.join())
            .ok();

        let title = media_props
            .as_ref()
            .and_then(|p| p.Title().ok())
            .map(|s| s.to_string())
            .unwrap_or_default();
        let artist = media_props
            .as_ref()
            .and_then(|p| p.Artist().ok())
            .map(|s| s.to_string())
            .unwrap_or_default();
        let album = media_props
            .as_ref()
            .and_then(|p| p.AlbumTitle().ok())
            .map(|s| s.to_string())
            .unwrap_or_default();

        let lower_aumid = source_app_id.to_ascii_lowercase();
        let skip_window_scan = lower_aumid.contains("spotify")
            || lower_aumid.contains("microsoft.zunemusic")
            || lower_aumid.contains("microsoft.zunevideo")
            || lower_aumid.contains("microsoft.media.player")
            || lower_aumid.contains("youtube music")
            || lower_aumid.contains("cinhimbnkkaeohfgghhklpknlkffjgod");

        let source_kind = if skip_window_scan {
            classify(&source_app_id, &[], &title)
        } else if let Some((cached_aumid, cached_title, cached_kind, cached_at)) =
            kind_cache.as_ref()
        {
            if cached_aumid == &source_app_id
                && cached_title == &title
                && cached_at.elapsed() < KIND_CACHE_TTL
            {
                *cached_kind
            } else {
                let window_titles = browser_window_titles(&lower_aumid);
                let kind = classify(&source_app_id, &window_titles, &title);
                *kind_cache = Some((
                    source_app_id.clone(),
                    title.clone(),
                    kind,
                    std::time::Instant::now(),
                ));
                kind
            }
        } else {
            let window_titles = browser_window_titles(&lower_aumid);
            let kind = classify(&source_app_id, &window_titles, &title);
            *kind_cache = Some((
                source_app_id.clone(),
                title.clone(),
                kind,
                std::time::Instant::now(),
            ));
            kind
        };
        let source_name = source_display_name(source_kind, &source_app_id);

        let playback = session.GetPlaybackInfo().ok();
        let status = match playback.as_ref().and_then(|p| p.PlaybackStatus().ok()) {
            Some(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing) => {
                "playing".to_string()
            }
            Some(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Paused) => {
                "paused".to_string()
            }
            _ => "stopped".to_string(),
        };

        let controls = playback.as_ref().and_then(|p| p.Controls().ok());
        let can_prev = controls
            .as_ref()
            .and_then(|c| c.IsPreviousEnabled().ok())
            .unwrap_or(false);
        let can_next = controls
            .as_ref()
            .and_then(|c| c.IsNextEnabled().ok())
            .unwrap_or(false);
        let can_play_pause = controls
            .as_ref()
            .map(|c| {
                c.IsPlayPauseToggleEnabled().unwrap_or(false)
                    || c.IsPlayEnabled().unwrap_or(false)
                    || c.IsPauseEnabled().unwrap_or(false)
            })
            .unwrap_or(false);
        // [Diubah oleh Gemini - 2026-11-29] Baca status shuffle, repeat, dan capability controls v2 dari GSMTC.
        let shuffle = playback
            .as_ref()
            .and_then(|p| p.IsShuffleActive().ok())
            .and_then(|r| r.Value().ok());
        let repeat = playback
            .as_ref()
            .and_then(|p| p.AutoRepeatMode().ok())
            .and_then(|r| r.Value().ok())
            .and_then(repeat_mode_to_str)
            .map(str::to_string);
        let can_seek = controls
            .as_ref()
            .and_then(|c| c.IsPlaybackPositionEnabled().ok())
            .unwrap_or(false);
        let can_shuffle = controls
            .as_ref()
            .and_then(|c| c.IsShuffleEnabled().ok())
            .unwrap_or(false);
        let can_repeat = controls
            .as_ref()
            .and_then(|c| c.IsRepeatEnabled().ok())
            .unwrap_or(false);

        let now_ms = crate::com::unix_now_ms();
        let (position_ms, duration_ms, updated_at) = match session.GetTimelineProperties().ok() {
            Some(tl) => {
                let start = tl.StartTime().map(|t| t.Duration).unwrap_or(0);
                let end = tl.EndTime().map(|t| t.Duration).unwrap_or(0);
                let pos = tl.Position().map(|t| t.Duration).unwrap_or(0);
                let last_upd = tl.LastUpdatedTime().map(|t| t.UniversalTime).unwrap_or(0);

                let dur_ticks = end.saturating_sub(start);
                let duration = if dur_ticks > 0 {
                    Some((dur_ticks / 10_000) as u64)
                } else {
                    None
                };

                let position = if duration.is_some() || pos > 0 {
                    let rel = pos.saturating_sub(start).max(0);
                    Some((rel / 10_000) as u64)
                } else {
                    None
                };

                let updated = if last_upd > FILETIME_UNIX_EPOCH_TICKS {
                    let ms = ((last_upd - FILETIME_UNIX_EPOCH_TICKS) / 10_000) as u64;
                    // Guard bila jam sistem atau nilai tidak wajar jauh di masa depan
                    if ms <= now_ms.saturating_add(60_000) {
                        ms
                    } else {
                        now_ms
                    }
                } else {
                    now_ms
                };

                (position, duration, updated)
            }
            None => (None, None, now_ms),
        };

        let (thumbnail, accent_color) =
            read_or_cached_thumbnail(&source_app_id, &title, media_props.as_ref());

        Ok(Some(MediaState {
            source_app_id,
            source_kind,
            source_name,
            title,
            artist,
            album,
            thumbnail,
            status,
            position_ms,
            duration_ms,
            updated_at,
            can_prev,
            can_next,
            can_play_pause,
            accent_color,
            shuffle,
            repeat,
            can_seek,
            can_shuffle,
            can_repeat,
        }))
    }

    pub(super) fn control_impl(action: MediaAction) -> crate::Result<()> {
        let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
            .map_err(|e| format!("GSMTC RequestAsync gagal: {e}"))?
            .join()
            .map_err(|e| format!("GSMTC manager gagal: {e}"))?;

        let Some(session) = pick_best_session(&manager) else {
            return Err("tidak ada sesi media aktif".into());
        };

        let ok = match action {
            MediaAction::PlayPause => {
                let toggled = session
                    .TryTogglePlayPauseAsync()
                    .and_then(|op| op.join())
                    .unwrap_or(false);
                if toggled {
                    true
                } else if is_session_playing(&session) {
                    session
                        .TryPauseAsync()
                        .and_then(|op| op.join())
                        .unwrap_or(false)
                } else {
                    session
                        .TryPlayAsync()
                        .and_then(|op| op.join())
                        .unwrap_or(false)
                }
            }
            MediaAction::Next => session
                .TrySkipNextAsync()
                .map_err(|e| format!("TrySkipNextAsync gagal: {e}"))?
                .join()
                .map_err(|e| format!("TrySkipNextAsync join gagal: {e}"))?,
            MediaAction::Prev => session
                .TrySkipPreviousAsync()
                .map_err(|e| format!("TrySkipPreviousAsync gagal: {e}"))?
                .join()
                .map_err(|e| format!("TrySkipPreviousAsync join gagal: {e}"))?,
            // [Diubah oleh Gemini - 2026-11-29] Implementasi v2 ShuffleToggle dan RepeatCycle (none->list->track->none).
            MediaAction::ShuffleToggle => {
                let cur_shuffle = session
                    .GetPlaybackInfo()
                    .ok()
                    .and_then(|p| p.IsShuffleActive().ok())
                    .and_then(|r| r.Value().ok())
                    .unwrap_or(false);
                session
                    .TryChangeShuffleActiveAsync(!cur_shuffle)
                    .map_err(|e| format!("TryChangeShuffleActiveAsync gagal: {e}"))?
                    .join()
                    .map_err(|e| format!("TryChangeShuffleActiveAsync join gagal: {e}"))?
            }
            MediaAction::RepeatCycle => {
                let cur_repeat = session
                    .GetPlaybackInfo()
                    .ok()
                    .and_then(|p| p.AutoRepeatMode().ok())
                    .and_then(|r| r.Value().ok())
                    .and_then(repeat_mode_to_str);
                let next_mode = str_to_repeat_mode(next_repeat_mode(cur_repeat));
                session
                    .TryChangeAutoRepeatModeAsync(next_mode)
                    .map_err(|e| format!("TryChangeAutoRepeatModeAsync gagal: {e}"))?
                    .join()
                    .map_err(|e| format!("TryChangeAutoRepeatModeAsync join gagal: {e}"))?
            }
        };

        if ok {
            Ok(())
        } else {
            Err(format!("perintah media {:?} ditolak sesi", action))
        }
    }

    // [Diubah oleh Gemini - 2026-11-29] Implementasi v2 seek() via TryChangePlaybackPositionAsync (satuan 100 ns).
    pub(super) fn seek_impl(position_ms: u64) -> crate::Result<()> {
        let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
            .map_err(|e| format!("GSMTC RequestAsync gagal: {e}"))?
            .join()
            .map_err(|e| format!("GSMTC manager gagal: {e}"))?;

        let Some(session) = pick_best_session(&manager) else {
            return Err("tidak ada sesi media aktif".into());
        };

        let start_ticks = session
            .GetTimelineProperties()
            .ok()
            .and_then(|tl| tl.StartTime().ok())
            .map(|t| t.Duration.max(0))
            .unwrap_or(0);
        let target_ticks = start_ticks.saturating_add(ms_to_100ns_ticks(position_ms));

        let ok = session
            .TryChangePlaybackPositionAsync(target_ticks)
            .map_err(|e| format!("TryChangePlaybackPositionAsync gagal: {e}"))?
            .join()
            .map_err(|e| format!("TryChangePlaybackPositionAsync join gagal: {e}"))?;

        if ok {
            Ok(())
        } else {
            Err(format!("perintah seek ke {position_ms}ms ditolak sesi"))
        }
    }

    fn read_or_cached_thumbnail(
        source_app_id: &str,
        title: &str,
        media_props: Option<
            &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties,
        >,
    ) -> ThumbEntry {
        let key = (source_app_id.to_string(), title.to_string());
        if let Ok(guard) = thumb_cache().lock() {
            if let Some(cached) = guard.get(&key) {
                if cached.0.is_some() {
                    return cached.clone();
                }
            }
        }

        let Some(props) = media_props else {
            return (None, None);
        };
        let Ok(thumb_ref) = props.Thumbnail() else {
            return (None, None);
        };

        let entry = read_thumbnail_stream(&thumb_ref).unwrap_or((None, None));
        if entry.0.is_some() {
            if let Ok(mut guard) = thumb_cache().lock() {
                if guard.len() >= MAX_THUMB_CACHE {
                    guard.clear();
                }
                guard.insert(key, entry.clone());
            }
        }
        entry
    }

    fn read_thumbnail_stream(thumb_ref: &IRandomAccessStreamReference) -> Option<ThumbEntry> {
        let stream = thumb_ref.OpenReadAsync().ok()?.join().ok()?;
        let size = stream.Size().ok()? as usize;
        if size == 0 || size > MAX_THUMB_BYTES {
            return None;
        }
        let content_type = stream
            .ContentType()
            .map(|s| s.to_string())
            .unwrap_or_default();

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

        let mime = detect_mime(&bytes, &content_type);
        let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
        let data_url = format!("data:{mime};base64,{b64}");
        let accent = extract_accent_color(&bytes);
        Some((Some(data_url), accent))
    }

    struct EnumContext {
        preferred_exe: Option<&'static str>,
        preferred_titles: Vec<String>,
        other_browser_titles: Vec<String>,
        pid_exe_cache: HashMap<u32, String>,
    }

    fn expected_browser_exe(lower_aumid: &str) -> Option<&'static str> {
        if lower_aumid.contains("chrome") {
            Some("chrome.exe")
        } else if lower_aumid.contains("msedge") || lower_aumid.contains("microsoftedge") {
            Some("msedge.exe")
        } else if lower_aumid.contains("firefox")
            || lower_aumid.contains("mozilla")
            || lower_aumid.contains("308046b0af4a39cb")
            || lower_aumid.contains("e7cf176e110c211b")
        {
            Some("firefox.exe")
        } else if lower_aumid.contains("brave") {
            Some("brave.exe")
        } else if lower_aumid.contains("opera") {
            Some("opera.exe")
        } else if lower_aumid.contains("vivaldi") {
            Some("vivaldi.exe")
        } else {
            None
        }
    }

    fn is_browser_exe(exe_lower: &str) -> bool {
        matches!(
            exe_lower,
            "chrome.exe"
                | "msedge.exe"
                | "firefox.exe"
                | "brave.exe"
                | "opera.exe"
                | "vivaldi.exe"
                | "waterfox.exe"
                | "librewolf.exe"
                | "arc.exe"
                | "zen.exe"
                | "chromium.exe"
        )
    }

    fn exe_name_for_pid(pid: u32) -> Option<String> {
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut buf = vec![0u16; 512];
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
            let full = String::from_utf16_lossy(&buf[..size as usize]);
            full.rsplit(['\\', '/'])
                .next()
                .map(|s| s.to_ascii_lowercase())
        }
    }

    unsafe extern "system" fn enum_windows_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam.0 as *mut EnumContext);
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return BOOL(1);
        }

        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return BOOL(1);
        }

        let exe_lower = ctx
            .pid_exe_cache
            .entry(pid)
            .or_insert_with(|| exe_name_for_pid(pid).unwrap_or_default())
            .clone();

        if !is_browser_exe(&exe_lower) {
            return BOOL(1);
        }

        let mut buf = vec![0u16; (len as usize) + 1];
        let copied = GetWindowTextW(hwnd, &mut buf);
        if copied <= 0 {
            return BOOL(1);
        }
        let text = String::from_utf16_lossy(&buf[..copied as usize]);
        if !text.trim().is_empty() {
            if ctx.preferred_exe == Some(exe_lower.as_str()) {
                ctx.preferred_titles.push(text);
            } else {
                ctx.other_browser_titles.push(text);
            }
        }

        BOOL(1)
    }

    fn browser_window_titles(lower_aumid: &str) -> Vec<String> {
        let mut ctx = EnumContext {
            preferred_exe: expected_browser_exe(lower_aumid),
            preferred_titles: Vec::new(),
            other_browser_titles: Vec::new(),
            pid_exe_cache: HashMap::new(),
        };
        unsafe {
            let _ = EnumWindows(
                Some(enum_windows_proc),
                LPARAM(&mut ctx as *mut EnumContext as isize),
            );
        }
        if !ctx.preferred_titles.is_empty() {
            ctx.preferred_titles
        } else {
            ctx.other_browser_titles
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};
    use std::io::Cursor;

    #[test]
    fn classify_spotify_exe() {
        assert_eq!(
            classify("Spotify.exe", &[], "Blinding Lights"),
            SourceKind::Spotify
        );
    }

    #[test]
    fn classify_spotify_store_aumid() {
        assert_eq!(
            classify("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", &[], "Track"),
            SourceKind::Spotify
        );
    }

    #[test]
    fn classify_media_player_zune_music() {
        assert_eq!(
            classify(
                "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic",
                &[],
                "Song"
            ),
            SourceKind::MediaPlayer
        );
    }

    #[test]
    fn classify_media_player_zune_video() {
        assert_eq!(
            classify(
                "Microsoft.ZuneVideo_8wekyb3d8bbwe!Microsoft.ZuneVideo",
                &[],
                "Clip"
            ),
            SourceKind::MediaPlayer
        );
    }

    #[test]
    fn classify_media_player_modern() {
        assert_eq!(
            classify("Microsoft.Media.Player_8wekyb3d8bbwe!App", &[], "Audio"),
            SourceKind::MediaPlayer
        );
    }

    #[test]
    fn classify_youtube_music_pwa_aumid() {
        assert_eq!(
            classify("MSEdge.YouTube Music", &[], "Lo-Fi"),
            SourceKind::YoutubeMusic
        );
        assert_eq!(
            classify("Chrome._crx_cinhimbnkkaeohfgghhklpknlkffjgod", &[], "Lo-Fi"),
            SourceKind::YoutubeMusic
        );
    }

    #[test]
    fn classify_youtube_music_from_chrome_window() {
        let wins = vec![
            "GitHub - Google Chrome".to_string(),
            "Nadin Amizah - Bertaut - YouTube Music - Google Chrome".to_string(),
        ];
        assert_eq!(
            classify("chrome.exe", &wins, "Bertaut"),
            SourceKind::YoutubeMusic
        );
    }

    #[test]
    fn classify_youtube_from_edge_window_with_zwsp() {
        let wins =
            vec!["Rust Async Deep Dive - YouTube - Personal - Microsoft\u{200b} Edge".to_string()];
        assert_eq!(
            classify("msedge.exe", &wins, "Rust Async Deep Dive"),
            SourceKind::Youtube
        );
    }

    #[test]
    fn classify_disambiguates_yt_and_yt_music_by_track_title() {
        let wins = vec![
            "Podcast Episode 12 - YouTube - Google Chrome".to_string(),
            "Lagu Malam - YouTube Music - Google Chrome".to_string(),
        ];
        assert_eq!(
            classify("chrome.exe", &wins, "Podcast Episode 12"),
            SourceKind::Youtube
        );
        assert_eq!(
            classify("chrome.exe", &wins, "Lagu Malam"),
            SourceKind::YoutubeMusic
        );
    }

    #[test]
    fn classify_firefox_youtube_and_generic_browser() {
        let yt_wins = vec!["Tutorial Tauri 2 - YouTube — Mozilla Firefox".to_string()];
        assert_eq!(
            classify("308046B0AF4A39CB", &yt_wins, "Tutorial Tauri 2"),
            SourceKind::Youtube
        );

        let generic_wins = vec!["SoundCloud — Mozilla Firefox".to_string()];
        assert_eq!(
            classify("firefox.exe", &generic_wins, "Beat"),
            SourceKind::Browser
        );
    }

    #[test]
    fn classify_brave_and_opera_generic_browser() {
        assert_eq!(
            classify("brave.exe", &["Twitch - Brave".to_string()], "Live"),
            SourceKind::Browser
        );
        assert_eq!(
            classify("opera.exe", &["Bandcamp - Opera".to_string()], "Album"),
            SourceKind::Browser
        );
    }

    #[test]
    fn classify_other_apps() {
        assert_eq!(classify("vlc.exe", &[], "Movie"), SourceKind::Other);
        assert_eq!(classify("foobar2000.exe", &[], "FLAC"), SourceKind::Other);
        assert_eq!(source_display_name(SourceKind::Other, "vlc.exe"), "vlc");
    }

    #[test]
    fn accent_color_prefers_saturated_color() {
        // Buat PNG 32x32: separuh abu-abu netral, separuh hijau Spotify (#1DB954)
        let img = ImageBuffer::from_fn(32, 32, |x, _| {
            if x < 16 {
                Rgba([30u8, 30, 30, 255])
            } else {
                Rgba([0x1Du8, 0xB9, 0x54, 255])
            }
        });
        let mut buf = Cursor::new(Vec::new());
        img.write_to(&mut buf, image::ImageFormat::Png).unwrap();
        let hex = extract_accent_color(buf.get_ref()).expect("accent color");
        assert_eq!(hex.len(), 7);
        assert!(hex.starts_with('#'));
        let r = u8::from_str_radix(&hex[1..3], 16).unwrap();
        let g = u8::from_str_radix(&hex[3..5], 16).unwrap();
        let b = u8::from_str_radix(&hex[5..7], 16).unwrap();
        // Warna hijau Spotify (#1DB954) mendominasi di atas area abu-abu (toleransi kecil dari filter resize)
        assert!(r.abs_diff(0x1D) <= 4, "r={r}, hex={hex}");
        assert!(g.abs_diff(0xB9) <= 4, "g={g}, hex={hex}");
        assert!(b.abs_diff(0x54) <= 4, "b={b}, hex={hex}");
    }

    // [Diubah oleh Gemini - 2026-11-29] Unit test v2: siklus repeat, serde MediaAction & MediaState camelCase, konversi seek 100 ns.
    #[test]
    fn repeat_cycle_follows_none_list_track_none() {
        assert_eq!(next_repeat_mode(Some("none")), "list");
        assert_eq!(next_repeat_mode(Some("list")), "track");
        assert_eq!(next_repeat_mode(Some("track")), "none");
        assert_eq!(next_repeat_mode(None), "list");
        assert_eq!(next_repeat_mode(Some("unknown")), "list");

        // Verifikasi satu putaran penuh kembali ke "none"
        let s1 = next_repeat_mode(Some("none"));
        let s2 = next_repeat_mode(Some(s1));
        let s3 = next_repeat_mode(Some(s2));
        assert_eq!((s1, s2, s3), ("list", "track", "none"));
    }

    #[test]
    fn media_action_v2_serde_snake_case() {
        assert_eq!(
            serde_json::to_string(&MediaAction::ShuffleToggle).unwrap(),
            "\"shuffle_toggle\""
        );
        assert_eq!(
            serde_json::to_string(&MediaAction::RepeatCycle).unwrap(),
            "\"repeat_cycle\""
        );
        assert_eq!(
            serde_json::from_str::<MediaAction>("\"shuffle_toggle\"").unwrap(),
            MediaAction::ShuffleToggle
        );
        assert_eq!(
            serde_json::from_str::<MediaAction>("\"repeat_cycle\"").unwrap(),
            MediaAction::RepeatCycle
        );
    }

    #[test]
    fn media_state_v2_serde_camel_case() {
        let state = MediaState {
            source_app_id: "Spotify.exe".to_string(),
            source_kind: SourceKind::Spotify,
            source_name: "Spotify".to_string(),
            title: "Track".to_string(),
            artist: "Artist".to_string(),
            album: "Album".to_string(),
            thumbnail: None,
            status: "playing".to_string(),
            position_ms: Some(12_000),
            duration_ms: Some(180_000),
            updated_at: 1_795_726_018_000,
            can_prev: true,
            can_next: true,
            can_play_pause: true,
            accent_color: Some("#1DB954".to_string()),
            shuffle: Some(true),
            repeat: Some("list".to_string()),
            can_seek: true,
            can_shuffle: true,
            can_repeat: true,
        };
        let v = serde_json::to_value(&state).unwrap();
        assert_eq!(v["shuffle"], serde_json::json!(true));
        assert_eq!(v["repeat"], serde_json::json!("list"));
        assert_eq!(v["canSeek"], serde_json::json!(true));
        assert_eq!(v["canShuffle"], serde_json::json!(true));
        assert_eq!(v["canRepeat"], serde_json::json!(true));
    }

    #[test]
    fn ms_to_100ns_ticks_converts_and_saturates() {
        assert_eq!(ms_to_100ns_ticks(0), 0);
        assert_eq!(ms_to_100ns_ticks(1), 10_000);
        assert_eq!(ms_to_100ns_ticks(61_000), 610_000_000);
        assert_eq!(ms_to_100ns_ticks(u64::MAX), i64::MAX);
    }
}
