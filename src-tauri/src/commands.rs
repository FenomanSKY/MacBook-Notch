// [Diubah oleh Gemini - 2026-11-28] Semua Tauri command sesuai CONTRACT.md.
// [Diubah oleh Gemini - 2026-11-29] Tambah command v2 media_seek & set_app_volume, dukungan MediaAction v2, emit segera media://update + audio://sessions, serta normalisasi Settings v3 (clamp surfaceOpacity).
use crate::settings::{save_settings, Settings};
use crate::state::{AppState, IslandAnchor, IslandShape, Snapshot, StatusRegions, EVENT_SETTINGS};
use crate::window_win::{
    apply_acrylic_setting, apply_island_region, open_https_url, reconcile_visibility,
};
use glass_sensors::MediaAction;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use tauri_plugin_autostart::ManagerExt;

fn validate_seek_ms(position_ms: f64) -> Result<u64, String> {
    if !position_ms.is_finite() || position_ms < 0.0 {
        return Err("positionMs harus berupa angka non-negatif".to_string());
    }
    Ok(position_ms.round() as u64)
}

fn validate_volume(volume: f32) -> Result<f32, String> {
    if !volume.is_finite() {
        return Err("volume harus berupa angka valid (0..1)".to_string());
    }
    Ok(volume.clamp(0.0, 1.0))
}

// [Diubah oleh Gemini - 2026-11-29]
#[tauri::command]
pub async fn notify_access(app: AppHandle) -> Result<String, String> {
    // Permintaan izin pertama dari WinRT dapat memerlukan thread UI.
    let (send, recv) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        let _ = send.send(glass_sensors::notify::access());
    })
    .map_err(|e| e.to_string())?;
    recv.await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn get_snapshot(state: State<'_, AppState>) -> Snapshot {
    state.snapshot()
}

#[tauri::command]
pub async fn media_control(app: AppHandle, action: MediaAction) -> Result<(), String> {
    tokio::task::spawn_blocking(move || glass_sensors::media::control(action))
        .await
        .map_err(|e| format!("gagal menjalankan kontrol media: {e}"))??;
    crate::loops::refresh_media_now(&app).await;
    crate::loops::refresh_audio_now(&app).await;
    Ok(())
}

#[tauri::command]
pub async fn media_seek(app: AppHandle, position_ms: f64) -> Result<(), String> {
    let target_ms = validate_seek_ms(position_ms)?;
    tokio::task::spawn_blocking(move || glass_sensors::media::seek(target_ms))
        .await
        .map_err(|e| format!("gagal menjalankan seek media: {e}"))??;
    crate::loops::refresh_media_now(&app).await;
    crate::loops::refresh_audio_now(&app).await;
    Ok(())
}

#[tauri::command]
pub async fn set_app_volume(
    app: AppHandle,
    pid: u32,
    volume: f32,
    muted: bool,
) -> Result<(), String> {
    let clamped = validate_volume(volume)?;
    tokio::task::spawn_blocking(move || glass_sensors::audio::set_volume(pid, clamped, muted))
        .await
        .map_err(|e| format!("gagal mengatur volume aplikasi: {e}"))??;
    crate::loops::refresh_media_now(&app).await;
    crate::loops::refresh_audio_now(&app).await;
    Ok(())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)] // argumen datar = bentuk IPC `island_shape` di CONTRACT
pub fn island_shape(
    window: WebviewWindow,
    state: State<'_, AppState>,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    radius: f64,
    pad: Option<f64>,
    bowl: Option<bool>,
    anchor: Option<IslandAnchor>,
    ring: Option<f64>,
    status: Option<StatusRegions>,
    notch_shoulder: Option<f64>,
) -> Result<(), String> {
    let shape = IslandShape { x, y, w, h, radius, pad, bowl, anchor, ring, status, notch_shoulder };
    apply_island_region(&window, &state, shape, false)
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Settings {
    state.settings.read().map(|g| g.clone()).unwrap_or_default()
}

#[tauri::command]
pub fn set_settings(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    mut settings: Settings,
) -> Result<Settings, String> {
    if !settings.voice.valid() { return Err("hotkeyInvalid".into()); }
    settings.normalize();
    settings.validate()?;

    let prev = {
        let mut guard = state
            .settings
            .write()
            .map_err(|_| "lock settings terganggu".to_string())?;
        let voice = app.state::<crate::voice::Voice>();
        let register = settings.voice != guard.voice || (settings.voice.enabled && !voice.registered());
        if register {
            voice.configure(&settings.voice).map_err(|_| "hotkeyBusy".to_owned())?;
        }
        if let Err(error) = save_settings(&state.config_dir, &settings) {
            if register { let _ = voice.configure(&guard.voice); }
            return Err(error);
        }
        let old = guard.clone();
        *guard = settings.clone();
        old
    };

    if settings.behavior.autostart != prev.behavior.autostart {
        let autolaunch = app.autolaunch();
        let res = if settings.behavior.autostart {
            autolaunch.enable()
        } else {
            autolaunch.disable()
        };
        if let Err(err) = res {
            eprintln!(
                "[autostart] gagal mengubah autostart={}: {err}",
                settings.behavior.autostart
            );
        }
    }

    // [Claude 2026-11-30] Pindahkan jendela saat posisi pulau berubah.
    let position = settings.appearance.position.for_layout(settings.appearance.layout_mode);
    if position != prev.appearance.position.for_layout(prev.appearance.layout_mode) {
        crate::window_win::ISLAND_POSITION.store(position.code(), std::sync::atomic::Ordering::Relaxed);
        let _ = crate::window_win::position_island(&window);
    }

    if settings.appearance.acrylic != prev.appearance.acrylic {
        apply_acrylic_setting(&window, &state, settings.appearance.acrylic);
    }

    if settings.behavior.hide_on_fullscreen != prev.behavior.hide_on_fullscreen {
        reconcile_visibility(&app, &state);
    }

    // [Astra 2026-11-29]
    if settings.guard != prev.guard {
        use tauri::Manager;
        app.state::<crate::guard_watch_native::Monitor>().configure();
    }

    if settings.weather != prev.weather {
        state.weather_notify.notify_one();
    }

    if settings.tokens != prev.tokens {
        state.tokens_notify.notify_one();
    }

    // [Diubah oleh Gemini - 2026-11-29] Bangunkan worker jaringan/notifikasi/beat segera saat pengaturannya berubah.
    // [Diubah oleh Gemini - 2026-12-02] Ikut bangunkan beat_loop saat hide_on_fullscreen berubah.
    if settings.network != prev.network
        || settings.notifications != prev.notifications
        || settings.media.beat_glow != prev.media.beat_glow
        || settings.behavior.hide_on_fullscreen != prev.behavior.hide_on_fullscreen
    {
        state.notify_loops();
    }

    if settings.clipboard.max_items != prev.clipboard.max_items {
        use tauri::Manager;
        let _ = app.state::<crate::clipboard_history::History>().set_limit(settings.clipboard.max_items);
    }

    if settings.appearance.language != prev.appearance.language {
        crate::i18n::apply(&app, &state, settings.appearance.language);
    }
    app.state::<crate::voice::Voice>().on_settings(&app, &prev, &settings);
    if settings.voice.enabled != prev.voice.enabled && settings.appearance.language == prev.appearance.language {
        crate::tray::refresh(&state);
    }
    let _ = app.emit(EVENT_SETTINGS, &settings);
    Ok(settings)
}

#[tauri::command]
pub fn open_external(url: String) -> Result<(), String> {
    open_https_url(&url)
}

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    app.state::<crate::note_overlay::Overlays>().prepare_exit();
    app.exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_action_v2_deserializes_from_contract_strings() {
        assert_eq!(
            serde_json::from_str::<MediaAction>("\"play_pause\"").unwrap(),
            MediaAction::PlayPause
        );
        assert_eq!(
            serde_json::from_str::<MediaAction>("\"next\"").unwrap(),
            MediaAction::Next
        );
        assert_eq!(
            serde_json::from_str::<MediaAction>("\"prev\"").unwrap(),
            MediaAction::Prev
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
    fn validate_seek_and_volume_inputs() {
        assert_eq!(validate_seek_ms(0.0).unwrap(), 0);
        assert_eq!(validate_seek_ms(61234.6).unwrap(), 61235);
        assert!(validate_seek_ms(-1.0).is_err());
        assert!(validate_seek_ms(f64::NAN).is_err());
        assert!(validate_seek_ms(f64::INFINITY).is_err());

        assert_eq!(validate_volume(0.5).unwrap(), 0.5);
        assert_eq!(validate_volume(-0.2).unwrap(), 0.0);
        assert_eq!(validate_volume(1.8).unwrap(), 1.0);
        assert!(validate_volume(f32::NAN).is_err());
    }
}
