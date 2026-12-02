use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::Duration,
};
use tauri::{
    AppHandle, Emitter, EventTarget, LogicalSize, Manager, PhysicalPosition, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder, WindowEvent,
};

const LIMIT: usize = 6;
const PILL_HEIGHT: f64 = 42.0;
const MIN_WIDTH: f64 = 190.0;
const MIN_HEIGHT: f64 = 120.0;
const PREFIX: &str = "note-overlay-";

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Placement {
    position: Option<(i32, i32)>,
    width: f64,
    height: f64,
    on_top: bool,
    collapsed: bool,
    open: bool,
}

impl Default for Placement {
    fn default() -> Self {
        Self {
            position: None,
            width: 240.0,
            height: 180.0,
            on_top: true,
            collapsed: false,
            open: false,
        }
    }
}

impl Placement {
    fn visible_height(self) -> f64 {
        if self.collapsed {
            PILL_HEIGHT
        } else {
            self.height
        }
    }
}

#[derive(Default)]
struct State {
    notes: BTreeMap<String, Placement>,
    active: BTreeMap<String, String>,
    scheduled: bool,
}

pub(crate) struct Overlays {
    path: PathBuf,
    state: Mutex<State>,
    exiting: AtomicBool,
}

impl Overlays {
    pub(crate) fn new(dir: PathBuf) -> Self {
        let path = dir.join("note-overlays.json");
        let notes = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self {
            path,
            exiting: AtomicBool::new(false),
            state: Mutex::new(State {
                notes,
                ..Default::default()
            }),
        }
    }

    pub(crate) fn prepare_exit(&self) {
        if !self.exiting.swap(true, Ordering::AcqRel) {
            self.save();
        }
    }

    pub(crate) fn save(&self) {
        if let Ok(mut state) = self.state.lock() {
            state.scheduled = false;
            if let Err(error) = serde_json::to_vec(&state.notes)
                .map_err(|err| err.to_string())
                .and_then(|bytes| crate::guard::write_atomic(&self.path, &bytes))
            {
                eprintln!("[catatan] gagal menyimpan jendela tempel: {error}");
            }
        }
    }

    fn update(&self, app: &AppHandle, window: &WebviewWindow, event: &WindowEvent) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        let Some(id) = state.active.get(window.label()).cloned() else {
            return;
        };
        if matches!(event, WindowEvent::Destroyed) {
            state.active.remove(window.label());
            drop(state);
            // [Diubah oleh Gemini - 2026-12-01] Hapus jejak target memori saat overlay catatan ditutup.
            if let Some(policy) = app.try_state::<crate::memory::MemoryPolicy>() {
                policy.remove_window(window.label());
            }
            let _ = app.emit_to(
                EventTarget::webview_window("main"),
                "note-overlay://request",
                serde_json::json!({ "id": id, "closed": true }),
            );
            return;
        }
        if let WindowEvent::Focused(focused) = event {
            drop(state);
            if let Some(policy) = app.try_state::<crate::memory::MemoryPolicy>() {
                if *focused {
                    policy.wake_window(window);
                } else {
                    policy.schedule_idle(app, window.label(), crate::memory::NOTE_IDLE_DELAY);
                }
            }
            return;
        }
        let Some(placement) = state.notes.get_mut(&id) else {
            return;
        };
        match event {
            WindowEvent::Moved(point) => placement.position = Some((point.x, point.y)),
            WindowEvent::Resized(size) if !placement.collapsed => {
                if let Ok(scale) = window.scale_factor() {
                    let size = size.to_logical::<f64>(scale);
                    if size.height < MIN_HEIGHT || size.width < MIN_WIDTH {
                        return;
                    }
                    placement.width = size.width;
                    placement.height = size.height;
                }
            }
            WindowEvent::CloseRequested { .. } if !self.exiting.load(Ordering::Acquire) => {
                placement.open = false;
                drop(state);
                self.save();
                return;
            }
            _ => return,
        }
        if !state.scheduled {
            state.scheduled = true;
            let handle = app.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_millis(400)).await;
                handle.state::<Overlays>().save();
            });
        }
    }
}

fn locate(window: &WebviewWindow, placement: Placement, slot: usize) -> tauri::Result<()> {
    let preferred = placement
        .position
        .and_then(|(x, y)| window.monitor_from_point(x.into(), y.into()).ok().flatten());
    let monitor = preferred.or(window.primary_monitor()?);
    if let Some(monitor) = monitor {
        let area = monitor.work_area();
        let scale = monitor.scale_factor();
        let offset = 32 + 24 * slot as i32;
        let (x, y) = placement.position.unwrap_or((
            area.position.x + area.size.width as i32 - (placement.width * scale) as i32 - offset,
            area.position.y + offset,
        ));
        let max_x = (area.size.width as i32 - (placement.width * scale).ceil() as i32).max(0);
        let max_y =
            (area.size.height as i32 - (placement.visible_height() * scale).ceil() as i32).max(0);
        window.set_position(PhysicalPosition::new(
            x.clamp(area.position.x, area.position.x + max_x),
            y.clamp(area.position.y, area.position.y + max_y),
        ))?;
    }
    Ok(())
}

fn open(app: &AppHandle, id: String, restoring: bool) -> Result<(), String> {
    if id.is_empty() || id.len() > 128 {
        return Err("ID catatan tidak valid.".into());
    }
    let store = app.state::<Overlays>();
    let (label, slot, placement) = {
        let mut state = store.state.lock().map_err(|e| e.to_string())?;
        if let Some((label, _)) = state.active.iter().find(|(_, active)| **active == id) {
            let label = label.clone();
            drop(state);
            if !restoring {
                if let Some(window) = app.get_webview_window(&label) {
                    let _ = window.set_focus();
                }
            }
            return Ok(());
        }
        let (slot, label) = (0..LIMIT)
            .map(|slot| (slot, format!("{PREFIX}{slot}")))
            .find(|(_, label)| !state.active.contains_key(label))
            .ok_or("Maksimal enam catatan tempel terbuka.")?;
        let placement = *state.notes.entry(id.clone()).or_default();
        state.active.insert(label.clone(), id.clone());
        (label, slot, placement)
    };

    let mut builder =
        WebviewWindowBuilder::new(app, &label, WebviewUrl::App("note-overlay.html".into()))
            .title(crate::i18n::text(
                crate::i18n::language(&app.state::<crate::state::AppState>()),
                crate::i18n::Message::StickyNote,
            ))
            .inner_size(placement.width, placement.visible_height())
            .min_inner_size(
                MIN_WIDTH,
                if placement.collapsed {
                    PILL_HEIGHT
                } else {
                    MIN_HEIGHT
                },
            )
            .decorations(false)
            .shadow(false)
            .transparent(true)
            .skip_taskbar(true)
            .resizable(!placement.collapsed)
            .visible(false)
            .focused(false)
            .always_on_top(placement.on_top)
            .zoom_hotkeys_enabled(false)
            .disable_drag_drop_handler()
            .on_navigation(|url| {
                url.path() == "/note-overlay.html"
                    && matches!(url.host_str(), Some("tauri.localhost" | "127.0.0.1"))
            })
            .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny);
    if let Some(profile) = crate::memory::test_profile().or_else(|| {
        (cfg!(debug_assertions) && crate::guard_hosts::is_custom_hosts_path())
            .then(|| std::env::var_os("WEBVIEW2_USER_DATA_FOLDER").map(PathBuf::from))
            .flatten()
    }) {
        builder = builder.data_directory(profile);
    }
    match builder.build() {
        Ok(window) => {
            let handle = app.clone();
            let tracked = window.clone();
            window.on_window_event(move |event| {
                handle.state::<Overlays>().update(&handle, &tracked, event)
            });
            let _ = locate(&window, placement, slot);
            if let Err(error) = crate::window_win::show_no_activate(&window) {
                let _ = window.destroy();
                return Err(error);
            }
            // [Diubah oleh Gemini - 2026-12-01] Turunkan target memori overlay catatan saat tidak disentuh.
            if let Some(policy) = app.try_state::<crate::memory::MemoryPolicy>() {
                if restoring || placement.collapsed {
                    policy.schedule_idle(app, window.label(), crate::memory::NOTE_IDLE_DELAY);
                } else {
                    policy.wake_window(&window);
                }
            }
            if let Ok(mut state) = store.state.lock() {
                if let Some(note) = state.notes.get_mut(&id) {
                    note.open = true;
                }
            }
            store.save();
            Ok(())
        }
        Err(error) => {
            if let Ok(mut state) = store.state.lock() {
                state.active.remove(&label);
            }
            Err(error.to_string())
        }
    }
}

#[tauri::command]
pub(crate) async fn note_overlay_open(app: AppHandle, id: String) -> Result<(), String> {
    open(&app, id, false)
}

#[tauri::command]
pub(crate) async fn note_overlay_restore(app: AppHandle, ids: Vec<String>) -> Result<(), String> {
    let saved = {
        let store = app.state::<Overlays>();
        let mut state = store.state.lock().map_err(|e| e.to_string())?;
        state.notes.retain(|id, _| ids.contains(id));
        state
            .notes
            .iter()
            .filter(|(_, placement)| placement.open)
            .take(LIMIT)
            .map(|(id, _)| id.clone())
            .collect::<Vec<_>>()
    };
    for id in saved {
        if let Err(err) = open(&app, id, true) {
            eprintln!("[catatan] gagal memulihkan jendela: {err}");
        }
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn note_overlay_request(
    window: WebviewWindow,
    edit: Option<serde_json::Value>,
) -> Result<Placement, String> {
    let store = window.state::<Overlays>();
    let state = store.state.lock().map_err(|e| e.to_string())?;
    let id = state
        .active
        .get(window.label())
        .ok_or("Jendela catatan tidak tersedia.")?;
    let placement = state.notes[id];
    window
        .emit_to(
            EventTarget::webview_window("main"),
            "note-overlay://request",
            serde_json::json!({ "id": id, "edit": edit }),
        )
        .map_err(|e| e.to_string())?;
    Ok(placement)
}

#[tauri::command]
pub(crate) fn note_overlay_publish(
    app: AppHandle,
    id: String,
    payload: Option<serde_json::Value>,
) -> Result<(), String> {
    let store = app.state::<Overlays>();
    let label = {
        let mut state = store.state.lock().map_err(|e| e.to_string())?;
        if payload.is_none() {
            state.notes.remove(&id);
        }
        state
            .active
            .iter()
            .find(|(_, active)| **active == id)
            .map(|(label, _)| label.clone())
    };
    if let Some(label) = label {
        if let Some(payload) = payload {
            app.emit_to(
                EventTarget::webview_window(label),
                "note-overlay://state",
                payload,
            )
            .map_err(|e| e.to_string())?;
        } else if let Some(window) = app.get_webview_window(&label) {
            store.save();
            window.destroy().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn note_overlay_control(
    window: WebviewWindow,
    action: String,
) -> Result<Placement, String> {
    if let Some(policy) = window.app_handle().try_state::<crate::memory::MemoryPolicy>() {
        policy.wake_window(&window);
    }
    let store = window.state::<Overlays>();
    let (id, mut placement) = {
        let state = store.state.lock().map_err(|e| e.to_string())?;
        let id = state
            .active
            .get(window.label())
            .ok_or("Jendela catatan tidak tersedia.")?
            .clone();
        (id.clone(), state.notes[&id])
    };
    let result = match action.as_str() {
        "pin" => {
            placement.on_top = !placement.on_top;
            window.set_always_on_top(placement.on_top)
        }
        "collapse" => {
            placement.collapsed = !placement.collapsed;
            let min_height = if placement.collapsed {
                PILL_HEIGHT
            } else {
                MIN_HEIGHT
            };
            window
                .set_min_size(Some(LogicalSize::new(MIN_WIDTH, min_height)))
                .and_then(|_| window.set_resizable(!placement.collapsed))
                .and_then(|_| {
                    window.set_size(LogicalSize::new(
                        placement.width,
                        placement.visible_height(),
                    ))
                })
        }
        "close" => {
            placement.open = false;
            Ok(())
        }
        _ => return Err("Kontrol catatan tidak dikenal.".into()),
    };
    result.map_err(|e| e.to_string())?;
    {
        let mut state = store.state.lock().map_err(|e| e.to_string())?;
        state.notes.insert(id, placement);
    }
    store.save();
    if !placement.open {
        window.destroy().map_err(|e| e.to_string())?;
    }
    Ok(placement)
}
