//! Penerima drag-drop file milik Glass Island sendiri.
//!
//! Kenapa tidak memakai penerima bawaan wry: jendela teratas WebView2 (`Chrome_RenderWidgetHostHWND`)
//! milik proses msedgewebview2 dan tidak punya penerima, jadi OLE naik ke induknya. Di sana penerima
//! WebView2 (external drop dimatikan wry) bisa menggantikan penerima wry, sehingga kursor menjadi X
//! (diuji dengan drag nyata 2026-11-30). Modul ini memasang ulang penerima sendiri di semua jendela
//! Glass Island (termasuk anak milik msedgewebview2) setiap kali tombol mouse mulai ditekan, lalu meneruskan event ke UI dengan bentuk
//! yang sama dengan `FileDrop` di `src/backend.ts`.

use serde::Serialize;

/// Nama event ke UI (didengar `backend.onFileDrop`).
pub const FILE_DROP_EVENT: &str = "gi-file-drop";

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Position {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum FileDropPayload {
    Enter { position: Position, paths: Vec<String> },
    Over { position: Position },
    Drop { position: Position, paths: Vec<String> },
    Leave,
}

pub const EFFECT_NONE: u32 = 0;
pub const EFFECT_COPY: u32 = 1;
pub const EFFECT_LINK: u32 = 4;

/// Efek kursor: yang disimpan hanya path, jadi pakai "salin" (sumber tidak diubah); bila sumber
/// tidak mengizinkan salin, pakai "tautan"; selain itu tolak.
pub fn pick_effect(allowed: u32) -> u32 {
    if allowed & EFFECT_COPY != 0 {
        EFFECT_COPY
    } else if allowed & EFFECT_LINK != 0 {
        EFFECT_LINK
    } else {
        EFFECT_NONE
    }
}

#[cfg(windows)]
pub use native::{ensure_registered, spawn_initial_registration};

#[cfg(windows)]
mod native {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use std::ptr;
    use tauri::{AppHandle, Emitter, Manager};
    use windows::core::{implement, w, Ref, Result as WinResult, BOOL};
    use windows::Win32::Foundation::{HWND, LPARAM, POINT, POINTL};
    use windows::Win32::Graphics::Gdi::ScreenToClient;
    use windows::Win32::System::Com::{IDataObject, DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL};
    use windows::Win32::System::Ole::{
        RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop, CF_HDROP, DROPEFFECT, IDropTarget,
        IDropTarget_Impl,
    };
    use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
    use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
    use windows::Win32::UI::WindowsAndMessaging::{EnumChildWindows, GetPropW};

    thread_local! {
        /// hwnd -> (nilai prop OLE setelah kita mendaftar, penerima). Hanya disentuh di thread utama.
        static TARGETS: RefCell<HashMap<isize, (isize, IDropTarget)>> = RefCell::new(HashMap::new());
    }

    #[implement(IDropTarget)]
    struct GiDropTarget {
        app: AppHandle,
        root: HWND,
        valid: Cell<bool>,
        effect: Cell<u32>,
    }

    impl GiDropTarget {
        fn client(&self, pt: &POINTL) -> Position {
            let mut point = POINT { x: pt.x, y: pt.y };
            let _ = unsafe { ScreenToClient(self.root, &mut point) };
            Position { x: point.x as f64, y: point.y as f64 }
        }

        fn emit(&self, payload: FileDropPayload) {
            let _ = self.app.emit_to("main", FILE_DROP_EVENT, payload);
        }
    }

    fn paths_of(data: &Ref<'_, IDataObject>) -> Vec<String> {
        let Some(data) = data.as_ref() else { return Vec::new() };
        let format = FORMATETC {
            cfFormat: CF_HDROP.0,
            ptd: ptr::null_mut(),
            dwAspect: DVASPECT_CONTENT.0,
            lindex: -1,
            tymed: TYMED_HGLOBAL.0 as u32,
        };
        let mut paths = Vec::new();
        unsafe {
            let Ok(mut medium) = data.GetData(&format) else { return paths };
            let hdrop = HDROP(medium.u.hGlobal.0 as _);
            let count = DragQueryFileW(hdrop, 0xFFFF_FFFF, None);
            for i in 0..count {
                let len = DragQueryFileW(hdrop, i, None) as usize;
                let mut buf = vec![0u16; len + 1];
                DragQueryFileW(hdrop, i, Some(&mut buf));
                paths.push(OsString::from_wide(&buf[..len]).to_string_lossy().into_owned());
            }
            ReleaseStgMedium(&mut medium);
        }
        paths
    }

    #[allow(non_snake_case)]
    impl IDropTarget_Impl for GiDropTarget_Impl {
        fn DragEnter(
            &self,
            data: Ref<'_, IDataObject>,
            _keys: MODIFIERKEYS_FLAGS,
            pt: &POINTL,
            effect: *mut DROPEFFECT,
        ) -> WinResult<()> {
            let paths = paths_of(&data);
            let allowed = unsafe { effect.as_ref() }.map_or(0, |e| e.0);
            let chosen = if paths.is_empty() { EFFECT_NONE } else { pick_effect(allowed) };
            self.valid.set(chosen != EFFECT_NONE);
            self.effect.set(chosen);
            if let Some(out) = unsafe { effect.as_mut() } {
                *out = DROPEFFECT(chosen);
            }
            if self.valid.get() {
                self.emit(FileDropPayload::Enter { position: self.client(pt), paths });
            }
            Ok(())
        }

        fn DragOver(&self, _keys: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> WinResult<()> {
            if let Some(out) = unsafe { effect.as_mut() } {
                *out = DROPEFFECT(self.effect.get());
            }
            if self.valid.get() {
                self.emit(FileDropPayload::Over { position: self.client(pt) });
            }
            Ok(())
        }

        fn DragLeave(&self) -> WinResult<()> {
            if self.valid.replace(false) {
                self.emit(FileDropPayload::Leave);
            }
            Ok(())
        }

        fn Drop(
            &self,
            data: Ref<'_, IDataObject>,
            _keys: MODIFIERKEYS_FLAGS,
            pt: &POINTL,
            effect: *mut DROPEFFECT,
        ) -> WinResult<()> {
            let paths = paths_of(&data);
            if let Some(out) = unsafe { effect.as_mut() } {
                *out = DROPEFFECT(if self.valid.get() && !paths.is_empty() { self.effect.get() } else { EFFECT_NONE });
            }
            if self.valid.replace(false) {
                self.emit(FileDropPayload::Drop { position: self.client(pt), paths });
            }
            Ok(())
        }
    }

    fn prop(hwnd: HWND) -> isize {
        unsafe { GetPropW(hwnd, w!("OleDropTargetInterface")) }.0 as isize
    }

    /// Pasang penerima di jendela utama dan semua anaknya yang milik proses ini. Harus dipanggil di
    /// thread utama (STA jendela). Jendela yang penerimanya masih milik kita dilewati.
    pub fn ensure_registered(window: &tauri::WebviewWindow) {
        let Ok(root) = window.hwnd() else { return };
        let root = HWND(root.0 as _);
        let mut candidates = vec![root];
        {
            let mut collect = |hwnd: HWND| candidates.push(hwnd);
            let mut callback: &mut dyn FnMut(HWND) = &mut collect;
            unsafe extern "system" fn each(hwnd: HWND, lparam: LPARAM) -> BOOL {
                let callback = unsafe { &mut *(lparam.0 as *mut &mut dyn FnMut(HWND)) };
                callback(hwnd);
                true.into()
            }
            let lparam = LPARAM(&mut callback as *mut &mut dyn FnMut(HWND) as isize);
            let _ = unsafe { EnumChildWindows(Some(root), Some(each), lparam) };
        }
        let app = window.app_handle().clone();
        TARGETS.with(|targets| {
            let mut targets = targets.borrow_mut();
            targets.retain(|hwnd, _| candidates.iter().any(|c| c.0 as isize == *hwnd));
            for hwnd in candidates {
                // Termasuk jendela msedgewebview2 (seperti wry): OLE memakai penerima terdekat dari
                // jendela di bawah kursor, jadi penerima kita harus ada di setiap tingkat.
                let key = hwnd.0 as isize;
                let current = prop(hwnd);
                if current != 0 && targets.get(&key).is_some_and(|(mine, _)| *mine == current) {
                    continue;
                }
                let target: IDropTarget =
                    GiDropTarget { app: app.clone(), root, valid: Cell::new(false), effect: Cell::new(0) }.into();
                let _ = unsafe { RevokeDragDrop(hwnd) };
                if unsafe { RegisterDragDrop(hwnd, &target) }.is_ok() {
                    targets.insert(key, (prop(hwnd), target));
                }
            }
        });
    }

    /// Pendaftaran awal setelah WebView2 selesai membuat jendelanya.
    pub fn spawn_initial_registration(app: AppHandle) {
        std::thread::spawn(move || {
            for delay in [1500u64, 4000, 10000] {
                std::thread::sleep(std::time::Duration::from_millis(delay));
                if let Some(window) = app.get_webview_window("main") {
                    let owner = window.clone();
                    let _ = window.run_on_main_thread(move || ensure_registered(&owner));
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payload_matches_ui_file_drop_shape() {
        let enter = FileDropPayload::Enter { position: Position { x: 10.0, y: 4.0 }, paths: vec!["C:\\a.txt".into()] };
        assert_eq!(
            serde_json::to_value(&enter).unwrap(),
            serde_json::json!({"type": "enter", "position": {"x": 10.0, "y": 4.0}, "paths": ["C:\\a.txt"]})
        );
        let over = FileDropPayload::Over { position: Position { x: 1.0, y: 2.0 } };
        assert_eq!(serde_json::to_value(&over).unwrap(), serde_json::json!({"type": "over", "position": {"x": 1.0, "y": 2.0}}));
        assert_eq!(serde_json::to_value(FileDropPayload::Leave).unwrap(), serde_json::json!({"type": "leave"}));
        let drop = FileDropPayload::Drop { position: Position { x: 0.0, y: 0.0 }, paths: vec![] };
        assert_eq!(serde_json::to_value(&drop).unwrap()["type"], "drop");
    }

    #[test]
    fn effect_prefers_copy_then_link_never_move() {
        assert_eq!(pick_effect(1 | 2 | 4), EFFECT_COPY);
        assert_eq!(pick_effect(2 | 4), EFFECT_LINK);
        assert_eq!(pick_effect(2), EFFECT_NONE); // hanya "pindah": tolak, file sumber tidak boleh hilang
        assert_eq!(pick_effect(0), EFFECT_NONE);
    }
}
