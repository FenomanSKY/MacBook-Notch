use crate::clipboard::ClipboardContent;
use crate::state::AppState;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

const EVENT: &str = "clipboard://changed";

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    id: String,
    pinned: bool,
    #[serde(flatten)]
    content: ClipboardContent,
}

pub struct History {
    file: PathBuf,
    items: Mutex<Vec<Item>>,
}

impl History {
    pub fn new(dir: &Path, limit: usize) -> Self {
        let file = dir.join("clipboard-v10.json");
        let mut items: Vec<Item> = fs::read(&file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        trim(&mut items, limit);
        Self {
            file,
            items: Mutex::new(items),
        }
    }

    fn update(&self, change: impl FnOnce(&mut Vec<Item>)) -> Result<(), String> {
        let mut items = self.items.lock().map_err(|e| e.to_string())?;
        let mut next = items.clone();
        change(&mut next);
        let tmp = self.file.with_extension("tmp");
        let data = serde_json::to_vec(&next).map_err(|e| e.to_string())?;
        if let Some(parent) = self.file.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(&tmp, data)
            .and_then(|()| fs::rename(tmp, &self.file))
            .map_err(|_| "Riwayat clipboard gagal disimpan.".to_owned())?;
        *items = next;
        Ok(())
    }

    pub fn set_limit(&self, limit: usize) -> Result<(), String> {
        self.update(|items| trim(items, limit))
    }

    fn record(&self, content: ClipboardContent, limit: usize) -> Result<(), String> {
        self.update(|items| {
            let item = items
                .iter()
                .position(|item| item.content == content)
                .map(|index| items.remove(index))
                .unwrap_or_else(|| Item {
                    id: uuid::Uuid::new_v4().to_string(),
                    pinned: false,
                    content,
                });
            items.insert(0, item);
            trim(items, limit);
        })
    }
}

fn trim(items: &mut Vec<Item>, limit: usize) {
    while items.len() > limit {
        let index = items
            .iter()
            .rposition(|item| !item.pinned)
            .unwrap_or(items.len() - 1);
        items.remove(index);
    }
}

pub(crate) fn excluded(
    exclude: bool,
    history: Option<Option<u32>>,
    cloud: Option<Option<u32>>,
) -> bool {
    let denies = |flag| matches!(flag, Some(None | Some(0)));
    exclude || denies(history) || denies(cloud)
}

#[tauri::command]
pub fn clipboard_history_list(
    state: State<'_, AppState>,
    history: State<'_, History>,
) -> Result<Vec<Item>, String> {
    if !state
        .settings
        .read()
        .is_ok_and(|settings| settings.clipboard.enabled)
    {
        return Ok(Vec::new());
    }
    history
        .items
        .lock()
        .map(|items| items.clone())
        .map_err(|e| e.to_string())
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Pin,
    Remove,
    Clear,
    Copy,
}

#[tauri::command]
pub async fn clipboard_history_action(
    window: WebviewWindow,
    action: Action,
    id: Option<String>,
) -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
        let state = window.state::<AppState>();
        let settings = state.settings.read().map_err(|e| e.to_string())?;
        if !settings.clipboard.enabled {
            return Err("Riwayat clipboard sedang nonaktif.".into());
        }
        let history = window.state::<History>();
        let matches = |item: &Item| id.as_deref() == Some(item.id.as_str());
        match action {
            Action::Pin => history.update(|items| {
                if let Some(item) = items.iter_mut().find(|item| matches(item)) {
                    item.pinned = !item.pinned;
                }
            }),
            Action::Remove => history.update(|items| items.retain(|item| !matches(item))),
            Action::Clear => history.update(Vec::clear),
            Action::Copy => {
                let content = history
                    .items
                    .lock()
                    .map_err(|e| e.to_string())?
                    .iter()
                    .find(|item| matches(item))
                    .map(|item| item.content.clone())
                    .ok_or("Entri clipboard sudah tidak tersedia.")?;
                crate::clipboard::restore_history(&window, &content)
            }
        }?;
        let _ = window.emit(EVENT, ());
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(windows)]
pub fn start(app: AppHandle) {
    use windows::core::w;
    use windows::Win32::System::DataExchange::{
        AddClipboardFormatListener, GetClipboardSequenceNumber, RemoveClipboardFormatListener,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, DispatchMessageW, GetMessageW, HWND_MESSAGE, MSG,
        WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLIPBOARDUPDATE,
    };

    let _ = std::thread::Builder::new()
        .name("drop-panels-clipboard".into())
        .spawn(move || unsafe {
            let Ok(hwnd) = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("Drop Panels Clipboard"),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                None,
                None,
            ) else {
                return;
            };
            if AddClipboardFormatListener(hwnd).is_ok() {
                let mut last = GetClipboardSequenceNumber();
                let mut msg = MSG::default();
                let state = app.state::<AppState>();
                let history = app.state::<History>();
                while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                    if msg.message != WM_CLIPBOARDUPDATE {
                        DispatchMessageW(&msg);
                        continue;
                    }
                    let seq = GetClipboardSequenceNumber();
                    if seq == last {
                        continue;
                    }
                    last = seq;
                    let Ok(settings) = state.settings.read() else {
                        continue;
                    };
                    if !settings.clipboard.enabled {
                        continue;
                    }
                    if let Some(content) = crate::clipboard::read_history(seq) {
                        if history
                            .record(content, settings.clipboard.max_items)
                            .is_ok()
                        {
                            let _ = app.emit(EVENT, ());
                        }
                    }
                }
                let _ = RemoveClipboardFormatListener(hwnd);
            }
            let _ = DestroyWindow(hwnd);
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn respects_all_registered_privacy_formats() {
        assert!(!excluded(false, None, None));
        assert!(!excluded(false, Some(Some(1)), Some(Some(1))));
        assert!(excluded(true, None, None));
        assert!(excluded(false, Some(Some(0)), Some(Some(1))));
        assert!(excluded(false, Some(Some(1)), Some(Some(0))));
        assert!(excluded(false, None, Some(None)));
    }

    #[test]
    fn eviction_keeps_pins_when_space_allows() {
        let make = |id: &str, pinned| Item {
            id: id.into(),
            pinned,
            content: ClipboardContent {
                text: None,
                image_png: None,
            },
        };
        let mut items = vec![make("baru", false), make("pin", true), make("lama", false)];
        trim(&mut items, 2);
        assert_eq!(
            items.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(),
            ["baru", "pin"]
        );
    }
}
