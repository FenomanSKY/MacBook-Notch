// [Diubah oleh Gemini - 2026-12-08] Pemantau Clipboard Teks Win32 Sadar Privasi Password Manager

use windows::core::w;
use windows::Win32::Foundation::{HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber,
    IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};

const CF_UNICODETEXT_ID: u32 = 13;

pub struct ClipboardMonitor {
    last_seq: u32,
    fmt_exclude_monitor: u32,
    fmt_can_history: u32,
}

impl Default for ClipboardMonitor {
    fn default() -> Self {
        let fmt_exclude_monitor =
            unsafe { RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing")) };
        let fmt_can_history =
            unsafe { RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory")) };
        let last_seq = unsafe { GetClipboardSequenceNumber() };
        Self {
            last_seq,
            fmt_exclude_monitor,
            fmt_can_history,
        }
    }
}

impl ClipboardMonitor {
    /// Mengembalikan teks baru hanya jika urutan clipboard berubah DAN bukan konten sensitif password manager.
    pub fn poll_new_text(&mut self) -> Option<String> {
        let seq = unsafe { GetClipboardSequenceNumber() };
        if seq == self.last_seq {
            return None;
        }
        self.last_seq = seq;

        if unsafe { IsClipboardFormatAvailable(CF_UNICODETEXT_ID).is_err() } {
            return None;
        }
        if self.fmt_exclude_monitor != 0
            && unsafe { IsClipboardFormatAvailable(self.fmt_exclude_monitor).is_ok() }
        {
            return None;
        }

        unsafe {
            if OpenClipboard(None).is_err() {
                return None;
            }
            let result = (|| {
                if self.fmt_can_history != 0
                    && IsClipboardFormatAvailable(self.fmt_can_history).is_ok()
                {
                    if let Ok(h) = GetClipboardData(self.fmt_can_history) {
                        let ptr = GlobalLock(HGLOBAL(h.0)) as *const u32;
                        if !ptr.is_null() {
                            let allow = *ptr;
                            let _ = GlobalUnlock(HGLOBAL(h.0));
                            if allow == 0 {
                                return None;
                            }
                        }
                    }
                }
                let h = GetClipboardData(CF_UNICODETEXT_ID).ok()?;
                let ptr = GlobalLock(HGLOBAL(h.0)) as *const u16;
                if ptr.is_null() {
                    return None;
                }
                let mut len = 0usize;
                while len < 4096 && *ptr.add(len) != 0 {
                    len += 1;
                }
                let slice = std::slice::from_raw_parts(ptr, len);
                let text = String::from_utf16_lossy(slice);
                let _ = GlobalUnlock(HGLOBAL(h.0));
                Some(text)
            })();
            let _ = CloseClipboard();
            result
        }
    }
}

/// Menyalin teks ke clipboard Windows (digunakan tombol Salin Ulang di halaman Alat).
pub fn copy_text_to_clipboard(text: &str) -> bool {
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    wide.push(0);
    let bytes = wide.len() * std::mem::size_of::<u16>();

    unsafe {
        let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, bytes) else {
            return false;
        };
        let dst = GlobalLock(hmem) as *mut u16;
        if dst.is_null() {
            return false;
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), dst, wide.len());
        let _ = GlobalUnlock(hmem);

        if OpenClipboard(None).is_err() {
            return false;
        }
        let _ = EmptyClipboard();
        let ok = SetClipboardData(CF_UNICODETEXT_ID, Some(HANDLE(hmem.0))).is_ok();
        let _ = CloseClipboard();
        ok
    }
}
