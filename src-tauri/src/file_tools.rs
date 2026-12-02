use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use tauri::{ipc::Channel, State};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, ERROR_FILE_EXISTS};
use windows::Win32::Storage::FileSystem::MoveFileW;

mod archive;
mod office;
mod pdf;
pub(crate) mod shell;

type Result<T> = std::result::Result<T, &'static str>;
const IO: &str = "io";
const BAD_INPUT: &str = "badInput";
const UNSUPPORTED: &str = "unsupported";

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Operation {
    ImagePdf,
    WordPdf,
    PowerpointPdf,
    PdfJpg,
    PdfWord,
    PdfPowerpoint,
    Compress,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Level {
    Light,
    Medium,
    Strong,
}

impl Level {
    fn quality(self) -> u8 {
        match self {
            Self::Light => 86,
            Self::Medium => 70,
            Self::Strong => 52,
        }
    }

    fn dpi(self) -> f64 {
        match self {
            Self::Light => 200.0,
            Self::Medium => 150.0,
            Self::Strong => 110.0,
        }
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Format {
    Zip,
    #[serde(rename = "7z")]
    SevenZip,
}

impl Format {
    fn extension(self) -> &'static str {
        match self {
            Self::Zip => "zip",
            Self::SevenZip => "7z",
        }
    }
}

#[derive(Clone, Copy, Deserialize)]
pub struct Options {
    a4: bool,
    dpi: u16,
    format: Format,
    level: Level,
}

#[derive(Serialize)]
pub struct Output {
    path: PathBuf,
    before: u64,
    after: u64,
    kept: bool,
}

#[derive(Default)]
pub struct FileJobs {
    active: Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>,
    serial: Arc<Mutex<()>>,
    outputs: Arc<Mutex<HashSet<PathBuf>>>,
    // Hanya hasil yang benar-benar dibuat aplikasi (bukan "kept", yang menunjuk ke berkas sumber).
    created: Arc<Mutex<HashSet<PathBuf>>>,
}

impl FileJobs {
    #[cfg(test)]
    fn remember(&self, output: &Output) {
        remember(&self.outputs, &self.created, output);
    }

    // [Claude 2026-12-01] Hapus riwayat antrean beserta hasilnya (permintaan user: agar berkas tidak menumpuk).
    fn discard(&self, paths: &[PathBuf]) -> Result<u32> {
        let mut created = self.created.lock().map_err(|_| IO)?;
        let mut outputs = self.outputs.lock().map_err(|_| IO)?;
        let mut deleted = 0;
        for path in paths {
            if !created.remove(path) {
                continue;
            }
            outputs.remove(path);
            let Ok(meta) = fs::symlink_metadata(path) else {
                continue;
            };
            let removed = if meta.is_dir() {
                fs::remove_dir_all(path)
            } else if meta.is_file() {
                fs::remove_file(path)
            } else {
                continue;
            };
            if removed.is_ok() {
                deleted += 1;
            }
        }
        Ok(deleted)
    }
}

fn remember(
    outputs: &Mutex<HashSet<PathBuf>>,
    created: &Mutex<HashSet<PathBuf>>,
    output: &Output,
) {
    if let Ok(mut outputs) = outputs.lock() {
        outputs.insert(output.path.clone());
    }
    if !output.kept {
        if let Ok(mut created) = created.lock() {
            created.insert(output.path.clone());
        }
    }
}

struct Job<'a> {
    cancelled: &'a AtomicBool,
    progress: &'a dyn Fn(u8),
}

impl Job<'_> {
    fn check(&self) -> Result<()> {
        if self.cancelled.load(Relaxed) {
            Err("cancelled")
        } else {
            Ok(())
        }
    }

    fn report(&self, done: usize, total: usize) -> Result<()> {
        self.check()?;
        (self.progress)((5 + 89 * done / total.max(1)) as u8);
        Ok(())
    }
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

fn ext(path: &Path) -> String {
    path.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}

fn move_unique(staged: &Path, parent: &Path, stem: &str, suffix: &str) -> Result<PathBuf> {
    let from = wide(staged);
    for index in 0..10_000 {
        let counter = if index == 0 {
            String::new()
        } else {
            format!(" ({index})")
        };
        let path = parent.join(format!("{stem}{counter}{suffix}"));
        let to = wide(&path);
        match unsafe { MoveFileW(PCWSTR(from.as_ptr()), PCWSTR(to.as_ptr())) } {
            Ok(()) => return Ok(path),
            Err(error)
                if error.code() == ERROR_ALREADY_EXISTS.to_hresult()
                    || error.code() == ERROR_FILE_EXISTS.to_hresult()
                    || path.exists() => {}
            Err(_) => return Err(IO),
        }
    }
    Err(IO)
}

fn validate(path: &Path) -> Result<()> {
    use std::path::{Component, Prefix};
    // Shell and Office should only receive concrete local file-system paths.
    if !path.is_absolute()
        || !matches!(path.components().next(),
        Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Prefix::Disk(_)))
        || path
            .components()
            .any(|part| matches!(part, Component::ParentDir))
        || path
            .to_string_lossy()
            .chars()
            .any(|c| c == '\0' || c == '"')
    {
        return Err(BAD_INPUT);
    }
    Ok(())
}

fn size(path: &Path, job: &Job<'_>) -> Result<u64> {
    use std::os::windows::fs::MetadataExt;
    job.check()?;
    let meta = fs::symlink_metadata(path).map_err(|_| BAD_INPUT)?;
    if meta.file_attributes() & 0x400 != 0 {
        return Err(BAD_INPUT);
    }
    if meta.is_file() {
        return Ok(meta.len());
    }
    if !meta.is_dir() {
        return Err(BAD_INPUT);
    }
    fs::read_dir(path)
        .map_err(|_| BAD_INPUT)?
        .try_fold(0u64, |total, entry| {
            total
                .checked_add(size(&entry.map_err(|_| IO)?.path(), job)?)
                .ok_or(IO)
        })
}

fn run(
    op: Operation,
    paths: &[PathBuf],
    options: Options,
    webp: Option<String>,
    job: &Job<'_>,
) -> Result<Output> {
    use Operation::*;
    let first = paths.first().ok_or(BAD_INPUT)?;
    if paths.len() > 4096 || !matches!(options.dpi, 150 | 300) {
        return Err(BAD_INPUT);
    }
    let before = paths.iter().try_fold(0u64, |total, path| {
        validate(path)?;
        total.checked_add(size(path, job)?).ok_or(IO)
    })?;
    let first_ext = ext(first);
    let parent = first.parent().ok_or(BAD_INPUT)?;
    let stem = first
        .file_stem()
        .and_then(|x| x.to_str())
        .ok_or(BAD_INPUT)?;
    let scratch = tempfile::Builder::new()
        .prefix(".drop-panels-")
        .tempdir_in(parent)
        .map_err(|_| IO)?;
    let dir = scratch.path();
    job.report(0, 1)?;
    let (staged, suffix) = match op {
        ImagePdf
            if paths
                .iter()
                .all(|p| matches!(ext(p).as_str(), "jpg" | "jpeg" | "png")) =>
        {
            let output = dir.join("result.pdf");
            pdf::images_to_pdf(paths, &output, options.a4, job)?;
            (output, ".pdf".to_owned())
        }
        WordPdf if paths.len() == 1 && matches!(first_ext.as_str(), "doc" | "docx") => (
            office::convert(first, dir, "pdf", false, job)?,
            ".pdf".to_owned(),
        ),
        PowerpointPdf if paths.len() == 1 && matches!(first_ext.as_str(), "ppt" | "pptx") => (
            office::convert(first, dir, "pdf", true, job)?,
            ".pdf".to_owned(),
        ),
        PdfWord if paths.len() == 1 && first_ext == "pdf" => (
            office::convert(first, dir, "docx", false, job)?,
            ".docx".to_owned(),
        ),
        PdfJpg if paths.len() == 1 && first_ext == "pdf" => {
            let output = dir.join("pages");
            fs::create_dir(&output).map_err(|_| IO)?;
            pdf::render(first, options.dpi, job, |page, image, _, _| {
                fs::write(output.join(format!("{page:04}.jpg")), image).map_err(|_| IO)
            })?;
            (output, " (JPG)".to_owned())
        }
        PdfPowerpoint if paths.len() == 1 && first_ext == "pdf" => {
            let output = dir.join("result.pptx");
            pdf::presentation(first, dir, &output, options.dpi, job)?;
            (output, ".pptx".to_owned())
        }
        Compress if paths.len() == 1 && first.is_file() && first_ext == "pdf" => {
            let output = dir.join("result.pdf");
            if !pdf::compress(first, &output, options.level, job)? {
                return Ok(Output {
                    path: first.clone(),
                    before,
                    after: before,
                    kept: true,
                });
            }
            (output, ".pdf".to_owned())
        }
        Compress
            if paths.len() == 1
                && first.is_file()
                && matches!(first_ext.as_str(), "jpg" | "jpeg" | "png") =>
        {
            let output = dir.join(format!("result.{first_ext}"));
            pdf::encode_image(first, &output, &first_ext, options.level, job)?;
            (output, format!(".{first_ext}"))
        }
        Compress if paths.len() == 1 && first.is_file() && first_ext == "webp" => {
            use base64::Engine;
            let encoded = webp.ok_or(BAD_INPUT)?;
            if encoded.is_empty() {
                return Ok(Output {
                    path: first.clone(),
                    before,
                    after: before,
                    kept: true,
                });
            }
            if encoded.len() > 44 * 1024 * 1024 {
                return Err(BAD_INPUT);
            }
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(encoded)
                .map_err(|_| BAD_INPUT)?;
            if !is_webp(&bytes) {
                return Err(BAD_INPUT);
            }
            let output = dir.join("result.webp");
            fs::write(&output, bytes).map_err(|_| IO)?;
            (output, ".webp".to_owned())
        }
        Compress => {
            let output = dir.join(format!("result.{}", options.format.extension()));
            archive::compress(paths, dir, &output, options.format, job)?;
            (output, format!(".{}", options.format.extension()))
        }
        _ => return Err(UNSUPPORTED),
    };
    let after = size(&staged, job)?;
    if matches!(op, Compress)
        && paths.len() == 1
        && first.is_file()
        && after >= before
        && suffix == format!(".{first_ext}")
    {
        return Ok(Output {
            path: first.clone(),
            before,
            after: before,
            kept: true,
        });
    }
    let label = if matches!(op, Compress) && paths.len() > 1 {
        format!("{stem} +{}", paths.len() - 1)
    } else {
        stem.to_owned()
    };
    job.check()?;
    let path = move_unique(&staged, parent, &label, &suffix)?;
    (job.progress)(100);
    Ok(Output {
        path,
        before,
        after,
        kept: false,
    })
}

#[tauri::command]
pub async fn file_run(
    state: State<'_, FileJobs>,
    id: String,
    op: Operation,
    paths: Vec<PathBuf>,
    options: Options,
    updates: Channel<u8>,
    webp: Option<String>,
) -> Result<Output> {
    if uuid::Uuid::parse_str(&id).is_err() {
        return Err(BAD_INPUT);
    }
    let active = state.active.clone();
    let serial = state.serial.clone();
    let outputs = state.outputs.clone();
    let created = state.created.clone();
    let cancelled = Arc::new(AtomicBool::new(false));
    {
        let mut map = active.lock().map_err(|_| IO)?;
        if map.contains_key(&id) {
            return Err(BAD_INPUT);
        }
        map.insert(id.clone(), cancelled.clone());
    }
    let result = tauri::async_runtime::spawn_blocking(move || {
        let _slot = serial.lock().map_err(|_| IO)?;
        let job = Job {
            cancelled: &cancelled,
            progress: &|value| {
                let _ = updates.send(value);
            },
        };
        let output = run(op, &paths, options, webp, &job)?;
        remember(&outputs, &created, &output);
        Ok(output)
    })
    .await;
    active.lock().map_err(|_| IO)?.remove(&id);
    result.map_err(|_| IO)?
}

#[tauri::command]
pub fn file_cancel(state: State<'_, FileJobs>, id: String) -> Result<()> {
    if let Some(flag) = state.active.lock().map_err(|_| IO)?.get(&id) {
        flag.store(true, Relaxed);
    }
    Ok(())
}

fn is_webp(bytes: &[u8]) -> bool {
    bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP")
}

#[tauri::command]
pub async fn file_webp_input(path: PathBuf) -> Result<tauri::ipc::Response> {
    tauri::async_runtime::spawn_blocking(move || {
        use std::io::Read;
        validate(&path)?;
        if ext(&path) != "webp" {
            return Err(BAD_INPUT);
        }
        use std::os::windows::fs::MetadataExt;
        if fs::symlink_metadata(&path)
            .map_err(|_| BAD_INPUT)?
            .file_attributes()
            & 0x400
            != 0
        {
            return Err(BAD_INPUT);
        }
        let file = fs::File::open(path).map_err(|_| BAD_INPUT)?;
        let mut bytes = Vec::new();
        file.take(32 * 1024 * 1024 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| BAD_INPUT)?;
        if bytes.len() > 32 * 1024 * 1024 || !is_webp(&bytes) {
            return Err(BAD_INPUT);
        }
        Ok(tauri::ipc::Response::new(bytes))
    })
    .await
    .map_err(|_| IO)?
}

#[tauri::command]
pub async fn file_pick(
    window: tauri::WebviewWindow,
    folder: bool,
    filters: Vec<String>,
    label: String,
) -> Result<Vec<String>> {
    let owner = window.hwnd().map_err(|_| IO)?.0 as isize;
    tauri::async_runtime::spawn_blocking(move || shell::pick(owner, folder, filters, &label))
        .await
        .map_err(|_| IO)?
}

#[tauri::command]
pub fn file_discard(state: State<'_, FileJobs>, paths: Vec<PathBuf>) -> Result<u32> {
    state.discard(&paths)
}

#[tauri::command]
pub fn file_open(state: State<'_, FileJobs>, path: PathBuf, reveal: bool) -> Result<()> {
    if !state.outputs.lock().map_err(|_| IO)?.contains(&path) {
        return Err(BAD_INPUT);
    }
    shell::open(&path, reveal)
}

#[cfg(test)]
fn fixture() -> tempfile::TempDir {
    let parent = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("ui-v13b");
    fs::create_dir_all(&parent).unwrap();
    tempfile::Builder::new()
        .prefix(".test-")
        .tempdir_in(parent)
        .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    // [Claude 2026-12-01] Hapus riwayat + hasil: hanya berkas/folder yang DIBUAT Drop Panels; berkas asli
    // (hasil "kept" menunjuk ke berkas sumber) dan path lain tidak pernah dihapus.
    #[test]
    fn discard_deletes_only_results_created_by_drop_panels() {
        let dir = fixture();
        let file = dir.path().join("report (compressed).pdf");
        let folder = dir.path().join("pages");
        let original = dir.path().join("original.pdf");
        let stranger = dir.path().join("stranger.txt");
        fs::write(&file, "result").unwrap();
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("page-1.jpg"), "jpg").unwrap();
        fs::write(&original, "source").unwrap();
        fs::write(&stranger, "other").unwrap();
        let jobs = FileJobs::default();
        jobs.remember(&Output { path: file.clone(), before: 10, after: 5, kept: false });
        jobs.remember(&Output { path: folder.clone(), before: 10, after: 5, kept: false });
        jobs.remember(&Output { path: original.clone(), before: 10, after: 10, kept: true });
        let deleted = jobs
            .discard(&[file.clone(), folder.clone(), original.clone(), stranger.clone()])
            .unwrap();
        assert_eq!(deleted, 2);
        assert!(!file.exists() && !folder.exists());
        assert!(original.exists() && stranger.exists());
        assert!(jobs.outputs.lock().unwrap().contains(&original));
        assert!(!jobs.outputs.lock().unwrap().contains(&file));
        // Sudah dihapus atau dipindah user: tidak error, tidak dihitung.
        assert_eq!(jobs.discard(&[file]).unwrap(), 0);
    }

    #[test]
    fn moves_without_overwriting_files_or_directories() {
        let dir = fixture();
        for (name, suffix, directory) in [("report", ".pdf", false), ("pages", "", true)] {
            let existing = dir.path().join(format!("{name}{suffix}"));
            let staged = dir.path().join(format!("staged{suffix}"));
            if directory {
                fs::create_dir(&existing).unwrap();
                fs::create_dir(&staged).unwrap();
                fs::write(existing.join("keep"), "original").unwrap();
            } else {
                fs::write(&existing, "original").unwrap();
                fs::write(&staged, "result").unwrap();
            }
            let path = move_unique(&staged, dir.path(), name, suffix).unwrap();
            assert_eq!(
                path.file_name().unwrap(),
                format!("{name} (1){suffix}").as_str()
            );
            assert_eq!(
                fs::read_to_string(if directory {
                    existing.join("keep")
                } else {
                    existing
                })
                .unwrap(),
                "original"
            );
        }
    }
}
