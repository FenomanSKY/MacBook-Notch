// [Diubah oleh Gemini - 2026-11-29] Integrasi shelf dengan Explorer, WIC dan OLE.
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{codecs::png::PngEncoder, ColorType, ImageEncoder};
use std::collections::HashMap;
use std::ffi::OsStr;
use std::mem::{size_of, size_of_val};
use std::os::windows::{ffi::OsStrExt, process::CommandExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{LazyLock, Mutex};
use windows::core::{Error, Result as WinResult, PCWSTR};
use windows::Win32::Foundation::{GlobalFree, HWND, RPC_E_CHANGED_MODE};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppRGBA, IWICImagingFactory,
    WICBitmapInterpolationModeFant, WICConvertBitmapSource,
};
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, IDataObject, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED, DVASPECT_CONTENT, FORMATETC, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Ole::{
    OleInitialize, OleUninitialize, CF_HDROP, DROPEFFECT_COPY, DROPEFFECT_MOVE,
};
use windows::Win32::UI::Shell::{
    SHCreateDataObject, SHDoDragDrop, SHGetFileInfoW, DROPFILES, SHFILEINFOW, SHGFI_ICON,
    SHGFI_LARGEICON, SHGFI_USEFILEATTRIBUTES,
};
use windows::Win32::UI::WindowsAndMessaging::DestroyIcon;

pub fn reveal(path: &Path) -> Result<(), String> {
    // file_path sudah memeriksa prefix, kutip dan NUL. Kutip path secara eksplisit
    // karena Explorer punya parser /select, sendiri (termasuk path berkoma).
    let mut selection = std::ffi::OsString::from("/select,\"");
    selection.push(path);
    selection.push("\"");
    Command::new("explorer.exe")
        .raw_arg(selection)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Gagal membuka Explorer: {e}"))
}

pub fn icon(path: &Path, dir: bool) -> Option<String> {
    static ICONS: LazyLock<Mutex<HashMap<String, String>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    let kind = if dir {
        "folder".to_string()
    } else if let Some(ext) = path.extension().filter(|ext| !ext.is_empty()) {
        format!("file.{}", ext.to_string_lossy().to_lowercase())
    } else {
        "file".to_string()
    };
    let mut cache = ICONS.lock().ok()?;
    if let Some(url) = cache.get(&kind) {
        return Some(url.clone());
    }
    let url = type_icon(&kind, dir)?;
    cache.insert(kind, url.clone());
    Some(url)
}

fn type_icon(kind: &str, dir: bool) -> Option<String> {
    let name: Vec<_> = OsStr::new(kind).encode_wide().chain(Some(0)).collect();
    let attr = if dir {
        FILE_ATTRIBUTE_DIRECTORY
    } else {
        FILE_ATTRIBUTE_NORMAL
    };
    // SHGFI_USEFILEATTRIBUTES meminta ikon tipe tanpa membuka file asli.
    unsafe {
        let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        if init.is_err() && init != RPC_E_CHANGED_MODE {
            return None;
        }
        let pixels = (|| {
            let mut info = SHFILEINFOW::default();
            if SHGetFileInfoW(
                PCWSTR(name.as_ptr()),
                attr,
                Some(&mut info),
                size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_LARGEICON | SHGFI_USEFILEATTRIBUTES,
            ) == 0
            {
                return None;
            }
            let pixels = (|| {
                let factory: IWICImagingFactory =
                    CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
                let bitmap = factory.CreateBitmapFromHICON(info.hIcon).ok()?;
                let scaler = factory.CreateBitmapScaler().ok()?;
                scaler
                    .Initialize(&bitmap, 32, 32, WICBitmapInterpolationModeFant)
                    .ok()?;
                let rgba = WICConvertBitmapSource(&GUID_WICPixelFormat32bppRGBA, &scaler).ok()?;
                let mut pixels = [0; 32 * 32 * 4];
                rgba.CopyPixels(std::ptr::null(), 32 * 4, &mut pixels)
                    .ok()?;
                Some(pixels)
            })();
            let _ = DestroyIcon(info.hIcon);
            pixels
        })();
        if init.is_ok() {
            CoUninitialize();
        }
        let mut png = Vec::new();
        PngEncoder::new(&mut png)
            .write_image(&pixels?, 32, 32, ColorType::Rgba8.into())
            .ok()?;
        Some(format!("data:image/png;base64,{}", STANDARD.encode(png)))
    }
}

fn wide_paths(paths: &[PathBuf]) -> Vec<u16> {
    paths
        .iter()
        .flat_map(|p| p.as_os_str().encode_wide().chain(Some(0)))
        .chain(Some(0))
        .collect()
}

fn drag_data(paths: &[PathBuf]) -> WinResult<IDataObject> {
    let names = wide_paths(paths);
    let header = DROPFILES {
        pFiles: size_of::<DROPFILES>() as u32,
        fWide: true.into(),
        ..Default::default()
    };
    let format = FORMATETC {
        cfFormat: CF_HDROP.0,
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
        ..Default::default()
    };
    // DROPFILES diikuti daftar UTF-16 berakhir dua NUL. SetData mengambil
    // kepemilikan HGLOBAL hanya saat berhasil.
    unsafe {
        let data: IDataObject = SHCreateDataObject(None, None, None)?;
        let mem = GlobalAlloc(
            GMEM_MOVEABLE,
            size_of::<DROPFILES>() + size_of_val(names.as_slice()),
        )?;
        let ptr = GlobalLock(mem).cast::<u8>();
        if ptr.is_null() {
            let error = Error::from_thread();
            let _ = GlobalFree(Some(mem));
            return Err(error);
        }
        ptr.cast::<DROPFILES>().write(header);
        std::ptr::copy_nonoverlapping(
            names.as_ptr(),
            ptr.add(size_of::<DROPFILES>()).cast::<u16>(),
            names.len(),
        );
        let _ = GlobalUnlock(mem);
        let medium = STGMEDIUM {
            tymed: format.tymed,
            u: STGMEDIUM_0 { hGlobal: mem },
            ..Default::default()
        };
        if let Err(e) = data.SetData(&format, &medium, true) {
            let _ = GlobalFree(Some(mem));
            return Err(e);
        }
        Ok(data)
    }
}

// Dipanggil pada thread STA pemilik WebView. Shell menyediakan IDropSource
// standar yang menangani tombol mouse, modifier, Esc dan umpan balik kursor.
pub fn drag(window: &tauri::WebviewWindow, paths: &[PathBuf]) -> Result<(), String> {
    let hwnd = HWND(window.hwnd().map_err(|e| e.to_string())?.0);
    drag_on_sta(hwnd, paths).map_err(|e| e.to_string())
}

fn drag_on_sta(hwnd: HWND, paths: &[PathBuf]) -> WinResult<()> {
    unsafe {
        OleInitialize(None)?;
        let result = drag_data(paths).and_then(|data| {
            SHDoDragDrop(Some(hwnd), &data, None, DROPEFFECT_COPY | DROPEFFECT_MOVE)
        });
        OleUninitialize();
        result.map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Ole::ReleaseStgMedium;
    use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};

    #[test]
    fn ole_recipient_reads_paths_from_different_folders() {
        let paths = [
            PathBuf::from(r"C:\A\file, satu.txt"),
            PathBuf::from(r"D:\B\dua 日本.png"),
        ];
        unsafe {
            OleInitialize(None).unwrap();
            let data = drag_data(&paths).unwrap();
            let format = FORMATETC {
                cfFormat: CF_HDROP.0,
                dwAspect: DVASPECT_CONTENT.0,
                lindex: -1,
                tymed: TYMED_HGLOBAL.0 as u32,
                ..Default::default()
            };
            let mut medium = data.GetData(&format).unwrap();
            let handle = HDROP(medium.u.hGlobal.0);
            assert_eq!(DragQueryFileW(handle, u32::MAX, None), paths.len() as u32);
            for (index, path) in paths.iter().enumerate() {
                let len = DragQueryFileW(handle, index as u32, None);
                let mut name = vec![0; len as usize + 1];
                assert_eq!(DragQueryFileW(handle, index as u32, Some(&mut name)), len);
                assert_eq!(
                    String::from_utf16(&name[..len as usize]).unwrap(),
                    path.to_str().unwrap()
                );
            }
            ReleaseStgMedium(&mut medium);
            drop(data);
            OleUninitialize();
        }
    }

    #[test]
    fn file_type_icon_is_32_pixel_png() {
        let url = icon(Path::new("contoh.txt"), false).unwrap();
        let png = STANDARD
            .decode(url.strip_prefix("data:image/png;base64,").unwrap())
            .unwrap();
        let bitmap = image::load_from_memory_with_format(&png, image::ImageFormat::Png).unwrap();
        assert_eq!((bitmap.width(), bitmap.height()), (32, 32));
    }
}
