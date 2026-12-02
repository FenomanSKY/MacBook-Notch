use super::{wide, Result, IO};
use std::path::Path;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FileOpenDialog, IFileOpenDialog, ShellExecuteW, FOS_ALLOWMULTISELECT, FOS_FORCEFILESYSTEM,
    FOS_NOCHANGEDIR, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

pub fn pick(owner: isize, folder: bool, filters: Vec<String>, label: &str) -> Result<Vec<String>> {
    if filters.len() > 24
        || !filters.iter().all(|ext| {
            !ext.is_empty() && ext.len() < 10 && ext.bytes().all(|c| c.is_ascii_alphanumeric())
        })
    {
        return Err(super::BAD_INPUT);
    }
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            .ok()
            .map_err(|_| IO)?;
        let _apartment = Apartment;
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).map_err(|_| IO)?;
        let flags = dialog.GetOptions().map_err(|_| IO)? | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR;
        dialog
            .SetOptions(
                flags
                    | if folder {
                        FOS_PICKFOLDERS
                    } else {
                        FOS_ALLOWMULTISELECT
                    },
            )
            .map_err(|_| IO)?;
        let title = HSTRING::from(label);
        dialog.SetTitle(&title).map_err(|_| IO)?;
        if !folder && !filters.is_empty() {
            let types = HSTRING::from(
                filters
                    .iter()
                    .map(|ext| format!("*.{ext}"))
                    .collect::<Vec<_>>()
                    .join(";"),
            );
            dialog
                .SetFileTypes(&[COMDLG_FILTERSPEC {
                    pszName: PCWSTR(types.as_ptr()),
                    pszSpec: PCWSTR(types.as_ptr()),
                }])
                .map_err(|_| IO)?;
        }
        if let Err(error) = dialog.Show(Some(HWND(owner as _))) {
            return if error.code() == ERROR_CANCELLED.to_hresult() {
                Ok(Vec::new())
            } else {
                Err(IO)
            };
        }
        let results = dialog.GetResults().map_err(|_| IO)?;
        (0..results.GetCount().map_err(|_| IO)?)
            .map(|i| {
                let item = results.GetItemAt(i).map_err(|_| IO)?;
                let name = item.GetDisplayName(SIGDN_FILESYSPATH).map_err(|_| IO)?;
                let result = name.to_string().map_err(|_| IO);
                CoTaskMemFree(Some(name.0.cast()));
                result
            })
            .collect()
    }
}

pub fn open(path: &Path, reveal: bool) -> Result<()> {
    if reveal {
        // Delegate to the same Explorer selection used by the file shelf.
        return crate::shelf::reveal_native(path).map_err(|_| IO);
    }
    let target = wide(path);
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(target.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    if result.0 as isize <= 32 {
        Err(IO)
    } else {
        Ok(())
    }
}
