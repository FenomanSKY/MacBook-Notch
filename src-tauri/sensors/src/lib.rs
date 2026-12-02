//! glass_sensors — sensor Windows untuk Glass Island (media GSMTC, sesi audio, token AI).
//! Kerangka & tanda tangan publik oleh [Claude] 2026-11-28 (kontrak: ../../CONTRACT.md).
//! Gemini B mengisi implementasi; TANDA TANGAN PUBLIK DAN STRUCT TIDAK BOLEH DIUBAH tanpa persetujuan Claude
//! (app crate `src-tauri` milik Gemini A memanggil fungsi-fungsi ini).
//!
//! Semua fungsi blocking & aman dipanggil dari thread worker biasa (inisialisasi COM/WinRT sendiri per thread).
// [Diubah oleh Gemini - 2026-11-28] Tambah modul privat `com` untuk inisialisasi COM/WinRT per thread.
// [Diubah oleh Gemini - 2026-11-29] Tambah modul v4 `network` dan `notify` + re-export tipe publik v4.

pub mod audio;
pub mod beat;
mod com;
pub mod media;
pub mod network;
pub mod notify;
pub mod tokens;

pub use audio::AudioSession;
pub use media::{MediaAction, MediaState, SourceKind};
pub use network::{NetworkMonitor, NetworkStats};
pub use notify::{NotificationItem, NotificationWatcher};
pub use tokens::{Price, TokenConfig, TokenReport, TokenTracker};

pub type Result<T> = std::result::Result<T, String>;
