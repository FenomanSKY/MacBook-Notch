// [Diubah oleh Gemini - 2026-11-29] Modul v5 Catatan mini & gambar tempelan sesuai CONTRACT.md v5.
use crate::settings::is_valid_hex_color;
use base64::{engine::general_purpose::STANDARD, Engine};
use chrono::Utc;
use image::codecs::png::PngDecoder;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

pub const NOTES_DOC_VERSION: u32 = 1;
pub const MAX_NOTES_JSON_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_NOTES_COUNT: usize = 200;
pub const MAX_IMAGE_BYTES: usize = 5 * 1024 * 1024;
const MAX_IMAGE_B64_CHARS: usize = (MAX_IMAGE_BYTES * 4).div_ceil(3) + 128;
const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteTask {
    pub id: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub done: bool,
    #[serde(default)]
    pub remind_at: Option<u64>,
    #[serde(default)]
    pub reminded: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub created_at: u64,
    #[serde(default)]
    pub updated_at: u64,
    #[serde(default)]
    pub tasks: Vec<NoteTask>,
    #[serde(default)]
    pub images: Vec<String>,
    #[serde(default)]
    pub remind_at: Option<u64>,
    #[serde(default)]
    pub reminded: bool,
}

fn default_version() -> u32 {
    NOTES_DOC_VERSION
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotesDoc {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub updated_at: u64,
    #[serde(default)]
    pub notes: Vec<Note>,
}

impl NotesDoc {
    pub fn empty() -> Self {
        Self {
            version: NOTES_DOC_VERSION,
            updated_at: 0,
            notes: Vec::new(),
        }
    }
}

impl Default for NotesDoc {
    fn default() -> Self {
        Self::empty()
    }
}

/// Validasi ID gambar: hanya UUID standar (`xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx`) atau hex murni (1..=64 karakter).
/// Menolak segala bentuk path traversal, slash, titik, spasi, kurung kurawal, atau titik dua.
pub fn validate_media_id(id: &str) -> Result<&str, String> {
    if id.is_empty() || id.len() > 64 {
        return Err("ID gambar tidak valid (harus uuid atau hex)".to_string());
    }
    if !id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') {
        return Err("ID gambar mengandung karakter terlarang".to_string());
    }
    let is_pure_hex = id.bytes().all(|b| b.is_ascii_hexdigit());
    let is_uuid = uuid::Uuid::parse_str(id).is_ok();
    if is_pure_hex || is_uuid {
        Ok(id)
    } else {
        Err("ID gambar tidak valid (harus uuid atau hex)".to_string())
    }
}

/// Validasi magic bytes + header IHDR PNG serta batas ukuran <= 5 MB.
pub fn validate_png(bytes: &[u8]) -> Result<(), String> {
    if bytes.is_empty() {
        return Err("Data gambar PNG kosong".to_string());
    }
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err("Gambar terlalu besar (maksimal 5 MB)".to_string());
    }
    if bytes.len() < PNG_MAGIC.len() || &bytes[..PNG_MAGIC.len()] != PNG_MAGIC {
        return Err("Format gambar tidak valid (harus PNG)".to_string());
    }
    PngDecoder::new(Cursor::new(bytes))
        .map_err(|_| "Header gambar PNG rusak atau tidak valid".to_string())?;
    Ok(())
}

fn now_ms() -> u64 {
    Utc::now().timestamp_millis().max(0) as u64
}

fn write_atomic(path: &Path, data: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Gagal membuat direktori penyimpanan catatan: {e}"))?;
    }
    let tmp_name = format!(
        "{}.{}.tmp",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("notes"),
        uuid::Uuid::new_v4().simple()
    );
    let tmp_path = path.with_file_name(tmp_name);
    let write_res = (|| -> std::io::Result<()> {
        let mut f = File::create(&tmp_path)?;
        f.write_all(data)?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("Gagal menulis file sementara catatan: {e}"));
    }
    if let Err(e) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("Gagal mengganti file catatan secara atomik: {e}"));
    }
    Ok(())
}

fn parse_valid_doc(bytes: &[u8]) -> Result<NotesDoc, String> {
    if bytes.len() > MAX_NOTES_JSON_BYTES {
        return Err("Catatan terlalu besar".to_string());
    }
    let doc: NotesDoc =
        serde_json::from_slice(bytes).map_err(|e| format!("JSON catatan rusak: {e}"))?;
    if doc.version != NOTES_DOC_VERSION {
        return Err(format!("Versi catatan tidak didukung: {}", doc.version));
    }
    if doc.notes.len() > MAX_NOTES_COUNT {
        return Err("Maksimal 200 catatan".to_string());
    }
    Ok(doc)
}

fn normalize_and_validate_doc(doc: &mut NotesDoc) -> Result<(), String> {
    if doc.version != NOTES_DOC_VERSION {
        return Err(format!("Versi dokumen catatan harus {NOTES_DOC_VERSION}"));
    }
    if doc.notes.len() > MAX_NOTES_COUNT {
        return Err("Maksimal 200 catatan".to_string());
    }
    for note in &mut doc.notes {
        if let Some(ref color) = note.color {
            let trimmed = color.trim();
            if trimmed.is_empty() {
                note.color = None;
            } else if is_valid_hex_color(trimmed) {
                note.color = Some(trimmed.to_string());
            } else {
                return Err(format!("Warna catatan '{}' harus berformat #RRGGBB", color));
            }
        }
        for img_id in &note.images {
            validate_media_id(img_id)?;
        }
    }
    Ok(())
}

pub struct NotesStore {
    data_dir: PathBuf,
    lock: Mutex<()>,
}

impl NotesStore {
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            data_dir,
            lock: Mutex::new(()),
        }
    }

    fn notes_path(&self) -> PathBuf {
        self.data_dir.join("notes.json")
    }

    fn backup_path(&self) -> PathBuf {
        self.data_dir.join("notes.bak.json")
    }

    fn media_dir(&self) -> PathBuf {
        self.data_dir.join("notes-media")
    }

    fn image_path(&self, id: &str) -> Result<PathBuf, String> {
        let valid = validate_media_id(id)?;
        Ok(self.media_dir().join(format!("{valid}.png")))
    }

    /// Muat `notes.json`; bawaan kosong bila belum ada; pulihkan dari `notes.bak.json` bila rusak.
    pub fn load(&self) -> Result<NotesDoc, String> {
        let _guard = self.lock.lock().map_err(|_| "Lock catatan terganggu")?;
        let main_path = self.notes_path();
        let bak_path = self.backup_path();

        match fs::read(&main_path) {
            Ok(bytes) => match parse_valid_doc(&bytes) {
                Ok(doc) => Ok(doc),
                Err(err) => {
                    eprintln!("[notes] notes.json rusak ({err}), mencoba pulihkan dari notes.bak.json");
                    self.recover_from_backup(&bak_path, &main_path)
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if bak_path.is_file() {
                    self.recover_from_backup(&bak_path, &main_path)
                } else {
                    Ok(NotesDoc::empty())
                }
            }
            Err(e) => {
                eprintln!("[notes] gagal membaca notes.json ({e}), mencoba pulihkan dari notes.bak.json");
                self.recover_from_backup(&bak_path, &main_path)
            }
        }
    }

    fn recover_from_backup(&self, bak_path: &Path, main_path: &Path) -> Result<NotesDoc, String> {
        let bak_bytes = fs::read(bak_path)
            .map_err(|e| format!("Catatan rusak dan cadangan tidak tersedia: {e}"))?;
        let doc = parse_valid_doc(&bak_bytes)
            .map_err(|e| format!("Cadangan catatan juga rusak: {e}"))?;
        // Pulihkan notes.json dari cadangan secara atomik (best effort).
        let _ = write_atomic(main_path, &bak_bytes);
        Ok(doc)
    }

    /// Simpan dokumen catatan secara atomik dengan cadangan `notes.bak.json` dan bersihkan gambar yatim.
    pub fn save(&self, mut doc: NotesDoc) -> Result<u64, String> {
        let _guard = self.lock.lock().map_err(|_| "Lock catatan terganggu")?;
        let saved_at = now_ms();
        doc.updated_at = saved_at;
        normalize_and_validate_doc(&mut doc)?;

        let mut encoded = serde_json::to_vec_pretty(&doc)
            .map_err(|e| format!("Gagal serialisasi catatan: {e}"))?;
        if encoded.len() > MAX_NOTES_JSON_BYTES {
            encoded = serde_json::to_vec(&doc)
                .map_err(|e| format!("Gagal serialisasi catatan: {e}"))?;
            if encoded.len() > MAX_NOTES_JSON_BYTES {
                return Err("Catatan terlalu besar".to_string());
            }
        }

        let main_path = self.notes_path();
        let bak_path = self.backup_path();

        // Simpan salinan cadangan dari notes.json lama yang masih valid sebelum menimpa.
        let mut backed_up_existing = false;
        if let Ok(existing) = fs::read(&main_path) {
            if parse_valid_doc(&existing).is_ok() {
                write_atomic(&bak_path, &existing)?;
                backed_up_existing = true;
            }
        }

        write_atomic(&main_path, &encoded)?;

        // Jika belum ada cadangan sama sekali (simpan pertama kali), buat cadangan awal.
        if !backed_up_existing && !bak_path.exists() {
            let _ = write_atomic(&bak_path, &encoded);
        }

        self.cleanup_orphan_images_locked(&doc);
        Ok(saved_at)
    }

    /// Bersihkan gambar yatim saat startup bila `notes.json` valid tersedia.
    pub fn cleanup_orphans_on_start(&self) {
        let Ok(_guard) = self.lock.lock() else {
            return;
        };
        let main_path = self.notes_path();
        let Ok(bytes) = fs::read(&main_path) else {
            return;
        };
        if let Ok(doc) = parse_valid_doc(&bytes) {
            self.cleanup_orphan_images_locked(&doc);
        }
    }

    fn cleanup_orphan_images_locked(&self, doc: &NotesDoc) {
        let media_dir = self.media_dir();
        let Ok(entries) = fs::read_dir(&media_dir) else {
            return;
        };
        let referenced: HashSet<&str> = doc
            .notes
            .iter()
            .flat_map(|n| n.images.iter().map(String::as_str))
            .collect();
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let is_png = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("png"));
            if !is_png {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if validate_media_id(stem).is_ok() && !referenced.contains(stem) {
                let _ = fs::remove_file(&path);
            }
        }
    }

    /// Simpan gambar PNG base64 ke `notes-media/<uuid>.png` setelah memvalidasi magic bytes & ukuran <= 5 MB.
    pub fn image_put(&self, png_base64: &str) -> Result<String, String> {
        let trimmed = png_base64.trim();
        let payload = trimmed
            .strip_prefix("data:image/png;base64,")
            .unwrap_or(trimmed);
        if payload.is_empty() {
            return Err("Data gambar PNG kosong".to_string());
        }
        if payload.len() > MAX_IMAGE_B64_CHARS {
            return Err("Gambar terlalu besar (maksimal 5 MB)".to_string());
        }
        let bytes = STANDARD
            .decode(payload)
            .map_err(|e| format!("Base64 gambar tidak valid: {e}"))?;
        validate_png(&bytes)?;

        let id = uuid::Uuid::new_v4().to_string();
        let target = self.image_path(&id)?;
        let _guard = self.lock.lock().map_err(|_| "Lock catatan terganggu")?;
        write_atomic(&target, &bytes)?;
        Ok(id)
    }

    /// Baca gambar `notes-media/<id>.png` sebagai data URL `data:image/png;base64,...`.
    pub fn image_get(&self, id: &str) -> Result<String, String> {
        let path = self.image_path(id)?;
        let _guard = self.lock.lock().map_err(|_| "Lock catatan terganggu")?;
        let bytes = fs::read(&path).map_err(|e| format!("Gagal membaca gambar catatan: {e}"))?;
        validate_png(&bytes)?;
        Ok(format!("data:image/png;base64,{}", STANDARD.encode(&bytes)))
    }

    /// Hapus daftar gambar `notes-media/<id>.png` (validasi seluruh ID lebih dulu).
    pub fn image_delete(&self, ids: &[String]) -> Result<(), String> {
        let mut paths = Vec::with_capacity(ids.len());
        for id in ids {
            paths.push(self.image_path(id)?);
        }
        let _guard = self.lock.lock().map_err(|_| "Lock catatan terganggu")?;
        for path in paths {
            match fs::remove_file(&path) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("Gagal menghapus gambar catatan: {e}")),
            }
        }
        Ok(())
    }
}

#[tauri::command]
pub async fn notes_load(app: AppHandle) -> Result<NotesDoc, String> {
    tokio::task::spawn_blocking(move || app.state::<NotesStore>().load())
        .await
        .map_err(|e| format!("Gagal memuat catatan: {e}"))?
}

#[tauri::command]
pub async fn notes_save(app: AppHandle, doc: NotesDoc) -> Result<u64, String> {
    tokio::task::spawn_blocking(move || app.state::<NotesStore>().save(doc))
        .await
        .map_err(|e| format!("Gagal menyimpan catatan: {e}"))?
}

#[tauri::command]
pub async fn notes_image_put(app: AppHandle, png_base64: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || app.state::<NotesStore>().image_put(&png_base64))
        .await
        .map_err(|e| format!("Gagal menyimpan gambar catatan: {e}"))?
}

#[tauri::command]
pub async fn notes_image_get(app: AppHandle, id: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || app.state::<NotesStore>().image_get(&id))
        .await
        .map_err(|e| format!("Gagal mengambil gambar catatan: {e}"))?
}

#[tauri::command]
pub async fn notes_image_delete(app: AppHandle, ids: Vec<String>) -> Result<(), String> {
    tokio::task::spawn_blocking(move || app.state::<NotesStore>().image_delete(&ids))
        .await
        .map_err(|e| format!("Gagal menghapus gambar catatan: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{codecs::png::PngEncoder, ColorType, ImageEncoder};

    fn make_temp_store() -> (PathBuf, NotesStore) {
        let dir = std::env::temp_dir().join(format!("glass-notes-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let store = NotesStore::new(dir.clone());
        (dir, store)
    }

    fn sample_png_bytes(w: u32, h: u32) -> Vec<u8> {
        let pixels = vec![200u8; (w * h * 4) as usize];
        let mut out = Vec::new();
        PngEncoder::new(&mut out)
            .write_image(&pixels, w, h, ColorType::Rgba8.into())
            .unwrap();
        out
    }

    fn sample_note(id: &str, title: &str, images: Vec<String>) -> Note {
        Note {
            id: id.to_string(),
            title: title.to_string(),
            body: "baris 1\nbaris 2".to_string(),
            pinned: true,
            color: Some("#25D366".to_string()),
            created_at: 1_795_726_000_000,
            updated_at: 1_795_726_018_000,
            tasks: vec![NoteTask {
                id: "t1".to_string(),
                text: "Beli susu".to_string(),
                done: false,
                remind_at: Some(1_795_730_000_000),
                reminded: false,
            }],
            images,
            remind_at: None,
            reminded: false,
        }
    }

    #[test]
    fn notes_roundtrip_images_and_orphan_cleanup() {
        let (dir, store) = make_temp_store();

        // Awal kosong bila belum ada file.
        let initial = store.load().unwrap();
        assert_eq!(initial.version, 1);
        assert!(initial.notes.is_empty());

        // Simpan dua gambar PNG: satu dirujuk, satu yatim.
        let png_b64 = STANDARD.encode(sample_png_bytes(4, 4));
        let keep_id = store.image_put(&png_b64).unwrap();
        let orphan_id = store
            .image_put(&format!("data:image/png;base64,{png_b64}"))
            .unwrap();
        assert!(validate_media_id(&keep_id).is_ok());

        // Ambil gambar sebagai data URL.
        let data_url = store.image_get(&keep_id).unwrap();
        assert!(data_url.starts_with("data:image/png;base64,"));

        // Simpan catatan yang hanya merujuk keep_id -> orphan_id harus dibersihkan.
        let doc = NotesDoc {
            version: 1,
            updated_at: 0,
            notes: vec![sample_note("n1", "Belanja", vec![keep_id.clone()])],
        };
        let saved_at = store.save(doc.clone()).unwrap();
        assert!(saved_at > 0);
        assert!(store.image_get(&keep_id).is_ok());
        assert!(store.image_get(&orphan_id).is_err());

        // Muat ulang dan pastikan JSON camelCase sesuai kontrak.
        let loaded = store.load().unwrap();
        assert_eq!(loaded.version, 1);
        assert_eq!(loaded.updated_at, saved_at);
        assert_eq!(loaded.notes.len(), 1);
        assert_eq!(loaded.notes[0].title, "Belanja");
        assert_eq!(loaded.notes[0].body, "baris 1\nbaris 2");
        assert_eq!(loaded.notes[0].tasks[0].text, "Beli susu");

        let v = serde_json::to_value(&loaded).unwrap();
        assert_eq!(v["version"], 1);
        assert_eq!(v["updatedAt"], saved_at);
        assert_eq!(v["notes"][0]["createdAt"], 1_795_726_000_000_u64);
        assert_eq!(v["notes"][0]["tasks"][0]["remindAt"], 1_795_730_000_000_u64);

        // Hapus gambar eksplisit (termasuk id yang sudah tidak ada tidak error).
        store
            .image_delete(&[keep_id.clone(), orphan_id])
            .unwrap();
        assert!(store.image_get(&keep_id).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn notes_recovers_from_backup_when_json_is_corrupted() {
        let (dir, store) = make_temp_store();

        let doc_v1 = NotesDoc {
            version: 1,
            updated_at: 0,
            notes: vec![sample_note("n1", "Versi Pertama", vec![])],
        };
        store.save(doc_v1).unwrap();

        let doc_v2 = NotesDoc {
            version: 1,
            updated_at: 0,
            notes: vec![sample_note("n1", "Versi Kedua", vec![])],
        };
        store.save(doc_v2).unwrap();

        // Rusak notes.json -> load() harus memulihkan dari notes.bak.json (Versi Pertama).
        fs::write(dir.join("notes.json"), b"{ corrupted json !!!").unwrap();
        let recovered = store.load().unwrap();
        assert_eq!(recovered.notes.len(), 1);
        assert_eq!(recovered.notes[0].title, "Versi Pertama");

        // Setelah pulih, notes.json sendiri ikut dipulihkan sehingga baca ulang tetap sukses.
        let reloaded = store.load().unwrap();
        assert_eq!(reloaded.notes[0].title, "Versi Pertama");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_path_traversal_ids_everywhere() {
        let (dir, store) = make_temp_store();
        for bad in [
            "",
            "../notes",
            "..\\notes",
            "a/b",
            "a\\b",
            "deadbeef.png",
            "deadbeef\0",
            "{550e8400-e29b-41d4-a716-446655440000}",
            "urn:uuid:550e8400-e29b-41d4-a716-446655440000",
            "not-hex-zzzz",
            "C:\\Windows\\win.ini",
        ] {
            assert!(validate_media_id(bad).is_err(), "harus ditolak: {bad:?}");
            assert!(store.image_get(bad).is_err(), "image_get: {bad:?}");
            assert!(
                store.image_delete(&[bad.to_string()]).is_err(),
                "image_delete: {bad:?}"
            );
            let bad_doc = NotesDoc {
                version: 1,
                updated_at: 0,
                notes: vec![sample_note("n1", "Bad", vec![bad.to_string()])],
            };
            assert!(store.save(bad_doc).is_err(), "save: {bad:?}");
        }

        // UUID & hex murni harus diterima.
        assert!(validate_media_id("550e8400-e29b-41d4-a716-446655440000").is_ok());
        assert!(validate_media_id("0123456789abcdefABCDEF").is_ok());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_fake_png_and_enforces_size_and_count_limits() {
        let (dir, store) = make_temp_store();

        // Teks biasa, JPEG palsu, dan PNG hanya magic bytes tanpa IHDR harus ditolak.
        for fake in [
            b"bukan gambar png".as_slice(),
            b"\xFF\xD8\xFF\xE0\x00\x10JFIF".as_slice(),
            b"\x89PNG\r\n\x1a\n".as_slice(),
            b"\x89PNG\r\n\x1a\nFAKECORRUPT".as_slice(),
        ] {
            let b64 = STANDARD.encode(fake);
            assert!(store.image_put(&b64).is_err());
        }

        // Batas 200 catatan.
        let too_many = NotesDoc {
            version: 1,
            updated_at: 0,
            notes: (0..=MAX_NOTES_COUNT)
                .map(|i| sample_note(&format!("n{i}"), "Judul", vec![]))
                .collect(),
        };
        assert!(store.save(too_many).is_err());

        // Batas 2 MB notes.json -> pesan persis "Catatan terlalu besar".
        let big_body = "A".repeat(MAX_NOTES_JSON_BYTES + 1024);
        let mut big_note = sample_note("big", "Besar", vec![]);
        big_note.body = big_body;
        let big_doc = NotesDoc {
            version: 1,
            updated_at: 0,
            notes: vec![big_note],
        };
        let err = store.save(big_doc).unwrap_err();
        assert_eq!(err, "Catatan terlalu besar");

        let _ = fs::remove_dir_all(&dir);
    }
}
