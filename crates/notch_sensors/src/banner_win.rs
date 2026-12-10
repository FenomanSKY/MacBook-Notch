// [Diubah oleh Gemini - 2026-12-09] Sembunyikan Banner Notifikasi Windows (ShowBanner=0 per AUMID + Journal Pemulihan Aman)

use notch_core::guard::write_atomic;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use windows::core::{w, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{ERROR_NO_MORE_ITEMS, WIN32_ERROR};
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, KEY_ENUMERATE_SUB_KEYS, KEY_READ, KEY_SET_VALUE, REG_DWORD,
    REG_VALUE_TYPE,
};

const ROOT: &str = r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings";
const BANNER_VAL: PCWSTR = w!("ShowBanner");
const MAX_DEPTH: usize = 6;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SavedRegVal {
    kind: u32,
    bytes: Vec<u8>,
}

type Journal = BTreeMap<String, Option<SavedRegVal>>;

/// Pengelola aman `ShowBanner=0` Windows dengan pemulihan otomatis saat dimatikan atau keluar.
pub struct BannerSuppressor {
    journal_path: PathBuf,
    active: bool,
    originals: Journal,
}

impl BannerSuppressor {
    pub fn default_path() -> PathBuf {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("MacBookNotch")
            .join("windows-notification-banners.json")
    }

    pub fn new(journal_path: PathBuf) -> Self {
        let mut s = Self {
            journal_path,
            active: false,
            originals: BTreeMap::new(),
        };
        // Pulihkan sisa crash sebelumnya saat startup
        s.restore();
        s
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        if enabled == self.active {
            return;
        }
        if !enabled {
            self.restore();
            return;
        }
        self.apply();
    }

    fn apply(&mut self) {
        let mut subkeys = Vec::new();
        collect_subkeys(ROOT, "", 0, &mut subkeys);
        if subkeys.is_empty() {
            self.active = true;
            return;
        }
        let mut journal = self.originals.clone();
        let mut targets = Vec::new();
        for rel in subkeys {
            if !valid_rel_key(&rel) {
                continue;
            }
            let full = format!("{ROOT}\\{rel}");
            let orig = read_banner_val(&full);
            if orig
                .as_ref()
                .is_some_and(|v| v.kind == REG_DWORD.0 && v.bytes == [0, 0, 0, 0])
            {
                continue;
            }
            journal.entry(rel.clone()).or_insert(orig);
            targets.push(full);
        }
        if let Ok(bytes) = serde_json::to_vec_pretty(&journal) {
            if write_atomic(&self.journal_path, &bytes).is_ok() {
                self.originals = journal;
                for full in targets {
                    set_banner_zero(&full);
                }
                self.active = true;
            }
        }
    }

    pub fn restore(&mut self) {
        self.active = false;
        let Ok(raw) = fs::read_to_string(&self.journal_path) else {
            self.originals.clear();
            return;
        };
        if let Ok(journal) = serde_json::from_str::<Journal>(&raw) {
            for (rel, orig) in journal {
                if !valid_rel_key(&rel) {
                    continue;
                }
                let full = format!("{ROOT}\\{rel}");
                match orig {
                    Some(v) => restore_banner_val(&full, &v),
                    None => delete_banner_val(&full),
                }
            }
        }
        let _ = fs::remove_file(&self.journal_path);
        self.originals.clear();
    }
}

impl Drop for BannerSuppressor {
    fn drop(&mut self) {
        if self.active || Path::new(&self.journal_path).is_file() {
            self.restore();
        }
    }
}

fn valid_rel_key(rel: &str) -> bool {
    !rel.is_empty()
        && !rel.starts_with('\\')
        && !rel.ends_with('\\')
        && !rel.contains("..")
        && rel.len() <= 260
}

fn collect_subkeys(root: &str, prefix: &str, depth: usize, out: &mut Vec<String>) {
    if depth > MAX_DEPTH || out.len() >= 400 {
        return;
    }
    let full = if prefix.is_empty() {
        root.to_string()
    } else {
        format!("{root}\\{prefix}")
    };
    let h_sub = HSTRING::from(&full);
    let mut hkey = HKEY::default();
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(h_sub.as_ptr()), Some(0), KEY_ENUMERATE_SUB_KEYS, &mut hkey) }.is_err() {
        return;
    }
    let mut idx = 0u32;
    let mut children = Vec::new();
    loop {
        let mut buf = [0u16; 260];
        let mut len = buf.len() as u32;
        let err = unsafe {
            RegEnumKeyExW(
                hkey,
                idx,
                Some(PWSTR(buf.as_mut_ptr())),
                &mut len,
                None,
                None,
                None,
                None,
            )
        };
        if err == ERROR_NO_MORE_ITEMS {
            break;
        }
        if err != WIN32_ERROR(0) {
            break;
        }
        let name = String::from_utf16_lossy(&buf[..len as usize]);
        let rel = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}\\{name}")
        };
        children.push(rel);
        idx += 1;
    }
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    for rel in children {
        out.push(rel.clone());
        collect_subkeys(root, &rel, depth + 1, out);
    }
}

fn read_banner_val(full_key: &str) -> Option<SavedRegVal> {
    let h_sub = HSTRING::from(full_key);
    let mut hkey = HKEY::default();
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(h_sub.as_ptr()), Some(0), KEY_READ, &mut hkey) }.is_err() {
        return None;
    }
    let mut kind = REG_VALUE_TYPE::default();
    let mut buf = [0u8; 64];
    let mut len = buf.len() as u32;
    let ok = unsafe {
        RegQueryValueExW(
            hkey,
            BANNER_VAL,
            None,
            Some(&mut kind),
            Some(buf.as_mut_ptr()),
            Some(&mut len),
        )
    }
    .is_ok();
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if ok {
        Some(SavedRegVal {
            kind: kind.0,
            bytes: buf[..len as usize].to_vec(),
        })
    } else {
        None
    }
}

fn set_banner_zero(full_key: &str) {
    let val = SavedRegVal {
        kind: REG_DWORD.0,
        bytes: vec![0, 0, 0, 0],
    };
    restore_banner_val(full_key, &val);
}

fn restore_banner_val(full_key: &str, val: &SavedRegVal) {
    let h_sub = HSTRING::from(full_key);
    let mut hkey = HKEY::default();
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(h_sub.as_ptr()), Some(0), KEY_SET_VALUE, &mut hkey) }.is_err() {
        return;
    }
    unsafe {
        let _ = RegSetValueExW(hkey, BANNER_VAL, Some(0), REG_VALUE_TYPE(val.kind), Some(&val.bytes));
        let _ = RegCloseKey(hkey);
    }
}

fn delete_banner_val(full_key: &str) {
    let h_sub = HSTRING::from(full_key);
    let mut hkey = HKEY::default();
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(h_sub.as_ptr()), Some(0), KEY_SET_VALUE, &mut hkey) }.is_err() {
        return;
    }
    unsafe {
        let _ = RegDeleteValueW(hkey, BANNER_VAL);
        let _ = RegCloseKey(hkey);
    }
}
