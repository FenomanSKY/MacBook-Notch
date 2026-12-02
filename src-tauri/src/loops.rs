// [Diubah oleh Gemini - 2026-11-28] Loop event latar belakang (media, audio, system, weather, tokens, fullscreen+monitor) sesuai jadwal CONTRACT.md.
// [Diubah oleh Gemini - 2026-11-29] Tambah pencocokan AUMID Firefox pada matches_media_source dan dukungan perintah v2.
// [Diubah oleh Gemini - 2026-11-29] Optimasi v4.1: beri nama semua thread loop, gunakan MediaMonitor/AudioMonitor, tunda IPC/polling intensif saat pulau tertutup (idle) dengan bangun instan via loop_wake.
use crate::state::{
    AppState, IslandShape, EVENT_AUDIO, EVENT_MEDIA, EVENT_SYSTEM, EVENT_TOKENS, EVENT_WEATHER,
};
use crate::system::SystemMonitor;
use crate::weather::WeatherService;
use crate::window_win::{
    apply_island_region, is_fullscreen_app_active, position_island, primary_monitor_metrics,
    reconcile_visibility,
};
use glass_sensors::{AudioSession, MediaState, SourceKind, TokenReport, TokenTracker};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

pub fn start_all(app: AppHandle) {
    spawn_network_loop(app.clone());
    spawn_notification_loop(app.clone());
    spawn_media_loop(app.clone());
    #[cfg(windows)]
    crate::beat_loop::spawn(app.clone());
    spawn_audio_loop(app.clone());
    spawn_system_loop(app.clone());
    spawn_weather_loop(app.clone());
    spawn_tokens_loop(app.clone());
    #[cfg(windows)]
    crate::window_win::spawn_drag_zone_loop(app.clone());
    #[cfg(windows)]
    crate::drop_target::spawn_initial_registration(app.clone());
    spawn_fullscreen_and_monitor_loop(app);
}

// [Diubah oleh Gemini - 2026-11-29] Loop jaringan v4.1: sampel awal saat start, aktif 1 dtk saat panel terbuka, hemat CPU saat idle tertutup.
fn spawn_network_loop(app: AppHandle) {
    let _ = std::thread::Builder::new()
        .name("glass-network-loop".to_string())
        .spawn(move || {
            let state = app.state::<AppState>();
            let mut monitor: Option<glass_sensors::NetworkMonitor> = None;
            let mut wake_seq = 0u64;
            let mut emitted_initial = false;
            let mut last_show_ssid = state.settings.read().ok().is_none_or(|s| s.network.show_ssid);
            loop {
                let (enabled, show_ssid) = state
                    .settings
                    .read()
                    .map(|s| (s.network.enabled, s.network.show_ssid))
                    .unwrap_or((false, true));
                if !enabled {
                    // Baseline baru saat diaktifkan lagi.
                    monitor = None;
                    emitted_initial = false;
                    state.wait_loop(&mut wake_seq, Duration::from_secs(60));
                    continue;
                }

                let open = state.is_panel_open();
                let show_ssid_changed = show_ssid != last_show_ssid;
                last_show_ssid = show_ssid;

                if open || !emitted_initial || show_ssid_changed {
                    let sensor = monitor.get_or_insert_with(glass_sensors::NetworkMonitor::new);
                    if let Ok(mut stats) = sensor.sample() {
                        if !show_ssid {
                            stats.ssid = None;
                        }
                        let _ = app.emit("network://stats", &stats);
                        emitted_initial = true;
                    }
                }

                if open {
                    state.wait_loop(&mut wake_seq, Duration::from_secs(1));
                } else {
                    // Hentikan worker glass-network saat pulau tertutup (idle) agar 0 wakeup per detik.
                    monitor = None;
                    state.wait_loop(&mut wake_seq, Duration::from_secs(30));
                }
            }
        });
}

fn filter_notification(
    settings: &crate::settings::NotificationsSettings,
    item: &mut glass_sensors::NotificationItem,
) -> bool {
    let name = item.app_name.trim().to_lowercase();
    if !settings.enabled
        || settings
            .muted_apps
            .iter()
            .any(|app| app.trim().to_lowercase() == name)
    {
        return false;
    }
    if !settings.show_body {
        item.body.clear();
    }
    true
}

fn spawn_notification_loop(app: AppHandle) {
    let _ = std::thread::Builder::new()
        .name("glass-notify-loop".to_string())
        .spawn(move || {
            let state = app.state::<AppState>();
            let mut watcher = None;
            let mut wake_seq = 0u64;
            #[cfg(windows)]
            let banners = app.try_state::<crate::banner_policy::BannerPolicy>();
            #[cfg(windows)]
            let mut scanned_at = None;
            #[cfg(windows)]
            let mut banner_error = false;
            loop {
                let started = std::time::Instant::now();
                let enabled = state
                    .settings
                    .read()
                    .is_ok_and(|s| s.notifications.enabled);
                if enabled {
                    if watcher.is_none() {
                        if glass_sensors::notify::access().as_deref() == Ok("unsupported") {
                            return;
                        }
                        watcher = Some(glass_sensors::NotificationWatcher::new());
                    }
                    let items = watcher.as_mut().map(|w| w.poll());
                    #[cfg(windows)]
                    if let Some(banners) = &banners {
                        let enabled = watcher.as_ref().is_some_and(|w| w.is_listening())
                            && state.settings.read().is_ok_and(|s| s.notifications.enabled && s.notifications.hide_windows_banners);
                        let scan = scanned_at.is_none_or(|at: std::time::Instant| at.elapsed() >= Duration::from_secs(15));
                        let senders = items.as_ref().and_then(|res| res.as_ref().ok()).into_iter().flatten().filter_map(|item| item.app_id.as_deref());
                        let result = banners.update(enabled, scan, senders);
                        if scan && enabled && result.is_ok() { scanned_at = Some(started); }
                        if let Err(err) = &result {
                            if !banner_error { eprintln!("[notifikasi] gagal menerapkan preferensi banner Windows: {err}"); }
                        }
                        banner_error = result.is_err();
                    }
                    if let Some(Ok(items)) = items {
                        if !items.is_empty() {
                            if let Ok(s) = state.settings.read() {
                                for mut item in items {
                                    if filter_notification(&s.notifications, &mut item) {
                                        let _ = app.emit("notify://new", &item);
                                    }
                                }
                            }
                        }
                    }
                    let wait = Duration::from_millis(1500)
                        .saturating_sub(started.elapsed())
                        .max(Duration::from_millis(100));
                    state.wait_loop(&mut wake_seq, wait);
                } else {
                    #[cfg(windows)]
                    if let Some(banners) = &banners {
                        if let Err(err) = banners.recover() {
                            eprintln!("[notifikasi] gagal memulihkan banner Windows: {err}");
                        }
                    }
                    // Saat aktif kembali, sensor melewatkan backlog dari periode nonaktif.
                    watcher = None;
                    state.wait_loop(&mut wake_seq, Duration::from_secs(60));
                }
            }
        });
}

/// Paksa pembacaan & pancaran segera `media://update` (CONTRACT v2: setelah perintah media).
pub async fn refresh_media_now(app: &AppHandle) {
    let res = tokio::task::spawn_blocking(|| {
        catch_unwind(glass_sensors::media::current)
            .unwrap_or_else(|_| Err("panic pada glass_sensors::media::current".to_string()))
    })
    .await;
    if let Ok(Ok(next)) = res {
        let state = app.state::<AppState>();
        update_media_state(&state, next.clone());
        let _ = app.emit(EVENT_MEDIA, &next);
    }
}

/// Paksa pembacaan & pancaran segera `audio://sessions` (CONTRACT v2: setelah perintah media/volume).
pub async fn refresh_audio_now(app: &AppHandle) {
    let res = tokio::task::spawn_blocking(|| {
        catch_unwind(glass_sensors::audio::sessions)
            .unwrap_or_else(|_| Err("panic pada glass_sensors::audio::sessions".to_string()))
    })
    .await;
    if let Ok(Ok(mut sessions)) = res {
        let state = app.state::<AppState>();
        let current_media = state.media.read().ok().and_then(|g| g.clone());
        for session in &mut sessions {
            session.peak = ((session.peak.clamp(0.0, 1.0) * 1000.0).round()) / 1000.0;
            session.is_media_source = current_media
                .as_ref()
                .is_some_and(|m| matches_media_source(session, m));
        }
        if let Ok(mut guard) = state.audio.write() {
            *guard = sessions.clone();
        }
        let _ = app.emit(EVENT_AUDIO, &sessions);
    }
}

/// Bandingkan perubahan `MediaState` yang memengaruhi tampilan idle (abaikan tick `position_ms`/`updated_at`).
fn media_changed_for_idle(prev: &Option<MediaState>, next: &Option<MediaState>) -> bool {
    match (prev, next) {
        (None, None) => false,
        (Some(a), Some(b)) => {
            a.source_app_id != b.source_app_id
                || a.source_kind != b.source_kind
                || a.source_name != b.source_name
                || a.title != b.title
                || a.artist != b.artist
                || a.album != b.album
                || a.status != b.status
                || a.accent_color != b.accent_color
                || a.thumbnail != b.thumbnail
        }
        _ => true,
    }
}

/// Bandingkan perubahan struktural sesi audio (abaikan fluktuasi mikro `peak` saat pulau tertutup).
fn audio_changed_structurally(prev: &[AudioSession], next: &[AudioSession]) -> bool {
    if prev.len() != next.len() {
        return true;
    }
    prev.iter().zip(next.iter()).any(|(a, b)| {
        a.pid != b.pid
            || a.active != b.active
            || a.muted != b.muted
            || (a.volume - b.volume).abs() > 0.005
            || a.is_media_source != b.is_media_source
            || a.display_name != b.display_name
    })
}

fn update_media_state(state: &AppState, next: Option<MediaState>) {
    let toggled = if let Ok(mut media) = state.media.write() {
        let playing = |value: &Option<MediaState>| value.as_ref().is_some_and(|m| m.status == "playing");
        let toggled = playing(&media) != playing(&next);
        *media = next;
        toggled
    } else {
        false
    };
    if toggled { state.notify_loops(); }
}

fn spawn_media_loop(app: AppHandle) {
    let _ = std::thread::Builder::new()
        .name("glass-media-loop".to_string())
        .spawn(move || {
            let mut monitor = glass_sensors::media::MediaMonitor::default();
            let mut prev: Option<MediaState> = None;
            let mut had_error = false;
            let mut wake_seq = 0u64;
            let mut was_open = false;
            loop {
                let res = catch_unwind(AssertUnwindSafe(|| monitor.sample()))
                    .unwrap_or_else(|_| Err("panic pada MediaMonitor::sample".to_string()));

                let next = match res {
                    Ok(m) => {
                        had_error = false;
                        m
                    }
                    Err(err) => {
                        if !had_error {
                            eprintln!("[media] sensor error: {err}");
                            had_error = true;
                        }
                        None
                    }
                };

                let state = app.state::<AppState>();
                let open = state.is_panel_open();
                let just_opened = open && !was_open;
                was_open = open;

                let playing = next.as_ref().is_some_and(|m| m.status == "playing");
                let should_emit = if open {
                    just_opened || prev != next || playing
                } else {
                    media_changed_for_idle(&prev, &next)
                };

                if should_emit {
                    update_media_state(&state, next.clone());
                    let _ = app.emit(EVENT_MEDIA, &next);
                    prev = next;
                } else if prev != next {
                    // Tetap perbarui snapshot backend tanpa memicu IPC ExecuteScript saat idle tertutup.
                    update_media_state(&state, next);
                }

                let delay = if open {
                    Duration::from_secs(1)
                } else {
                    Duration::from_secs(3)
                };
                state.wait_loop(&mut wake_seq, delay);
            }
        });
}

fn spawn_audio_loop(app: AppHandle) {
    let _ = std::thread::Builder::new()
        .name("glass-audio-loop".to_string())
        .spawn(move || {
            let mut monitor: Option<glass_sensors::audio::AudioMonitor> = None;
            let mut prev: Vec<AudioSession> = Vec::new();
            let mut had_error = false;
            let mut wake_seq = 0u64;
            let mut was_open = false;
            let mut sampled_initial = false;
            loop {
                let state = app.state::<AppState>();
                let open = state.is_panel_open();
                let just_opened = open && !was_open;
                was_open = open;

                // Saat pulau tertutup (idle), UI tidak merender sesi audio maupun peak bar;
                // lepas proxy COM WASAPI setelah snapshot awal agar thread COM/RPC diam 0%.
                if !open && sampled_initial {
                    monitor = None;
                    state.wait_loop(&mut wake_seq, Duration::from_secs(60));
                    continue;
                }

                let sensor = monitor.get_or_insert_with(glass_sensors::audio::AudioMonitor::default);
                let res = catch_unwind(AssertUnwindSafe(|| sensor.sample()))
                    .unwrap_or_else(|_| Err("panic pada AudioMonitor::sample".to_string()));
                let mut sessions = match res {
                    Ok(list) => {
                        had_error = false;
                        sampled_initial = true;
                        list
                    }
                    Err(err) => {
                        if !had_error {
                            eprintln!("[audio] sensor error: {err}");
                            had_error = true;
                        }
                        Vec::new()
                    }
                };

                let current_media = state.media.read().ok().and_then(|g| g.clone());
                for session in &mut sessions {
                    // Redam fluktuasi float mikro agar event tidak spam saat hening.
                    session.peak = ((session.peak.clamp(0.0, 1.0) * 1000.0).round()) / 1000.0;
                    session.is_media_source = current_media
                        .as_ref()
                        .is_some_and(|m| matches_media_source(session, m));
                }

                let has_active = sessions.iter().any(|s| s.active || s.peak > 0.005);
                let should_emit = if open {
                    just_opened || sessions != prev
                } else {
                    audio_changed_structurally(&prev, &sessions)
                };

                if should_emit {
                    if let Ok(mut guard) = state.audio.write() {
                        *guard = sessions.clone();
                    }
                    let _ = app.emit(EVENT_AUDIO, &sessions);
                    prev = sessions;
                }

                if open {
                    let delay = if has_active {
                        Duration::from_millis(250)
                    } else {
                        Duration::from_secs(2)
                    };
                    state.wait_loop(&mut wake_seq, delay);
                } else {
                    monitor = None;
                    state.wait_loop(&mut wake_seq, Duration::from_secs(60));
                }
            }
        });
}

fn spawn_system_loop(app: AppHandle) {
    let _ = std::thread::Builder::new()
        .name("glass-system-stats".to_string())
        .spawn(move || {
            let mut monitor = SystemMonitor::new();
            let mut wake_seq = 0u64;
            let mut last_charging: Option<bool> = None;
            let mut last_full_sample: Option<std::time::Instant> = None;
            // Jeda singkat agar pembacaan CPU pertama sudah mempunyai delta nyata.
            std::thread::sleep(Duration::from_millis(250));
            loop {
                let state = app.state::<AppState>();
                let open = state.is_panel_open();
                let charging_now = SystemMonitor::battery_charging_now();
                let charging_changed = last_charging.is_some() && charging_now != last_charging;
                let need_full = open
                    || charging_changed
                    || last_full_sample
                        .is_none_or(|t| t.elapsed() >= Duration::from_secs(2));

                if need_full {
                    // PDH GPU hanya diinisialisasi & dibaca saat panel terbuka (hemat ~1 dtk startup & CPU idle).
                    let stats = monitor.sample_with_gpu(open, Duration::ZERO);
                    last_charging = stats.charging;
                    last_full_sample = Some(std::time::Instant::now());
                    if let Ok(mut guard) = state.system.write() {
                        *guard = Some(stats.clone());
                    }
                    let _ = app.emit(EVENT_SYSTEM, &stats);
                }

                state.wait_loop(&mut wake_seq, Duration::from_secs(1));
            }
        });
}

fn spawn_weather_loop(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let (config_dir, notify) = {
            let state = app.state::<AppState>();
            (state.config_dir.clone(), state.weather_notify.clone())
        };
        let mut service = WeatherService::new(config_dir);

        // Muat cache cuaca terakhir agar UI langsung terisi saat startup (termasuk saat offline).
        if let Some(cached) = service.load_weather_cache() {
            let state = app.state::<AppState>();
            if let Ok(mut guard) = state.weather.write() {
                *guard = Some(cached.clone());
            }
            let _ = app.emit(EVENT_WEATHER, &Some(cached));
        }

        let mut emitted_initial_none = false;
        loop {
            let weather_cfg = {
                let state = app.state::<AppState>();
                state
                    .settings
                    .read()
                    .map(|s| s.weather.clone())
                    .unwrap_or_default()
            };

            match service.fetch(&weather_cfg).await {
                Ok(fresh) => {
                    let state = app.state::<AppState>();
                    let changed = {
                        let mut guard = state.weather.write().ok();
                        let diff = guard.as_ref().is_none_or(|g| g.as_ref() != Some(&fresh));
                        if let Some(ref mut g) = guard {
                            **g = Some(fresh.clone());
                        }
                        diff
                    };
                    if changed {
                        let _ = app.emit(EVENT_WEATHER, &Some(fresh));
                    }
                    emitted_initial_none = true;
                }
                Err(err) => {
                    eprintln!("[weather] gagal memperbarui cuaca: {err}");
                    let state = app.state::<AppState>();
                    let has_cache = state.weather.read().ok().is_some_and(|g| g.is_some());
                    if !has_cache && !emitted_initial_none {
                        let _ = app.emit(EVENT_WEATHER, &Option::<crate::weather::Weather>::None);
                        emitted_initial_none = true;
                    }
                }
            }

            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(15 * 60)) => {}
                _ = notify.notified() => {}
            }
        }
    });
}

fn spawn_tokens_loop(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let notify = {
            let state = app.state::<AppState>();
            state.tokens_notify.clone()
        };
        let tracker = Arc::new(Mutex::new(TokenTracker::new()));
        let mut last_emitted: Option<TokenReport> = None;
        let mut had_error = false;

        loop {
            let (enabled, token_cfg) = {
                let state = app.state::<AppState>();
                let res = match state.settings.read() {
                    Ok(s) => (s.tokens.enabled, s.to_token_config()),
                    Err(_) => (true, Default::default()),
                };
                res
            };

            if !enabled {
                if last_emitted.is_some() {
                    let state = app.state::<AppState>();
                    if let Ok(mut guard) = state.tokens.write() {
                        *guard = None;
                    }
                    let _ = app.emit(EVENT_TOKENS, &Option::<TokenReport>::None);
                    last_emitted = None;
                }
            } else {
                let tracker_ref = tracker.clone();
                let res = tokio::task::spawn_blocking(move || {
                    catch_unwind(AssertUnwindSafe(move || {
                        let mut guard = tracker_ref
                            .lock()
                            .map_err(|_| "lock TokenTracker terganggu".to_string())?;
                        guard.refresh(&token_cfg)
                    }))
                    .unwrap_or_else(|_| {
                        Err("panic pada glass_sensors::TokenTracker::refresh".to_string())
                    })
                })
                .await;

                match res {
                    Ok(Ok(report)) => {
                        had_error = false;
                        let changed = last_emitted
                            .as_ref()
                            .is_none_or(|prev| !tokens_meaningfully_equal(prev, &report));
                        let state = app.state::<AppState>();
                        if let Ok(mut guard) = state.tokens.write() {
                            *guard = Some(report.clone());
                        }
                        if changed {
                            let _ = app.emit(EVENT_TOKENS, &Some(report.clone()));
                            last_emitted = Some(report);
                        }
                    }
                    Ok(Err(err)) => {
                        if !had_error {
                            eprintln!("[tokens] sensor error: {err}");
                            had_error = true;
                        }
                        if last_emitted.is_some() {
                            let state = app.state::<AppState>();
                            if let Ok(mut guard) = state.tokens.write() {
                                *guard = None;
                            }
                            let _ = app.emit(EVENT_TOKENS, &Option::<TokenReport>::None);
                            last_emitted = None;
                        }
                    }
                    Err(err) => {
                        if !had_error {
                            eprintln!("[tokens] join error: {err}");
                            had_error = true;
                        }
                    }
                }
            }

            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(60)) => {}
                _ = notify.notified() => {}
            }
        }
    });
}

fn spawn_fullscreen_and_monitor_loop(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut last_metrics = None;
        loop {
            tokio::time::sleep(Duration::from_secs(2)).await;

            // Cek perubahan monitor utama / resolusi / DPI.
            if let Some(window) = app.get_webview_window("main") {
                if let Ok(metrics) = primary_monitor_metrics(&window) {
                    if last_metrics.is_some_and(|prev| prev != metrics) {
                        let _ = position_island(&window);
                        let state = app.state::<AppState>();
                        let shape = state
                            .last_shape
                            .read()
                            .map(|g| *g)
                            .unwrap_or_else(|_| IslandShape::default_idle());
                        let _ = apply_island_region(&window, &state, shape, true);
                    }
                    last_metrics = Some(metrics);
                }
            }

            // Cek aplikasi layar penuh via SHQueryUserNotificationState (non-blocking, tidak perlu spawn_blocking).
            let fs_active = is_fullscreen_app_active();
            let state = app.state::<AppState>();
            if state.fullscreen_hidden.swap(fs_active, Ordering::Relaxed) != fs_active {
                state.notify_loops();
            }
            reconcile_visibility(&app, &state);
        }
    });
}

fn tokens_meaningfully_equal(a: &TokenReport, b: &TokenReport) -> bool {
    a.date == b.date
        && a.claude == b.claude
        && a.codex == b.codex
        && a.burn_per_hour == b.burn_per_hour
        && a.projected_end_of_day == b.projected_end_of_day
}

/// Cocokkan sesi audio WASAPI terhadap `MediaState` GSMTC (berdasarkan nama proses, AUMID, dan SourceKind).
pub fn matches_media_source(session: &AudioSession, media: &MediaState) -> bool {
    let proc_lower = session.process_name.trim().to_ascii_lowercase();
    let proc_stem = proc_lower.strip_suffix(".exe").unwrap_or(&proc_lower);
    let aumid = media.source_app_id.trim().to_ascii_lowercase();

    if proc_stem.is_empty() {
        return false;
    }

    // 1. Kecocokan langsung antara nama proses dan AUMID (mis. "spotify.exe" vs "Spotify.exe" / "SpotifyAB.SpotifyMusic_...")
    if !aumid.is_empty() && (aumid == proc_lower || aumid == proc_stem || aumid.contains(proc_stem))
    {
        return true;
    }

    // 2. Kecocokan alias khusus per jenis sumber
    match media.source_kind {
        SourceKind::Spotify => {
            if proc_stem == "spotify" {
                return true;
            }
        }
        SourceKind::MediaPlayer => {
            if matches!(
                proc_stem,
                "microsoft.media.player" | "music.ui" | "video.ui" | "wmplayer" | "zunemusic"
            ) || proc_stem.contains("media.player")
            {
                return true;
            }
        }
        SourceKind::YoutubeMusic | SourceKind::Youtube | SourceKind::Browser => {
            for browser in [
                "chrome", "msedge", "firefox", "brave", "opera", "vivaldi", "arc", "zen",
            ] {
                if aumid.contains(browser) && proc_stem.contains(browser) {
                    return true;
                }
            }
            // PWA YouTube Music berbasis Edge/Chrome sering memakai prefix "msedge._crx_" atau "chrome._crx_"
            if aumid.contains("edge") && proc_stem == "msedge" {
                return true;
            }
            if aumid.contains("chrome") && proc_stem == "chrome" {
                return true;
            }
            if (aumid.contains("mozilla")
                || aumid.contains("308046b0af4a39cb")
                || aumid.contains("e7cf176e110c211b"))
                && proc_stem == "firefox"
            {
                return true;
            }
        }
        SourceKind::Other => {}
    }

    // 3. Fallback berdasarkan nama tampilan
    let src_name = media.source_name.trim().to_ascii_lowercase();
    let disp_name = session.display_name.trim().to_ascii_lowercase();
    !src_name.is_empty() && src_name == disp_name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notifications_respect_mute_privacy_and_enabled() {
        let mut s = crate::settings::NotificationsSettings {
            show_body: false,
            ..Default::default()
        };
        let mut item = glass_sensors::NotificationItem {
            id: "1".into(),
            app_name: "Contoh".into(),
            app_id: None,
            title: "Judul".into(),
            body: "Privat".into(),
            app_icon: None,
            time: 1,
        };
        assert!(filter_notification(&s, &mut item));
        assert_eq!(item.title, "Judul");
        assert!(item.body.is_empty());
        s.muted_apps.push(" CONTOH ".into());
        assert!(!filter_notification(&s, &mut item));
        s.muted_apps.clear();
        s.enabled = false;
        assert!(!filter_notification(&s, &mut item));
    }

    fn sample_media(aumid: &str, kind: SourceKind, name: &str) -> MediaState {
        MediaState {
            source_app_id: aumid.to_string(),
            source_kind: kind,
            source_name: name.to_string(),
            title: "Song".to_string(),
            artist: "Artist".to_string(),
            album: String::new(),
            thumbnail: None,
            status: "playing".to_string(),
            position_ms: Some(1000),
            duration_ms: Some(60000),
            updated_at: 1000,
            can_prev: true,
            can_next: true,
            can_play_pause: true,
            accent_color: None,
            shuffle: None,
            repeat: None,
            can_seek: false,
            can_shuffle: false,
            can_repeat: false,
        }
    }

    fn sample_audio(proc_name: &str, disp: &str) -> AudioSession {
        AudioSession {
            pid: 42,
            process_name: proc_name.to_string(),
            display_name: disp.to_string(),
            peak: 0.5,
            active: true,
            is_media_source: false,
            icon: None,
            volume: 1.0,
            muted: false,
        }
    }

    #[test]
    fn matches_spotify_store_and_desktop() {
        let media = sample_media(
            "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify",
            SourceKind::Spotify,
            "Spotify",
        );
        assert!(matches_media_source(
            &sample_audio("Spotify.exe", "Spotify"),
            &media
        ));
        assert!(!matches_media_source(
            &sample_audio("Discord.exe", "Discord"),
            &media
        ));
    }

    #[test]
    fn matches_youtube_in_edge_and_chrome() {
        let yt_edge = sample_media("MSEdge", SourceKind::Youtube, "YouTube");
        assert!(matches_media_source(
            &sample_audio("msedge.exe", "Microsoft Edge"),
            &yt_edge
        ));
        assert!(!matches_media_source(
            &sample_audio("chrome.exe", "Google Chrome"),
            &yt_edge
        ));

        let ytm_chrome = sample_media(
            "Chrome._crx_cinhimbnkkaeohfgghhklpknlkffjgod",
            SourceKind::YoutubeMusic,
            "YouTube Music",
        );
        assert!(matches_media_source(
            &sample_audio("chrome.exe", "Google Chrome"),
            &ytm_chrome
        ));
    }

    #[test]
    fn matches_windows_media_player() {
        let mp = sample_media(
            "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic",
            SourceKind::MediaPlayer,
            "Media Player",
        );
        assert!(matches_media_source(
            &sample_audio("Microsoft.Media.Player.exe", "Media Player"),
            &mp
        ));
    }

    #[test]
    fn matches_firefox_aumid() {
        let ff = sample_media("308046B0AF4A39CB", SourceKind::Youtube, "YouTube");
        assert!(matches_media_source(
            &sample_audio("firefox.exe", "Firefox"),
            &ff
        ));
        assert!(!matches_media_source(
            &sample_audio("chrome.exe", "Google Chrome"),
            &ff
        ));
    }
}
