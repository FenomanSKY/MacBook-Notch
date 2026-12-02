// [Diubah oleh Gemini - 2026-11-28] System tray icon Glass Island: Pengaturan, Sembunyikan/Tampilkan, Keluar.
// [Diubah oleh Gemini - 2026-11-29] Pastikan jendela tampil di atas tanpa mencuri fokus saat menu Pengaturan diklik.
use crate::i18n::{self, Message};
use crate::state::{AppState, EVENT_OPEN_SETTINGS};
use crate::window_win::{position_island, reconcile_visibility, show_no_activate};
use std::sync::atomic::Ordering;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};

const MENU_SETTINGS: &str = "tray_settings";
const MENU_TOGGLE: &str = "tray_toggle";
const MENU_VOICE: &str = "tray_voice";
const MENU_QUIT: &str = "tray_quit";

pub struct TrayItems {
    settings: MenuItem<tauri::Wry>,
    toggle: MenuItem<tauri::Wry>,
    quit: MenuItem<tauri::Wry>,
    voice: MenuItem<tauri::Wry>,
}

fn toggle_text(state: &AppState, language: crate::settings::Language) -> &'static str {
    if state.user_hidden.load(Ordering::Relaxed) {
        i18n::text(language, Message::Show)
    } else {
        i18n::text(language, Message::Hide)
    }
}

fn voice_text(state: &AppState, language: crate::settings::Language) -> &'static str {
    let enabled = state.settings.read().is_ok_and(|settings| settings.voice.enabled);
    i18n::text(language, if enabled { Message::VoiceOff } else { Message::VoiceOn })
}

pub fn refresh(state: &AppState) {
    let language = crate::i18n::language(state);
    if let Ok(items) = state.tray_items.read() {
        if let Some(items) = items.as_ref() {
            let _ = items.settings.set_text(i18n::text(language, Message::Settings));
            let _ = items.toggle.set_text(toggle_text(state, language));
            let _ = items.voice.set_text(voice_text(state, language));
            let _ = items.quit.set_text(i18n::text(language, Message::Quit));
        }
    }
}

#[cfg(debug_assertions)]
pub fn print_qa_labels(state: &AppState) {
    if !crate::guard_hosts::is_custom_hosts_path()
        || std::env::var_os("DROP_PANELS_LOCALE_QA").is_none()
    {
        return;
    }
    if let Ok(items) = state.tray_items.read() {
        if let Some(items) = items.as_ref() {
            if let (Ok(settings), Ok(toggle), Ok(quit)) =
                (items.settings.text(), items.toggle.text(), items.quit.text())
            {
                println!("[locale-qa] {settings} | {toggle} | {quit}");
            }
        }
    }
}

pub fn setup_tray(app: &AppHandle, state: &AppState) -> Result<(), String> {
    let language = crate::i18n::language(state);
    let settings_item = MenuItem::with_id(app, MENU_SETTINGS, i18n::text(language, Message::Settings), true, None::<&str>)
        .map_err(|e| format!("gagal membuat menu Pengaturan: {e}"))?;
    let toggle_label = toggle_text(state, language);
    let toggle_item = MenuItem::with_id(app, MENU_TOGGLE, toggle_label, true, None::<&str>)
        .map_err(|e| format!("gagal membuat menu Sembunyikan/Tampilkan: {e}"))?;
    let separator = PredefinedMenuItem::separator(app)
        .map_err(|e| format!("gagal membuat separator tray: {e}"))?;
    let quit_item = MenuItem::with_id(app, MENU_QUIT, i18n::text(language, Message::Quit), true, None::<&str>)
        .map_err(|e| format!("gagal membuat menu Keluar: {e}"))?;

    let voice_item = MenuItem::with_id(app, MENU_VOICE, voice_text(state, language), true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let menu = Menu::with_items(app, &[&settings_item, &toggle_item, &voice_item, &separator, &quit_item])
        .map_err(|e| format!("gagal membuat menu tray: {e}"))?;

    if let Ok(mut items) = state.tray_items.write() {
        *items = Some(TrayItems { settings: settings_item, toggle: toggle_item, quit: quit_item, voice: voice_item });
    }

    // [Diubah oleh Gemini - 2026-12-02] Tooltip tray mengikuti productName edisi aktif (Drop Panels / MacBook Notch).
    let tray_tooltip = app.config().product_name.as_deref().unwrap_or("Drop Panels");
    let mut builder = TrayIconBuilder::with_id("glass-island-tray")
        .tooltip(tray_tooltip)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            let state = app.state::<AppState>();
            match event.id().as_ref() {
                MENU_SETTINGS => {
                    // [Diubah oleh Gemini - 2026-12-01] Bangunkan WebView2 ke NORMAL sebelum membuka Pengaturan.
                    if let Some(policy) = app.try_state::<crate::memory::MemoryPolicy>() {
                        policy.wake(app, "main");
                    }
                    if state.user_hidden.swap(false, Ordering::SeqCst) {
                        reconcile_visibility(app, &state);
                    } else if let Some(window) = app.get_webview_window("main") {
                        let _ = position_island(&window);
                        let _ = show_no_activate(&window);
                    }
                    let _ = app.emit(EVENT_OPEN_SETTINGS, ());
                }
                MENU_TOGGLE => {
                    state.user_hidden.fetch_xor(true, Ordering::SeqCst);
                    reconcile_visibility(app, &state);
                }
                MENU_VOICE => {
                    if let Err(error) = crate::voice::voice_toggle(app.clone()) {
                        crate::voice::report_tray_error(app, error);
                    }
                }
                MENU_QUIT => {
                    app.state::<crate::note_overlay::Overlays>().prepare_exit();
                    app.exit(0);
                }
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                let state = app.state::<AppState>();
                if state.user_hidden.swap(false, Ordering::SeqCst) {
                    reconcile_visibility(app, &state);
                }
            }
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }

    builder
        .build(app)
        .map_err(|e| format!("gagal membangun tray icon: {e}"))?;
    #[cfg(debug_assertions)]
    print_qa_labels(state);
    Ok(())
}
