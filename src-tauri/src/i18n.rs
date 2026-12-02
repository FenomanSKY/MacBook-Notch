use crate::settings::Language;
use crate::state::AppState;
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Clone, Copy)]
pub enum Message {
    Settings,
    Voice,
    VoiceOn,
    VoiceOff,
    Show,
    Hide,
    Quit,
    StickyNote,
    BackgroundSound,
}

// [Diubah oleh Gemini - 2026-12-02] Judul jendela sekunder otomatis mengikuti edisi kompilasi (Drop Panels vs MacBook Notch).
fn is_notch_edition() -> bool {
    option_env!("GI_DEFAULT_LAYOUT") == Some("macbook-notch")
}

pub fn text(lang: Language, message: Message) -> &'static str {
    let notch = is_notch_edition();
    match (lang, message) {
        (Language::En, Message::Voice) if notch => "Voice typing · MacBook Notch",
        (Language::Id, Message::Voice) if notch => "Dikte suara · MacBook Notch",
        (Language::En, Message::Voice) => "Voice typing · Drop Panels",
        (Language::Id, Message::Voice) => "Dikte suara · Drop Panels",
        (Language::En, Message::VoiceOn) => "Enable voice typing",
        (Language::Id, Message::VoiceOn) => "Nyalakan dikte suara",
        (Language::En, Message::VoiceOff) => "Turn off voice typing",
        (Language::Id, Message::VoiceOff) => "Matikan dikte suara",
        (Language::En, Message::Settings) => "Settings",
        (Language::Id, Message::Settings) => "Pengaturan",
        (Language::En, Message::Show) => "Show",
        (Language::Id, Message::Show) => "Tampilkan",
        (Language::En, Message::Hide) => "Hide",
        (Language::Id, Message::Hide) => "Sembunyikan",
        (Language::En, Message::Quit) => "Quit",
        (Language::Id, Message::Quit) => "Keluar",
        (Language::En, Message::StickyNote) if notch => "Sticky note · MacBook Notch",
        (Language::Id, Message::StickyNote) if notch => "Catatan tempel · MacBook Notch",
        (Language::En, Message::StickyNote) => "Sticky note · Drop Panels",
        (Language::Id, Message::StickyNote) => "Catatan tempel · Drop Panels",
        (Language::En, Message::BackgroundSound) if notch => "Background sound · MacBook Notch",
        (Language::Id, Message::BackgroundSound) if notch => "Suara latar · MacBook Notch",
        (Language::En, Message::BackgroundSound) => "Background sound · Drop Panels",
        (Language::Id, Message::BackgroundSound) => "Suara latar · Drop Panels",
    }
}

pub fn language(state: &AppState) -> Language {
    state.settings.read().map(|settings| settings.appearance.language).unwrap_or_default()
}

pub fn apply(app: &AppHandle, state: &AppState, lang: Language) {
    crate::tray::refresh(state);
    #[cfg(debug_assertions)]
    crate::tray::print_qa_labels(state);
    for (label, window) in app.webview_windows() {
        let title = if label == "yt-mini" {
            Some(text(lang, Message::BackgroundSound))
        } else if label == "voice-pill" {
            Some(text(lang, Message::Voice))
        } else if label.starts_with("note-overlay-") {
            Some(text(lang, Message::StickyNote))
        } else {
            None
        };
        if let Some(title) = title {
            let _ = window.set_title(title);
        }
    }
    let _ = app.emit("language://changed", lang);
}

#[tauri::command]
pub fn get_language(state: State<'_, AppState>) -> Language {
    language(&state)
}

#[tauri::command]
pub fn set_language(app: AppHandle, state: State<'_, AppState>, language: Language) -> Result<(), String> {
    let (previous, settings) = {
        let mut guard = state.settings.write().map_err(|err| err.to_string())?;
        let mut next = guard.clone();
        next.appearance.language = language;
        crate::settings::save_settings(&state.config_dir, &next)?;
        let previous = std::mem::replace(&mut *guard, next.clone());
        (previous, next)
    };
    apply(&app, &state, language);
    app.state::<crate::voice::Voice>().on_settings(&app, &previous, &settings);
    let _ = app.emit(crate::state::EVENT_SETTINGS, settings);
    Ok(())
}
