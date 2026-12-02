// [Diubah oleh Gemini - 2026-11-29] Shelf v4 menyimpan referensi file saja.
use crate::state::AppState;

#[cfg(windows)]
#[path = "shelf_win.rs"]
mod platform;
#[cfg(windows)]
pub(crate) use platform::reveal as reveal_native;

#[cfg(not(windows))]
mod platform {
    use std::path::{Path, PathBuf};
    pub fn icon(_: &Path, _: bool) -> Option<String> {
        None
    }
    pub fn reveal(_: &Path) -> Result<(), String> {
        Err("Explorer memerlukan Windows.".into())
    }
    pub fn drag(_: &tauri::WebviewWindow, _: &[PathBuf]) -> Result<(), String> {
        Err("Drag OLE memerlukan Windows.".into())
    }
}

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
#[cfg(windows)]
use std::path::{Component, Prefix};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    id: String,
    path: PathBuf,
    is_dir: bool,
    added_at: i64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShelfItem {
    #[serde(flatten)]
    entry: Entry,
    name: String,
    size_bytes: Option<u64>,
    icon: Option<String>,
    exists: bool,
}

impl Entry {
    fn inspect(&self) -> ShelfItem {
        let meta = fs::metadata(&self.path).ok();
        let mut entry = self.clone();
        if let Some(m) = &meta {
            entry.is_dir = m.is_dir();
        }
        let name = entry.path.file_name().unwrap_or(entry.path.as_os_str());
        ShelfItem {
            name: name.to_string_lossy().into_owned(),
            size_bytes: meta.as_ref().filter(|m| m.is_file()).map(|m| m.len()),
            exists: meta.is_some(),
            icon: platform::icon(&entry.path, entry.is_dir),
            entry,
        }
    }
}

// Batasi argumen Explorer /select ke path disk atau UNC absolut.
fn file_path(path: &Path) -> Result<PathBuf, String> {
    #[cfg(not(windows))]
    let normal_prefix = true;
    #[cfg(windows)]
    let normal_prefix = matches!(path.components().next(), Some(Component::Prefix(p))
        if matches!(p.kind(), Prefix::Disk(_) | Prefix::UNC(_, _)));
    if !normal_prefix || !path.is_absolute() || path.to_string_lossy().contains(['"', '\0']) {
        return Err("Path shelf harus berupa path file Windows absolut.".into());
    }
    std::path::absolute(path).map_err(|e| e.to_string())
}

pub struct Shelf {
    file: PathBuf,
    lock: Mutex<()>,
}

enum Action {
    List,
    Add(Vec<String>, usize),
    Remove(Vec<String>),
    Clear,
}

impl Shelf {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            file: dir.join("shelf.json"),
            lock: Mutex::new(()),
        }
    }

    fn load(&self) -> Result<Vec<Entry>, String> {
        match fs::read(&self.file) {
            Ok(bytes) => {
                serde_json::from_slice(&bytes).map_err(|e| format!("shelf.json tidak valid: {e}"))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(format!("Gagal membaca shelf: {e}")),
        }
    }

    fn store(&self, entries: &[Entry]) -> Result<(), String> {
        let raw = serde_json::to_vec_pretty(entries).map_err(|e| e.to_string())?;
        let tmp = self.file.with_extension("json.tmp");
        fs::create_dir_all(self.file.parent().expect("direktori shelf"))
            .and_then(|_| fs::write(&tmp, raw))
            .and_then(|_| fs::rename(&tmp, &self.file))
            .map_err(|e| format!("Gagal menyimpan shelf: {e}"))
    }

    fn update(
        &self,
        action: Action,
        emit: impl FnOnce(&[ShelfItem]),
    ) -> Result<Vec<ShelfItem>, String> {
        let _guard = self.lock.lock().map_err(|_| "Lock shelf terganggu")?;
        let old = self.load()?;
        let mut entries = old.clone();
        match action {
            Action::List => {}
            Action::Clear => entries.clear(),
            Action::Remove(ids) => entries.retain(|e| !ids.contains(&e.id)),
            Action::Add(paths, max) => {
                // [Claude 2026-11-30] Hanya path yang disimpan (tanpa salinan). Path yang sudah ada tidak
                // diduplikasi; entri lamanya (id tetap) dipindah ke paling atas agar drag ulang terlihat berhasil.
                let mut known: HashSet<String> = HashSet::new();
                let mut added = Vec::new();
                for raw in paths {
                    let path = file_path(Path::new(&raw))?;
                    let key = path.to_string_lossy().to_lowercase();
                    if !known.insert(key.clone()) {
                        continue;
                    }
                    if let Some(index) = entries
                        .iter()
                        .position(|e| e.path.to_string_lossy().to_lowercase() == key)
                    {
                        let mut existing = entries.remove(index);
                        existing.added_at = chrono::Utc::now().timestamp_millis();
                        added.push(existing);
                    } else {
                        let meta = fs::metadata(&path)
                            .map_err(|e| format!("Gagal menambahkan {raw}: {e}"))?;
                        added.push(Entry {
                            id: uuid::Uuid::new_v4().to_string(),
                            path,
                            added_at: chrono::Utc::now().timestamp_millis(),
                            is_dir: meta.is_dir(),
                        });
                    }
                }
                added.append(&mut entries);
                added.truncate(max);
                entries = added;
            }
        }
        let changed = entries != old;
        if changed {
            self.store(&entries)?;
        }
        let items: Vec<_> = entries.iter().map(Entry::inspect).collect();
        if changed {
            emit(&items);
        }
        Ok(items)
    }

    fn selected_paths(&self, ids: &[String]) -> Result<Vec<PathBuf>, String> {
        if ids.is_empty() {
            return Err("Pilih setidaknya satu file.".into());
        }
        let _guard = self.lock.lock().map_err(|_| "Lock shelf terganggu")?;
        let entries = self.load()?;
        ids.iter()
            .map(|id| {
                let entry = entries
                    .iter()
                    .find(|e| &e.id == id)
                    .ok_or("Item tidak ada di shelf.")?;
                let path = file_path(&entry.path)?;
                fs::metadata(&path).map_err(|e| format!("File shelf tidak dapat diakses: {e}"))?;
                Ok(path)
            })
            .collect()
    }
}

async fn update(app: AppHandle, action: Action) -> Result<Vec<ShelfItem>, String> {
    tokio::task::spawn_blocking(move || {
        app.state::<Shelf>().update(action, |items| {
            let _ = app.emit("shelf://changed", items);
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn shelf_list(app: AppHandle) -> Result<Vec<ShelfItem>, String> {
    update(app, Action::List).await
}

#[tauri::command]
pub async fn shelf_add(app: AppHandle, paths: Vec<String>) -> Result<Vec<ShelfItem>, String> {
    let max = app
        .state::<AppState>()
        .settings
        .read()
        .map_err(|_| "Lock settings terganggu")?
        .shelf
        .max_items;
    update(app, Action::Add(paths, max as usize)).await
}

#[tauri::command]
pub async fn shelf_remove(app: AppHandle, ids: Vec<String>) -> Result<Vec<ShelfItem>, String> {
    update(app, Action::Remove(ids)).await
}

#[tauri::command]
pub async fn shelf_clear(app: AppHandle) -> Result<Vec<ShelfItem>, String> {
    update(app, Action::Clear).await
}

#[tauri::command]
pub async fn shelf_reveal(app: AppHandle, id: String) -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
        let paths = app.state::<Shelf>().selected_paths(&[id])?;
        platform::reveal(&paths[0])
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn shelf_start_drag(window: WebviewWindow, ids: Vec<String>) -> Result<(), String> {
    let app = window.app_handle().clone();
    let paths = tokio::task::spawn_blocking(move || app.state::<Shelf>().selected_paths(&ids))
        .await
        .map_err(|e| e.to_string())??;
    start_drag(window, paths).await
}

pub(crate) async fn start_drag(window: WebviewWindow, paths: Vec<PathBuf>) -> Result<(), String> {
    let (send, recv) = tokio::sync::oneshot::channel();
    let owner = window.clone();
    window
        .run_on_main_thread(move || {
            let _ = send.send(platform::drag(&owner, &paths));
        })
        .map_err(|e| e.to_string())?;
    recv.await.map_err(|e| e.to_string())?
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// [Claude 2026-11-30] Permintaan user: drag file tidak boleh menduplikasi (hanya path yang disimpan).
    /// Drag ulang file yang sudah ada memindahkannya ke paling atas (id tetap), bukan diabaikan diam-diam.
    #[test]
    fn shelf_redrop_moves_existing_to_top_without_copies() {
        let base = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let data = base.join("data");
        let source = base.join("sumber");
        fs::create_dir_all(&source).unwrap();
        let a = source.join("a.txt");
        let b = source.join("b.txt");
        fs::write(&a, vec![7u8; 4096]).unwrap();
        fs::write(&b, b"b").unwrap();
        let shelf = Shelf::new(data.clone());
        let emit = |_: &[ShelfItem]| {};
        let a_name = a.to_str().unwrap().to_owned();
        let b_name = b.to_str().unwrap().to_owned();
        let first = shelf.update(Action::Add(vec![a_name.clone()], 10), emit).unwrap();
        let a_id = first[0].entry.id.clone();
        shelf.update(Action::Add(vec![b_name], 10), emit).unwrap();
        let again = shelf.update(Action::Add(vec![a_name.to_uppercase()], 10), emit).unwrap();
        assert_eq!(again.len(), 2, "tidak boleh ada entri ganda");
        assert_eq!(again[0].entry.path, a, "file yang di-drag ulang naik ke paling atas");
        assert_eq!(again[0].entry.id, a_id, "id tetap (bukan entri baru)");
        assert_eq!(again[1].entry.path, b);
        // Folder data hanya berisi shelf.json: tidak ada salinan file.
        let stored: Vec<_> = fs::read_dir(&data).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(stored, vec![std::ffi::OsString::from("shelf.json")]);
        assert!(fs::metadata(data.join("shelf.json")).unwrap().len() < 4096);
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn shelf_persists_references_and_refreshes_metadata() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir(&dir).unwrap();
        let file = dir.join("tes, shelf.txt");
        fs::write(&file, b"abc").unwrap();
        let shelf = Shelf::new(dir.clone());
        let file_name = file.to_str().unwrap().to_owned();
        let events = Cell::new(0);
        let emit = |_: &[ShelfItem]| events.set(events.get() + 1);
        let added = shelf
            .update(
                Action::Add(vec![file_name.clone(), file_name.to_uppercase()], 2),
                emit,
            )
            .unwrap();
        assert_eq!(added.len(), 1);
        assert_eq!(added[0].size_bytes, Some(3));
        let id = added[0].entry.id.clone();
        let reopened = Shelf::new(dir.clone());
        assert_eq!(
            reopened.selected_paths(std::slice::from_ref(&id)).unwrap(),
            std::slice::from_ref(&file)
        );
        assert!(reopened.selected_paths(&["unknown".into()]).is_err());
        fs::write(&file, b"12345").unwrap();
        let items = reopened.update(Action::List, emit).unwrap();
        assert_eq!(items[0].size_bytes, Some(5));
        assert_eq!(events.get(), 1);
        fs::remove_file(&file).unwrap();
        let items = reopened.update(Action::List, emit).unwrap();
        assert!(!items[0].exists);
        assert!(items[0].size_bytes.is_none());
        assert!(reopened.selected_paths(&[id]).is_err());
        let items = shelf
            .update(Action::Add(vec![dir.to_str().unwrap().into()], 1), emit)
            .unwrap();
        assert_eq!(items.len(), 1);
        assert!(items[0].entry.is_dir);
        assert!(items[0].size_bytes.is_none());
        assert!(shelf.update(Action::Add(vec![file_name], 1), emit).is_err());
        let removed = shelf
            .update(Action::Remove(vec![items[0].entry.id.clone()]), emit)
            .unwrap();
        assert!(removed.is_empty());
        shelf
            .update(Action::Add(vec![dir.to_str().unwrap().into()], 1), emit)
            .unwrap();
        assert!(shelf.update(Action::Clear, emit).unwrap().is_empty());
        assert!(dir.is_dir());
        assert_eq!(events.get(), 5);
        fs::remove_file(shelf.file).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn reveal_rejects_relative_device_and_quoted_paths() {
        for bad in [
            "a.txt",
            r"\rooted",
            r"C:relative",
            r"\\.\pipe\pipe",
            "C:\\file\",/root",
        ] {
            assert!(file_path(Path::new(bad)).is_err(), "{bad}");
        }
    }
}
