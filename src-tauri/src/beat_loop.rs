use crate::{
    beat_overlay::{self, Overlay},
    beat_visual::{self, Pulse, Visual},
    state::AppState,
};
use glass_sensors::beat::Loopback;
use std::{
    sync::atomic::Ordering,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager, State};
use windows::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{IsIconic, IsWindow, IsWindowVisible},
};

const INTERVAL: Duration = Duration::from_millis(34);
const DESKTOP_INTERVAL: Duration = Duration::from_millis(250);

#[tauri::command]
pub fn beat_visual(state: State<'_, AppState>, visual: Option<Visual>) -> Result<(), String> {
    if visual.is_some_and(|v| v.layout(1.0).is_none()) {
        return Err("Geometri denyut tidak valid".into());
    }
    let mut current = state
        .beat_visual
        .write()
        .map_err(|_| "Status denyut tidak tersedia")?;
    if *current != visual {
        *current = visual;
        drop(current);
        state.notify_loops();
    }
    Ok(())
}

// [Diubah oleh Gemini - 2026-12-02] Hormati pengaturan hide_on_fullscreen saat mengevaluasi blokir beat (QUNS_BUSY tidak mematikan denyut saat garis tetap ditampilkan).
fn capture_needed(state: &AppState, visual: Option<Visual>) -> bool {
    let (beat_glow, hide_fs) = state
        .settings
        .read()
        .map(|s| (s.media.beat_glow, s.behavior.hide_on_fullscreen))
        .unwrap_or((false, true));
    beat_visual::visible(
        beat_glow,
        state.effective_visibility().visible,
        state
            .media
            .read()
            .is_ok_and(|m| m.as_ref().is_some_and(|m| m.status == "playing")),
        visual.is_some(),
        hide_fs && state.fullscreen_hidden.load(Ordering::Relaxed),
    )
}

pub fn spawn(app: AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let Ok(owner) = window.hwnd() else { return };
    let owner = HWND(owner.0);
    let popup = match beat_overlay::create(owner) {
        Ok(hwnd) => hwnd,
        Err(error) => {
            eprintln!("[beat] Gagal membuat overlay: {error}");
            return;
        }
    };
    let (owner, popup) = (owner.0 as isize, popup.0 as isize);
    let _ = std::thread::Builder::new()
        .name("glass-beat-loop".into())
        .spawn(move || run(&app, HWND(owner as _), HWND(popup as _)));
}

fn run(app: &AppHandle, owner: HWND, popup: HWND) {
    let state = app.state::<AppState>();
    let mut overlay = Overlay::new(owner, popup);
    let mut capture: Option<Loopback> = None;
    let mut pulse = Pulse::default();
    let mut seq = 0;
    let mut next_poll = Instant::now();
    let mut last_poll = None::<Instant>;
    let mut desktop_check = None::<Instant>;
    let mut desktop_ok = false;
    let mut endpoint_check = Instant::now();
    let mut reported_capture_error = false;
    let mut reported_overlay_error = false;

    while unsafe { IsWindow(Some(owner)).as_bool() } {
        let visual = state.beat_visual.read().ok().and_then(|value| *value);
        if !capture_needed(&state, visual) {
            overlay.hide();
            capture = None;
            pulse = Pulse::default();
            desktop_check = None;
            last_poll = None;
            next_poll = Instant::now();
            state.wait_loop(&mut seq, Duration::from_secs(60));
            continue;
        }
        let now = Instant::now();
        let hide_fs = state
            .settings
            .read()
            .map(|s| s.behavior.hide_on_fullscreen)
            .unwrap_or(true);
        if desktop_check.is_none_or(|at| now >= at) {
            desktop_ok = beat_overlay::desktop_available(owner, hide_fs);
            desktop_check = Some(now + DESKTOP_INTERVAL);
        }
        if !desktop_ok || unsafe { !IsWindowVisible(owner).as_bool() || IsIconic(owner).as_bool() }
        {
            overlay.hide();
            capture = None;
            pulse = Pulse::default();
            last_poll = None;
            next_poll = now;
            state.wait_loop(&mut seq, DESKTOP_INTERVAL);
            continue;
        }

        if now < next_poll {
            let wake = next_poll.min(desktop_check.unwrap_or(next_poll));
            state.wait_loop(&mut seq, wake.saturating_duration_since(now));
            continue;
        }
        next_poll = now + INTERVAL;
        if endpoint_check.elapsed() >= Duration::from_secs(2) {
            endpoint_check = now;
            if capture.as_ref().is_some_and(|stream| !stream.is_default()) {
                capture = None;
            }
        }
        let sample = (|| {
            if capture.is_none() {
                capture = Some(Loopback::start()?);
                endpoint_check = Instant::now();
            }
            capture.as_mut().expect("WASAPI started above").poll()
        })();
        match sample {
            Ok(sample) => {
                reported_capture_error = false;
                let elapsed = last_poll.replace(now).map_or(INTERVAL, |last| now - last);
                let alpha = pulse.step(sample.level, sample.beat, elapsed.as_secs_f32());
                pulse.stretch(sample.energy, elapsed.as_secs_f32());
                let visual = state.beat_visual.read().ok().and_then(|value| *value);
                if let Some(visual) = visual.filter(|_| capture_needed(&state, visual)) {
                    if let Err(error) = overlay.present(visual, alpha, pulse.reach()) {
                        overlay.hide();
                        if !reported_overlay_error {
                            eprintln!("[beat] {error}");
                        }
                        reported_overlay_error = true;
                    } else {
                        reported_overlay_error = false;
                    }
                } else {
                    overlay.hide();
                }
            }
            Err(error) => {
                if !reported_capture_error {
                    eprintln!("[beat] {error}");
                    reported_capture_error = true;
                }
                capture = None;
                overlay.hide();
                pulse = Pulse::default();
                last_poll = None;
                next_poll = Instant::now() + Duration::from_secs(2);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        settings::{IdleStyle, Settings},
        state::IslandShape,
    };
    use glass_sensors::{MediaState, SourceKind};
    use std::path::PathBuf;

    fn playing_media() -> MediaState {
        MediaState {
            source_app_id: "Opera.exe".into(),
            source_kind: SourceKind::Browser,
            source_name: "Opera".into(),
            title: "Beat Test".into(),
            artist: "Artist".into(),
            album: String::new(),
            thumbnail: None,
            status: "playing".into(),
            position_ms: Some(1_000),
            duration_ms: Some(60_000),
            updated_at: 1_000,
            can_prev: true,
            can_next: true,
            can_play_pause: true,
            accent_color: Some("#E67B83".into()),
            shuffle: None,
            repeat: None,
            can_seek: false,
            can_shuffle: false,
            can_repeat: false,
        }
    }

    fn sample_visual() -> Visual {
        Visual {
            shape: IslandShape::default_for_style(IdleStyle::Glowline),
            color: [230, 123, 131],
            droplet: false,
        }
    }

    #[test]
    fn capture_needed_stays_active_when_hide_on_fullscreen_is_disabled() {
        let mut settings = Settings::default();
        settings.media.beat_glow = true;
        settings.behavior.hide_on_fullscreen = false;
        let state = AppState::new(PathBuf::from("."), settings);
        *state.media.write().unwrap() = Some(playing_media());
        // Simulasi SHQueryUserNotificationState() == QUNS_BUSY saat hideOnFullscreen=false.
        state.fullscreen_hidden.store(true, Ordering::Relaxed);
        assert!(
            capture_needed(&state, Some(sample_visual())),
            "beat harus tetap aktif saat hideOnFullscreen=false meski fullscreen_hidden=true (QUNS_BUSY)"
        );

        // Saat hideOnFullscreen=true dan fullscreen_hidden=true, pulau tersembunyi sehingga beat juga berhenti.
        state.settings.write().unwrap().behavior.hide_on_fullscreen = true;
        assert!(!capture_needed(&state, Some(sample_visual())));

        // Saat user menyembunyikan pulau manual, beat berhenti.
        state.settings.write().unwrap().behavior.hide_on_fullscreen = false;
        state.user_hidden.store(true, Ordering::Relaxed);
        assert!(!capture_needed(&state, Some(sample_visual())));
    }
}
