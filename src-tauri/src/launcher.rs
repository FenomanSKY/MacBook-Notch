use crate::desktop::{blocking, take_string, Apartment};
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{ImageEncoder, RgbaImage};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::State;
use windows::core::{w, Interface, HSTRING, PCWSTR};
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::{Gdi::DeleteObject, Imaging::*};
use windows::Win32::Security::Cryptography::CryptHashCertificate2;
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
use windows::Win32::System::Com::*;
use windows::Win32::UI::{Shell::*, WindowsAndMessaging::SW_SHOWNORMAL};

#[derive(Clone, Serialize, Deserialize)]
pub struct AppEntry {
    id: String,
    name: String,
    kind: String,
    target: String,
    icon: Option<String>,
}

#[derive(Clone)]
pub struct Catalog {
    file: PathBuf,
    entries: Arc<Mutex<Option<Vec<AppEntry>>>>,
}

impl Catalog {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            file: data_dir.join("apps-cache.json"),
            entries: Default::default(),
        }
    }

    fn list(&self, refresh: bool) -> Result<Vec<AppEntry>, String> {
        let mut slot = self.entries.lock().map_err(|e| e.to_string())?;
        if let Some(entries) = slot.as_ref().filter(|_| !refresh) {
            return Ok(entries.clone());
        }
        // Only reuse artwork. Disk data never grants permission to launch a target.
        let old: Vec<AppEntry> = if refresh {
            Vec::new()
        } else {
            fs::read(&self.file)
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default()
        };
        let icons = old
            .into_iter()
            .filter_map(|e| Some((e.target, e.icon?)))
            .collect();
        let _com = Apartment::enter(COINIT_APARTMENTTHREADED).map_err(|e| e.to_string())?;
        let entries = unsafe { discover(icons) }.map_err(|e| e.to_string())?;
        let persist = || -> std::io::Result<()> {
            if let Some(dir) = self.file.parent() {
                fs::create_dir_all(dir)?;
            }
            let temp = self.file.with_extension("json.tmp");
            fs::write(&temp, serde_json::to_vec(&entries)?)?;
            fs::rename(temp, &self.file)
        };
        if let Err(err) = persist() {
            eprintln!("[launcher] cache: {err}");
        }
        *slot = Some(entries.clone());
        Ok(entries)
    }
}

fn excluded(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.contains("uninstall")
        || lower
            .strip_prefix("unins")
            .is_some_and(|tail| !tail.is_empty() && tail.bytes().all(|b| b.is_ascii_digit()))
        || lower.contains("readme")
        || lower.contains("read me")
        || lower
            .split(|c: char| !c.is_alphanumeric())
            .any(|w| matches!(w, "help" | "manual" | "bantuan"))
}

unsafe fn icon(item: &IShellItem, wic: &IWICImagingFactory) -> Option<String> {
    let img: IShellItemImageFactory = item.cast().ok()?;
    let bitmap = img
        .GetImage(SIZE { cx: 32, cy: 32 }, SIIGBF_ICONONLY)
        .ok()?;
    let source =
        wic.CreateBitmapFromHBITMAP(bitmap, Default::default(), WICBitmapUsePremultipliedAlpha);
    let _ = DeleteObject(bitmap.into());
    let rgba = WICConvertBitmapSource(&GUID_WICPixelFormat32bppRGBA, &source.ok()?).ok()?;
    let (mut w, mut h) = (0, 0);
    rgba.GetSize(&mut w, &mut h).ok()?;
    if w == 0 || h == 0 || w > 512 || h > 512 {
        return None;
    }
    let mut data = vec![0; (w * h * 4) as usize];
    rgba.CopyPixels(std::ptr::null(), w * 4, &mut data).ok()?;
    let image = RgbaImage::from_raw(w, h, data)?;
    let image = image::imageops::resize(&image, 32, 32, image::imageops::FilterType::Triangle);
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png)
        .write_image(&image, 32, 32, image::ExtendedColorType::Rgba8)
        .ok()?;
    Some(format!("data:image/png;base64,{}", STANDARD.encode(png)))
}

// [Astra 2026-11-29] Dipanggil di apartemen COM worker Guard, sekali per executable.
pub(crate) fn screen_time_icon(path:&Path)->Option<String>{
    unsafe {
        let item:IShellItem=SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()),None).ok()?;
        let wic=CoCreateInstance(&CLSID_WICImagingFactory,None,CLSCTX_INPROC_SERVER).ok()?;
        icon(&item,&wic)
    }
}

struct Scan {
    entries: BTreeMap<String, AppEntry>,
    icons: HashMap<String, String>,
    wic: IWICImagingFactory,
}

impl Scan {
    unsafe fn add(
        &mut self,
        item: &IShellItem,
        name: String,
        kind: &str,
        target: String,
    ) -> windows::core::Result<()> {
        let key = name.to_lowercase();
        if name.trim().is_empty() || excluded(&name) || self.entries.contains_key(&key) {
            return Ok(());
        }
        let mut hash = [0u8; 20];
        let mut len = hash.len() as u32;
        CryptHashCertificate2(
            w!("SHA1"),
            0,
            None,
            Some(target.as_bytes()),
            Some(hash.as_mut_ptr()),
            &mut len,
        )?;
        let id = hash.iter().map(|b| format!("{b:02x}")).collect();
        let icon = self
            .icons
            .remove(&target)
            .filter(|s| s.starts_with("data:image/png;base64,"))
            .or_else(|| icon(item, &self.wic));
        self.entries.insert(
            key,
            AppEntry {
                id,
                name,
                kind: kind.into(),
                target,
                icon,
            },
        );
        Ok(())
    }

    unsafe fn programs(&mut self, dir: &Path) -> windows::core::Result<()> {
        let Ok(files) = fs::read_dir(dir) else {
            return Ok(());
        };
        let mut paths: Vec<_> = files.flatten().map(|e| e.path()).collect();
        paths.sort();
        for path in paths {
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
                continue;
            }
            if meta.is_dir() {
                if !path
                    .file_name()
                    .is_some_and(|n| n.eq_ignore_ascii_case("Secrets"))
                {
                    self.programs(&path)?;
                }
                continue;
            }
            let kind = path
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase();
            if !matches!(kind.as_str(), "lnk" | "exe") {
                continue;
            }
            let name = path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            if excluded(&name) {
                continue;
            }
            let target = path.to_string_lossy().into_owned();
            let Ok(item) =
                SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(&target), None)
            else {
                continue;
            };
            if kind == "lnk" {
                let Ok(link) = item.BindToHandler::<_, IShellLinkW>(None, &BHID_SFUIObject) else {
                    continue;
                };
                let mut buf = vec![0u16; 32768];
                if link
                    .GetPath(&mut buf, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)
                    .is_err()
                {
                    continue;
                }
                let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
                let resolved = String::from_utf16_lossy(&buf[..end]);
                let exe = Path::new(&resolved);
                if !exe
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
                    || exe
                        .file_stem()
                        .is_some_and(|n| excluded(&n.to_string_lossy()))
                {
                    continue;
                }
            }
            self.add(&item, name, &kind, target)?;
        }
        Ok(())
    }

    unsafe fn packaged(&mut self) -> windows::core::Result<()> {
        let folder: IShellItem = SHCreateItemFromParsingName(w!("shell:AppsFolder"), None)?;
        let iter: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        loop {
            let mut next = [None];
            iter.Next(&mut next, None)?;
            let Some(item) = next[0].take() else { break };
            let id = item
                .GetDisplayName(SIGDN_PARENTRELATIVEPARSING)
                .and_then(|p| take_string(p));
            let Ok(id) = id else { continue };
            if !id.contains('!') || id.contains(['\\', '/']) {
                continue;
            }
            if let Ok(name) = item
                .GetDisplayName(SIGDN_NORMALDISPLAY)
                .and_then(|p| take_string(p))
            {
                self.add(&item, name, "uwp", id)?;
            }
        }
        Ok(())
    }
}

unsafe fn discover(icons: HashMap<String, String>) -> windows::core::Result<Vec<AppEntry>> {
    let mut scan = Scan {
        entries: BTreeMap::new(),
        icons,
        wic: CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?,
    };
    for folder in [&FOLDERID_Programs, &FOLDERID_CommonPrograms] {
        if let Ok(p) =
            SHGetKnownFolderPath(folder, KF_FLAG_DEFAULT, None).and_then(|p| take_string(p))
        {
            scan.programs(Path::new(&p))?;
        }
    }
    if let Err(e) = scan.packaged() {
        if scan.entries.is_empty() {
            return Err(e);
        }
        eprintln!("[launcher] AppsFolder: {e}");
    }
    Ok(scan.entries.into_values().collect())
}

#[tauri::command]
pub async fn apps_list(
    state: State<'_, Catalog>,
    refresh: Option<bool>,
) -> Result<Vec<AppEntry>, String> {
    let catalog = state.inner().clone();
    blocking(move || catalog.list(refresh.unwrap_or(false))).await
}

#[tauri::command]
pub async fn app_launch(state: State<'_, Catalog>, id: String) -> Result<(), String> {
    let catalog = state.inner().clone();
    blocking(move || {
        let entry = catalog
            .list(false)?
            .into_iter()
            .find(|e| e.id == id)
            .ok_or("ID aplikasi tidak terdaftar")?;
        let _com = Apartment::enter(COINIT_APARTMENTTHREADED).map_err(|e| e.to_string())?;
        let target = HSTRING::from(entry.target);
        unsafe {
            if entry.kind == "uwp" {
                let manager: IApplicationActivationManager =
                    CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_ALL)
                        .map_err(|e| e.to_string())?;
                manager
                    .ActivateApplication(&target, PCWSTR::null(), AO_NONE)
                    .map_err(|e| e.to_string())?;
            } else {
                let result = ShellExecuteW(None, w!("open"), &target, None, None, SW_SHOWNORMAL);
                if result.0 as isize <= 32 {
                    return Err(format!("ShellExecuteW: {}", result.0 as isize));
                }
            }
        }
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "enumerates applications on this Windows desktop"]
    fn live_v6_apps() {
        let dir = std::env::temp_dir().join("glass-island-v6-apps");
        let list = Catalog::new(&dir).list(true).unwrap();
        println!("Apps: {}", list.len());
        for app in list.iter().take(10) {
            println!("  {} [{}]", app.name, app.kind);
        }
        let mut missing = Vec::new();
        for term in ["Discord", "Telegram", "WhatsApp", "Antigravity"] {
            let matches: Vec<_> = list
                .iter()
                .filter(|a| a.name.to_lowercase().contains(&term.to_lowercase()))
                .map(|a| (&a.name, &a.kind))
                .collect();
            println!("{term}: {matches:?}");
            if !list.iter().any(|app| {
                app.name.to_lowercase().contains(&term.to_lowercase())
                    && (term != "WhatsApp" || app.kind == "uwp")
            }) {
                missing.push(term);
            }
        }
        assert!(!list.is_empty());
        for pair in list.windows(2) {
            assert!(pair[0].name.to_lowercase() < pair[1].name.to_lowercase());
        }
        for a in &list {
            assert_eq!(a.id.len(), 40);
        }
        println!(
            "Ikon tersedia: {}/{}",
            list.iter().filter(|a| a.icon.is_some()).count(),
            list.len()
        );
        assert!(
            missing.is_empty(),
            "Aplikasi belum terdeteksi pada akun Windows ini: {missing:?}"
        );
    }
}
