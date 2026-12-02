use windows::core::{Result, PWSTR};
use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT};

/// COM objects must be released before their apartment guard.
pub struct Apartment;

impl Apartment {
    pub fn enter(model: COINIT) -> Result<Self> {
        unsafe { CoInitializeEx(None, model).ok()? };
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

/// Takes ownership of a string allocated by the Shell or MMDevice API.
pub unsafe fn take_string(value: PWSTR) -> Result<String> {
    let result = value.to_string();
    CoTaskMemFree(Some(value.0.cast()));
    result.map_err(Into::into)
}

pub async fn blocking<T: Send + 'static>(
    job: impl FnOnce() -> std::result::Result<T, String> + Send + 'static,
) -> std::result::Result<T, String> {
    tauri::async_runtime::spawn_blocking(job)
        .await
        .map_err(|e| e.to_string())?
}
