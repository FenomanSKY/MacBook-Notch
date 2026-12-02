use crate::edge_state::{temporary_download, DownloadTracker, FileSample, EVENT_DOWNLOADS};
use crate::state::AppState;
use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Path, PathBuf},
    sync::atomic::Ordering,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use windows::Win32::{
    Foundation::HANDLE,
    Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_REPARSE_POINT,
    },
};

mod watcher;
use watcher::DirectoryWatch;

fn file_identity(path: &Path) -> Option<(u32, u64)> {
    let file = OpenOptions::new().access_mode(0).open(path).ok()?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info) }.ok()?;
    let index = (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow);
    (index != 0).then_some((info.dwVolumeSerialNumber, index))
}

fn samples(
    root: &Path,
    previous: &BTreeMap<PathBuf, FileSample>,
) -> std::io::Result<BTreeMap<PathBuf, FileSample>> {
    let mut files = BTreeMap::new();
    for entry in fs::read_dir(root)?.flatten() {
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if !metadata.is_file() || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
            continue;
        }
        let path = entry.path();
        let modified = metadata.modified().ok();
        let bytes = metadata.len();
        files.insert(
            path,
            FileSample {
                bytes,
                modified,
                identity: None,
            },
        );
    }
    let renamed = previous
        .keys()
        .any(|path| temporary_download(path) && !files.contains_key(path));
    for (path, sample) in &mut files {
        let old = previous.get(path);
        let stamp_matches =
            old.is_some_and(|old| old.bytes == sample.bytes && old.modified == sample.modified);
        if stamp_matches {
            sample.identity = old.and_then(|old| old.identity);
        }
        if (temporary_download(path) || renamed) && !stamp_matches {
            sample.identity = file_identity(path);
        }
    }
    Ok(files)
}

pub fn start(app: AppHandle, fixture: Option<PathBuf>) {
    let root = fixture
        .or_else(|| app.path().download_dir().ok())
        .or_else(|| {
            std::env::var_os("USERPROFILE").map(|profile| PathBuf::from(profile).join("Downloads"))
        });
    let Some(root) = root else { return };
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let start = Instant::now();
        let mut tracker = DownloadTracker::default();
        let mut previous = BTreeMap::new();
        while !state.status_stopping.load(Ordering::Relaxed) {
            let mut watch = DirectoryWatch::open(&root).ok();
            let mut next_scan = Instant::now();
            let mut last_io = next_scan;
            let mut has_partial = false;
            let mut dirty = true;
            loop {
                if state.status_stopping.load(Ordering::Relaxed) {
                    return;
                }
                let recently_active = has_partial && last_io.elapsed() < Duration::from_secs(12);
                if (dirty || recently_active) && Instant::now() >= next_scan {
                    let scan = samples(&root, &previous).unwrap_or_default();
                    let snapshot = tracker.update(&scan, start.elapsed());
                    has_partial = snapshot.active.iter().any(|item| !item.finished);
                    previous = scan;
                    let mut cached = state.downloads.write().unwrap_or_else(|e| e.into_inner());
                    if *cached != snapshot {
                        *cached = snapshot.clone();
                        drop(cached);
                        let _ = app.emit(EVENT_DOWNLOADS, snapshot);
                    }
                    dirty = false;
                    next_scan = Instant::now() + Duration::from_millis(450);
                }
                let Some(watch) = &mut watch else {
                    break;
                };
                let timeout = if dirty || recently_active {
                    next_scan
                        .saturating_duration_since(Instant::now())
                        .as_millis()
                        .clamp(1, 1000) as u32
                } else {
                    1000
                };
                match watch.wait(timeout) {
                    Ok(Some(renamed)) => {
                        for path in renamed {
                            tracker.record_rename(root.join(path));
                        }
                        dirty = true;
                        last_io = Instant::now();
                    }
                    Ok(None) => {}
                    Err(_) => break,
                }
            }
            std::thread::sleep(Duration::from_secs(6));
        }
    });
}

fn completed_path(state: &AppState, path: &Path) -> Result<PathBuf, String> {
    let known = state
        .downloads
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .active
        .iter()
        .any(|item| item.finished && item.path == path);
    if known
        && fs::symlink_metadata(path).is_ok_and(|metadata| {
            metadata.is_file() && metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0
        })
    {
        Ok(path.to_owned())
    } else {
        Err("badInput".into())
    }
}

#[tauri::command]
pub async fn downloads_open(app: AppHandle, path: PathBuf) -> Result<(), String> {
    crate::desktop::blocking(move || {
        let path = completed_path(&app.state::<AppState>(), &path)?;
        crate::file_tools::shell::open(&path, false).map_err(str::to_owned)
    })
    .await
}

#[tauri::command]
pub async fn downloads_start_drag(window: WebviewWindow, path: PathBuf) -> Result<(), String> {
    let app = window.app_handle().clone();
    let path =
        crate::desktop::blocking(move || completed_path(&app.state::<AppState>(), &path)).await?;
    crate::shelf::start_drag(window, vec![path]).await
}
