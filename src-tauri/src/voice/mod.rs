mod audio;
pub mod hotkey;
mod input;
mod model;
mod pill;
mod sherpa;
mod text;
#[cfg(any(debug_assertions, test))]
mod wave;
mod windows_hotkey;

use crate::{
    settings::{save_settings, Language, Settings, ThemeMode},
    state::{AppState, EVENT_SETTINGS},
};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU8, Ordering},
        mpsc, Arc, Mutex,
    },
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

const EVENT: &str = "voice://state";
const NOTE_EVENT: &str = "voice://note";
const TICK: Duration = Duration::from_millis(30);
const STOP: u8 = 1;
const CANCEL: u8 = 2;

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum VoiceError {
    Disabled,
    HotkeyInvalid,
    HotkeyBusy,
    ModelMissing,
    Integrity,
    Download,
    Storage,
    Runtime,
    Microphone,
    Busy,
    FocusChanged,
    Admin,
    InputBlocked,
    Clipboard,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Toggle,
    Hold,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Preferences {
    pub enabled: bool,
    pub language: Option<Language>,
    pub hotkey: String,
    pub mode: Mode,
    pub microphone: Option<String>,
    pub unload_minutes: u16,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            enabled: false,
            language: None,
            hotkey: "Ctrl+Alt+D".into(),
            mode: Mode::Toggle,
            microphone: None,
            unload_minutes: 5,
        }
    }
}

impl Preferences {
    pub fn valid(&self) -> bool {
        hotkey::parse(&self.hotkey).is_some()
            && self.mode != Mode::Unknown
            && (1..=60).contains(&self.unload_minutes)
            && self
                .microphone
                .as_ref()
                .is_none_or(|id| !id.trim().is_empty() && id.len() <= 2048)
    }
}

fn language(settings: &Settings) -> Language {
    settings
        .voice
        .language
        .unwrap_or(settings.appearance.language)
}

fn changed(previous: &Settings, next: &Settings) -> bool {
    previous.voice != next.voice || language(previous) != language(next)
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    language: Language,
    model_ready: bool,
    model_bytes: u64,
    download_language: Option<Language>,
    downloaded_bytes: u64,
    active: bool,
    testing: bool,
    loaded: bool,
    hotkey_registered: bool,
    level: f32,
    theme: ThemeMode,
    partial: String,
    committed: String,
    held: String,
    error: Option<VoiceError>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Destination {
    Keyboard(Option<input::Target>),
    Note { window: String, token: String },
    Meter,
}

impl Destination {
    fn keyboard(&self) -> bool {
        matches!(self, Self::Keyboard(_))
    }
}

#[derive(Clone)]
struct Session {
    destination: Destination,
    language: Language,
    preferences: Preferences,
    signal: Arc<AtomicU8>,
}

#[derive(Default)]
struct Inner {
    session: Option<Session>,
    hotkey_registered: bool,
    loaded: bool,
    model_job: Option<Language>,
    downloaded_bytes: u64,
    level: f32,
    partial: String,
    committed: String,
    held: String,
    target: Option<input::Target>,
    pill: Option<(bool, bool, crate::settings::IslandPosition, u64)>,
    error: Option<VoiceError>,
}

enum Work {
    Start(Session),
    Unload,
}

pub struct Voice {
    root: PathBuf,
    runtime: PathBuf,
    fixture: bool,
    work: mpsc::Sender<Work>,
    hotkey: Option<windows_hotkey::GlobalHotkey>,
    inner: Mutex<Inner>,
}

impl Voice {
    pub fn new(app: &AppHandle, data: &Path, fixture: bool) -> Self {
        let (work, pending) = mpsc::channel();
        let handle = app.clone();
        std::thread::Builder::new()
            .name("voice-engine".into())
            .spawn(move || worker(handle, pending))
            .expect("voice worker thread");
        let runtime = app
            .path()
            .resource_dir()
            .unwrap_or_default()
            .join("voice-runtime");
        // Cargo runs from a target directory. The installer ships the same DLLs as resources.
        let runtime = if runtime.is_dir() {
            runtime
        } else {
            Path::new(env!("CARGO_MANIFEST_DIR")).join("voice-runtime")
        };
        Self {
            root: data.join("voice-models"),
            runtime,
            fixture,
            work,
            hotkey: windows_hotkey::GlobalHotkey::new(app.clone()),
            inner: Mutex::new(Inner::default()),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|error| error.into_inner())
    }

    fn model_path(&self, language: Language) -> PathBuf {
        self.root
            .join(model::code(language))
            .join(model::manifest(language).revision)
    }

    fn view(&self, settings: &Settings) -> View {
        let inner = self.lock();
        let language = inner
            .session
            .as_ref()
            .map_or_else(|| language(settings), |active| active.language);
        View {
            language,
            model_ready: model::manifest(language).present(&self.model_path(language))
                && !matches!(inner.error, Some(VoiceError::Integrity)),
            model_bytes: model::manifest(language).size(),
            active: inner.session.as_ref().is_some_and(|session| {
                !matches!(session.destination, Destination::Meter)
                    && session.signal.load(Ordering::Acquire) == 0
            }),
            testing: inner
                .session
                .as_ref()
                .is_some_and(|session| matches!(session.destination, Destination::Meter)),
            download_language: inner.model_job,
            downloaded_bytes: inner.downloaded_bytes,
            loaded: inner.loaded,
            hotkey_registered: inner.hotkey_registered,
            level: inner.level,
            theme: settings.appearance.theme,
            partial: inner.partial.clone(),
            committed: inner.committed.clone(),
            held: inner.held.clone(),
            error: inner.error,
        }
    }

    pub fn registered(&self) -> bool {
        self.lock().hotkey_registered
    }

    fn publish(&self, app: &AppHandle) {
        let settings = settings(app);
        let view = self.view(&settings);
        let change = {
            let mut inner = self.lock();
            let interactive =
                !inner.held.is_empty() || (inner.target.is_some() && inner.error.is_some());
            let visible = interactive
                || inner
                    .session
                    .as_ref()
                    .is_some_and(|session| session.destination.keyboard());
            let position = (
                visible,
                interactive,
                settings.appearance.position,
                settings.appearance.scale.to_bits(),
            );
            if inner.pill == Some(position) {
                None
            } else {
                inner.pill = Some(position);
                Some((visible, interactive))
            }
        };
        let mut main = view.clone();
        main.partial.clear();
        main.committed.clear();
        main.held.clear();
        let _ = app.emit_to("main", EVENT, main);
        if let Some(window) = app.get_webview_window(pill::LABEL) {
            let _ = window.emit_to(pill::LABEL, EVENT, &view);
        }
        if let Some((visible, interactive)) = change {
            pill::sync(app, visible, interactive);
        }
    }

    pub fn configure(&self, preferences: &Preferences) -> Result<(), VoiceError> {
        let chord = hotkey::parse(&preferences.hotkey).ok_or(VoiceError::HotkeyInvalid)?;
        if let Some(hotkey) = &self.hotkey {
            hotkey.configure(preferences.enabled.then_some(chord))?;
        } else if preferences.enabled {
            return Err(VoiceError::HotkeyBusy);
        }
        self.lock().hotkey_registered = preferences.enabled;
        Ok(())
    }

    pub fn startup(&self, app: &AppHandle, settings: &Settings) {
        if let Err(error) = self.configure(&settings.voice) {
            self.lock().error = Some(error);
            self.publish(app);
        }
    }

    pub fn on_settings(&self, app: &AppHandle, previous: &Settings, next: &Settings) {
        if changed(previous, next) {
            let mut inner = self.lock();
            if let Some(session) = &inner.session {
                session.signal.store(CANCEL, Ordering::Release);
            }
            if inner.held.is_empty() {
                inner.error = None;
                inner.target = None;
            }
            let _ = self.work.send(Work::Unload);
        }
        self.publish(app);
    }

    fn start(
        &self,
        app: &AppHandle,
        settings: &Settings,
        destination: Destination,
    ) -> Result<(), VoiceError> {
        let prepared = self.prepare(settings, destination);
        self.publish(app);
        prepared
    }

    fn prepare(&self, settings: &Settings, destination: Destination) -> Result<(), VoiceError> {
        let mut inner = self.lock();
        if inner.session.is_some() || !inner.held.is_empty() || inner.model_job.is_some() {
            return Err(VoiceError::Busy);
        }
        inner.error = None;
        inner.committed.clear();
        inner.target = if let Destination::Keyboard(target) = destination {
            target
        } else {
            None
        };
        let language = language(settings);
        let error = if matches!(destination, Destination::Meter) {
            None
        } else if !settings.voice.enabled {
            Some(VoiceError::Disabled)
        } else if !model::manifest(language).present(&self.model_path(language)) {
            Some(VoiceError::ModelMissing)
        } else {
            None
        };
        if let Some(error) = error {
            inner.error = Some(error);
            return Err(error);
        }
        let session = Session {
            destination,
            language,
            preferences: settings.voice.clone(),
            signal: Arc::new(AtomicU8::new(0)),
        };
        self.work
            .send(Work::Start(session.clone()))
            .map_err(|_| VoiceError::Runtime)?;
        inner.session = Some(session);
        Ok(())
    }

    fn stop(&self, destination: &Destination, cancel: bool) {
        if let Some(session) = &self.lock().session {
            if &session.destination == destination {
                if cancel {
                    session.signal.store(CANCEL, Ordering::Release);
                } else {
                    let _ = session.signal.compare_exchange(
                        0,
                        STOP,
                        Ordering::AcqRel,
                        Ordering::Acquire,
                    );
                }
            }
        }
    }

    fn hotkey_event(&self, app: &AppHandle, pressed: bool) -> bool {
        let state = app.state::<AppState>();
        let Ok(settings) = state.settings.try_read().map(|value| value.clone()) else {
            return false;
        };
        if !settings.voice.enabled {
            return false;
        }
        let hold = settings.voice.mode == Mode::Hold;
        let active = self.lock().session.as_ref().and_then(|session| {
            session
                .destination
                .keyboard()
                .then(|| session.destination.clone())
        });
        match hotkey::action(hold, pressed, active.is_some()) {
            hotkey::Action::Start => {
                let target = input::Target::foreground();
                let started = self
                    .prepare(&settings, Destination::Keyboard(target))
                    .is_ok();
                let app_handle = app.clone();
                // The hotkey thread must stay free to process registration while Tauri saves.
                tauri::async_runtime::spawn(async move {
                    app_handle.state::<Voice>().publish(&app_handle);
                });
                started && hold
            }
            hotkey::Action::Stop => {
                if let Some(destination) = active {
                    self.stop(&destination, false);
                }
                false
            }
            hotkey::Action::None => false,
        }
    }
}

fn settings(app: &AppHandle) -> Settings {
    app.state::<AppState>()
        .settings
        .read()
        .map(|value| value.clone())
        .unwrap_or_default()
}

struct Cache {
    recognizer: sherpa::Recognizer,
    language: Language,
    expires: Instant,
}

fn remaining(expires: Instant, now: Instant) -> Option<Duration> {
    expires
        .checked_duration_since(now)
        .filter(|duration| !duration.is_zero())
}

fn worker(app: AppHandle, pending: mpsc::Receiver<Work>) {
    let mut cache: Option<Cache> = None;
    loop {
        let work = if let Some(model) = &cache {
            if let Some(wait) = remaining(model.expires, Instant::now()) {
                match pending.recv_timeout(wait) {
                    Ok(work) => Some(work),
                    Err(mpsc::RecvTimeoutError::Timeout) => Some(Work::Unload),
                    Err(mpsc::RecvTimeoutError::Disconnected) => None,
                }
            } else {
                Some(Work::Unload)
            }
        } else {
            pending.recv().ok()
        };
        let voice = app.state::<Voice>();
        match work {
            None => break,
            Some(Work::Unload) => {
                cache = None;
                voice.lock().loaded = false;
                voice.publish(&app);
            }
            Some(Work::Start(session)) => {
                let result = capture(&app, &voice, &session, &mut cache);
                {
                    let mut inner = voice.lock();
                    inner.session = None;
                    inner.partial.clear();
                    inner.committed.clear();
                    inner.level = 0.0;
                    if let Err(error) = result {
                        inner.error = Some(error);
                    }
                    if inner.held.is_empty() && inner.error.is_none() {
                        inner.target = None;
                    }
                }
                if let Some(model) = &mut cache {
                    model.expires = Instant::now()
                        + Duration::from_secs(u64::from(session.preferences.unload_minutes) * 60);
                }
                note_event(&app, &session.destination, "", "", true, result.err());
                voice.publish(&app);
            }
        }
    }
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct NoteEvent<'a> {
    token: &'a str,
    partial: &'a str,
    text: &'a str,
    done: bool,
    error: Option<VoiceError>,
}

fn note_event(
    app: &AppHandle,
    destination: &Destination,
    partial: &str,
    text: &str,
    done: bool,
    error: Option<VoiceError>,
) {
    if let Destination::Note { window, token } = destination {
        let _ = app.emit_to(
            window,
            NOTE_EVENT,
            NoteEvent {
                token,
                partial,
                text,
                done,
                error,
            },
        );
    }
}

fn capture(
    app: &AppHandle,
    voice: &Voice,
    session: &Session,
    cache: &mut Option<Cache>,
) -> Result<(), VoiceError> {
    let meter = session.destination == Destination::Meter;
    if session.signal.load(Ordering::Acquire) != 0 {
        return Ok(());
    }
    let synthetic = voice.fixture
        && cfg!(debug_assertions)
        && std::env::var_os("GI_VOICE_TEST_AUDIO").is_some();
    let mut capture = if synthetic {
        None
    } else {
        Some(audio::Feed::start(
            session.preferences.microphone.clone(),
            session.signal.clone(),
        )?)
    };
    if !meter
        && cache
            .as_ref()
            .is_none_or(|model| model.language != session.language)
    {
        *cache = None;
        voice.lock().loaded = false;
        let recognizer = sherpa::Recognizer::load(
            &voice.runtime,
            &voice.model_path(session.language),
            model::manifest(session.language),
        )?;
        *cache = Some(Cache {
            recognizer,
            language: session.language,
            expires: Instant::now(),
        });
        voice.lock().loaded = true;
        voice.publish(app);
    }
    if session.signal.load(Ordering::Acquire) == CANCEL {
        return Ok(());
    }
    let mut stream = if meter {
        None
    } else {
        Some(
            cache
                .as_ref()
                .ok_or(VoiceError::Runtime)?
                .recognizer
                .stream()?,
        )
    };
    let mut formatter = text::Formatter::new(session.language);
    let until = Instant::now() + Duration::from_secs(5);
    #[cfg(debug_assertions)]
    let fixture_audio = synthetic
        .then(|| {
            std::env::var_os("GI_VOICE_TEST_AUDIO")
                .and_then(|path| wave::read(Path::new(&path)).ok())
        })
        .flatten();
    #[cfg(debug_assertions)]
    let mut fixture_index = 0;
    let mut samples = Vec::with_capacity(3200);
    let mut last_partial = String::new();
    let mut publish_at = Instant::now();
    loop {
        let signal = session.signal.load(Ordering::Acquire);
        if signal == CANCEL {
            return Ok(());
        }
        let finish = signal == STOP || (meter && Instant::now() >= until);
        if finish && signal == 0 {
            let _ = session
                .signal
                .compare_exchange(0, STOP, Ordering::AcqRel, Ordering::Acquire);
        }
        if let Some(capture) = &mut capture {
            capture.read(&mut samples, finish)?;
        } else {
            samples.clear();
            #[cfg(debug_assertions)]
            if let Some(audio) = &fixture_audio {
                let end = (fixture_index + 480).min(audio.len());
                samples.extend_from_slice(&audio[fixture_index..end]);
                fixture_index = end;
            }
            samples.resize(480, 0.0);
        }
        if finish {
            drop(capture.take());
        }
        let level = (samples.iter().map(|sample| sample * sample).sum::<f32>()
            / samples.len().max(1) as f32)
            .sqrt();
        if let Some(stream) = &mut stream {
            if finish || !samples.is_empty() {
                let (raw, endpoint) = stream.decode(&samples, finish);
                if finish || endpoint {
                    let output = formatter.push(&raw);
                    if !output.is_empty() {
                        route(app, voice, session, output);
                    }
                    last_partial.clear();
                    publish_at = Instant::now();
                } else {
                    let mut preview = formatter;
                    last_partial = preview.push(&raw);
                }
            }
        }
        if finish {
            return Ok(());
        }
        if Instant::now() >= publish_at {
            let partial = last_partial.trim_start_matches(' ');
            {
                let mut inner = voice.lock();
                inner.level = (level * 4.0).clamp(0.0, 1.0);
                if session.destination.keyboard() {
                    inner.partial.clone_from(&last_partial);
                }
            }
            note_event(app, &session.destination, partial, "", false, None);
            voice.publish(app);
            publish_at = Instant::now() + Duration::from_millis(75);
        }
        std::thread::sleep(TICK);
    }
}

fn route(app: &AppHandle, voice: &Voice, session: &Session, output: String) {
    let cancelled = || session.signal.load(Ordering::Acquire) == CANCEL;
    if cancelled() {
        return;
    }
    match &session.destination {
        Destination::Note { .. } => note_event(app, &session.destination, "", &output, false, None),
        Destination::Keyboard(target) => {
            {
                let mut inner = voice.lock();
                if !inner.held.is_empty() {
                    inner.partial.clear();
                    inner.held.push_str(&output);
                    return;
                }
            }
            let delivered = input::send(*target, &output, voice.fixture, cancelled);
            if cancelled() {
                return;
            }
            let mut inner = voice.lock();
            inner.partial.clear();
            let sent = match delivered {
                Ok(()) => output.as_str(),
                Err((error, unsent)) => {
                    let sent = output.strip_suffix(unsent.as_str()).unwrap_or_default();
                    inner.error = Some(error);
                    inner.held = unsent;
                    sent
                }
            };
            inner.committed.push_str(sent);
            // Only the recent tail is needed in the small status window.
            let excess = inner.committed.len().saturating_sub(512);
            let cut = inner.committed.ceil_char_boundary(excess);
            inner.committed.drain(..cut);
        }
        Destination::Meter => {}
    }
}

#[tauri::command]
pub fn voice_status(app: AppHandle, language: Option<Language>) -> View {
    let voice = app.state::<Voice>();
    let mut view = voice.view(&settings(&app));
    if let Some(language) = language {
        view.language = language;
        view.model_ready = model::manifest(language).present(&voice.model_path(language))
            && !matches!(view.error, Some(VoiceError::Integrity));
        view.model_bytes = model::manifest(language).size();
    }
    view
}

#[tauri::command]
pub fn voice_toggle(app: AppHandle) -> Result<Settings, VoiceError> {
    let state = app.state::<AppState>();
    let voice = app.state::<Voice>();
    let (previous, next) = {
        let mut current = state.settings.write().map_err(|_| VoiceError::Storage)?;
        let previous = current.clone();
        let mut next = previous.clone();
        next.voice.enabled = !next.voice.enabled;
        voice.configure(&next.voice)?;
        if save_settings(&state.config_dir, &next).is_err() {
            let _ = voice.configure(&previous.voice);
            return Err(VoiceError::Storage);
        }
        *current = next.clone();
        (previous, next)
    };
    voice.on_settings(&app, &previous, &next);
    crate::tray::refresh(&state);
    let _ = app.emit(EVENT_SETTINGS, &next);
    Ok(next)
}

#[tauri::command]
pub async fn voice_devices() -> Result<Vec<audio::Device>, VoiceError> {
    tokio::task::spawn_blocking(audio::devices)
        .await
        .map_err(|_| VoiceError::Microphone)?
}

#[tauri::command]
pub fn voice_meter(
    app: AppHandle,
    microphone: Option<String>,
    stop: bool,
) -> Result<(), VoiceError> {
    let voice = app.state::<Voice>();
    if stop {
        voice.stop(&Destination::Meter, true);
        return Ok(());
    }
    let mut settings = settings(&app);
    settings.voice.microphone = microphone;
    if !settings.voice.valid() {
        return Err(VoiceError::Microphone);
    }
    voice.start(&app, &settings, Destination::Meter)
}

#[tauri::command]
pub fn voice_note(
    app: AppHandle,
    window: WebviewWindow,
    token: String,
    action: String,
) -> Result<(), VoiceError> {
    if token.is_empty() || token.len() > 64 {
        return Err(VoiceError::Busy);
    }
    let voice = app.state::<Voice>();
    let destination = Destination::Note {
        window: window.label().into(),
        token,
    };
    match action.as_str() {
        "start" => voice.start(&app, &settings(&app), destination),
        "stop" | "cancel" => {
            voice.stop(&destination, action == "cancel");
            Ok(())
        }
        _ => Err(VoiceError::Busy),
    }
}

#[tauri::command]
pub async fn voice_model(
    app: AppHandle,
    language: Language,
    remove: bool,
) -> Result<(), VoiceError> {
    let voice = app.state::<Voice>();
    let dir = voice.model_path(language);
    let model = model::manifest(language);
    {
        let mut inner = voice.lock();
        if inner.model_job.is_some() || inner.session.is_some() {
            return Err(VoiceError::Busy);
        }
        let _ = voice.work.send(Work::Unload);
        inner.model_job = Some(language);
        inner.downloaded_bytes = 0;
        inner.error = None;
    }
    voice.publish(&app);
    let handle = app.clone();
    let result = tokio::task::spawn_blocking(move || {
        if remove {
            match std::fs::remove_dir_all(dir) {
                Ok(()) => Ok(()),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(_) => Err(VoiceError::Storage),
            }
        } else {
            let voice = handle.state::<Voice>();
            if model.verify(&dir).is_ok() {
                return Ok(());
            }
            tauri::async_runtime::block_on(model.download(&dir, |bytes| {
                voice.lock().downloaded_bytes = bytes;
                voice.publish(&handle);
            }))
        }
    })
    .await
    .unwrap_or(Err(VoiceError::Storage));
    {
        let mut inner = voice.lock();
        inner.model_job = None;
        inner.error = result.err();
    }
    voice.publish(&app);
    result
}

#[tauri::command]
pub fn voice_copy(app: AppHandle, window: WebviewWindow, copy: bool) -> Result<(), VoiceError> {
    let voice = app.state::<Voice>();
    {
        let mut inner = voice.lock();
        if copy && !inner.held.is_empty() {
            crate::clipboard::restore_history(
                &window,
                &crate::clipboard::ClipboardContent {
                    text: Some(inner.held.clone()),
                    image_png: None,
                },
            )
            .map_err(|_| VoiceError::Clipboard)?;
        }
        if inner
            .session
            .as_ref()
            .is_some_and(|session| session.destination.keyboard())
        {
            if let Some(session) = &inner.session {
                session.signal.store(CANCEL, Ordering::Release);
            }
        }
        inner.held.clear();
        inner.committed.clear();
        inner.error = None;
        inner.target = None;
    }
    voice.publish(&app);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // [Claude 2026-12-01] Ctrl+Alt+Space sudah dipakai aplikasi lain di PC user (quick entry Claude Desktop),
    // sehingga RegisterHotKey gagal sejak percobaan pertama. Bawaan harus kombinasi yang jarang dipakai.
    #[test]
    fn default_hotkey_avoids_common_launcher_chord() {
        let preferences = Preferences::default();
        assert_eq!(preferences.hotkey, "Ctrl+Alt+D");
        assert!(preferences.valid());
    }

    #[test]
    fn idle_deadline_does_not_underflow() {
        let now = Instant::now();
        let expires = now + Duration::from_secs(300);
        assert_eq!(remaining(expires, now), Some(Duration::from_secs(300)));
        assert_eq!(remaining(expires, expires), None);
        assert_eq!(remaining(expires, expires + TICK), None);
    }

    #[test]
    fn legacy_settings_follow_ui_until_voice_language_is_chosen() {
        let mut settings: Settings =
            serde_json::from_str(r#"{"appearance":{"language":"id"}}"#).unwrap();
        assert!(!settings.voice.enabled);
        assert_eq!(language(&settings), Language::Id);
        settings.voice.language = Some(Language::En);
        assert_eq!(language(&settings), Language::En);
    }
}

pub fn report_tray_error(app: &AppHandle, error: VoiceError) {
    let voice = app.state::<Voice>();
    {
        let mut inner = voice.lock();
        inner.error = Some(error);
        inner.target = input::Target::foreground();
    }
    voice.publish(app);
}

pub fn test_profile() -> Option<PathBuf> {
    if cfg!(debug_assertions)
        && crate::guard_hosts::is_custom_hosts_path()
        && std::env::var_os("GLASS_GUARD_DATA_DIR").is_some()
        && std::env::var_os("GI_VOICE_TEST_AUDIO").is_some()
    {
        return std::env::var_os("WEBVIEW2_USER_DATA_FOLDER")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute());
    }
    None
}

#[tauri::command]
pub fn voice_fixture(app: AppHandle, action: String) -> Result<(), VoiceError> {
    if test_profile().is_none() {
        return Err(VoiceError::Disabled);
    }
    let voice = app.state::<Voice>();
    match action.as_str() {
        "press" | "release" => {
            voice.hotkey_event(&app, action == "press");
        }
        "unload" if voice.lock().session.is_none() => {
            let _ = voice.work.send(Work::Unload);
        }
        _ => return Err(VoiceError::Busy),
    }
    Ok(())
}
