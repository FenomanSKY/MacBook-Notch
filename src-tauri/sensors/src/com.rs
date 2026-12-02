// [Diubah oleh Gemini - 2026-11-28] Helper privat inisialisasi COM/WinRT per thread (MTA) dan utilitas waktu.

use std::time::{SystemTime, UNIX_EPOCH};

/// Epoch milidetik UTC saat ini.
pub(crate) fn unix_now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(windows)]
mod imp {
    use windows::Win32::Foundation::{RPC_E_CHANGED_MODE, S_FALSE, S_OK};
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

    struct ComThreadGuard {
        should_uninit: bool,
        is_sta: bool,
    }

    impl Drop for ComThreadGuard {
        fn drop(&mut self) {
            if self.should_uninit {
                unsafe {
                    CoUninitialize();
                }
            }
        }
    }

    thread_local! {
        static COM_INIT: std::cell::OnceCell<Result<ComThreadGuard, String>> = const { std::cell::OnceCell::new() };
    }

    /// Pastikan COM (MTA) aktif pada thread ini; kembalikan `true` bila thread sudah STA (`RPC_E_CHANGED_MODE`).
    pub(crate) fn ensure_mta() -> crate::Result<bool> {
        COM_INIT.with(|cell| {
            let res = cell.get_or_init(|| unsafe {
                let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
                if hr == S_OK || hr == S_FALSE {
                    Ok(ComThreadGuard {
                        should_uninit: true,
                        is_sta: false,
                    })
                } else if hr == RPC_E_CHANGED_MODE {
                    Ok(ComThreadGuard {
                        should_uninit: false,
                        is_sta: true,
                    })
                } else {
                    Err(format!("CoInitializeEx gagal: 0x{:08X}", hr.0 as u32))
                }
            });
            match res {
                Ok(g) => Ok(g.is_sta),
                Err(e) => Err(e.clone()),
            }
        })
    }

    /// Jalankan closure pada thread MTA: langsung di thread ini bila sudah MTA, atau di thread MTA sementara bila caller STA.
    pub(crate) fn run_in_mta<T, F>(f: F) -> crate::Result<T>
    where
        T: Send,
        F: FnOnce() -> crate::Result<T> + Send,
    {
        let is_sta = ensure_mta()?;
        if !is_sta {
            f()
        } else {
            std::thread::scope(|scope| {
                scope
                    .spawn(move || {
                        ensure_mta()?;
                        f()
                    })
                    .join()
                    .map_err(|_| "thread MTA panik".to_string())?
            })
        }
    }
}

#[cfg(windows)]
pub(crate) use imp::{ensure_mta, run_in_mta};
