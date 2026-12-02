use crate::beat_visual::{Raster, Visual, REACH_STEPS};
use std::{ffi::c_void, mem::size_of, ptr};
use windows::{
    core::{w, Result},
    Win32::{
        Foundation::{COLORREF, HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM},
        Graphics::{
            Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS},
            Gdi::*,
        },
        System::StationsAndDesktops::{
            CloseDesktop, GetThreadDesktop, GetUserObjectInformationW, OpenInputDesktop,
            DESKTOP_READOBJECTS, HDESK, UOI_NAME,
        },
        System::Threading::GetCurrentThreadId,
        UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
    },
};

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

/// Create on the Tauri window thread. Win32 keeps this owned popup above the island
/// and destroys it with the owner. The popup is never registered as an OLE drop target.
pub fn create(owner: HWND) -> Result<HWND> {
    let class = w!("DropPanelsBeat");
    unsafe {
        if RegisterClassW(&WNDCLASSW {
            lpszClassName: class,
            lpfnWndProc: Some(window_proc),
            ..Default::default()
        }) == 0
        {
            return Err(windows::core::Error::from_thread());
        }
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
            class,
            w!(""),
            WS_POPUP,
            0,
            0,
            0,
            0,
            Some(owner),
            None,
            None,
            None,
        )
    }
}

fn desktop_name(desktop: HDESK) -> Option<[u16; 256]> {
    let mut name = [0; 256];
    unsafe {
        GetUserObjectInformationW(
            HANDLE(desktop.0),
            UOI_NAME,
            Some(name.as_mut_ptr().cast()),
            size_of::<[u16; 256]>() as u32,
            None,
        )
        .ok()?;
    }
    Some(name)
}

// [Diubah oleh Gemini - 2026-12-02] Tetap blokir desktop terkunci/UAC, tetapi hormati hide_on_fullscreen untuk pemeriksaan layar penuh tanpa bingkai.
pub fn desktop_available(owner: HWND, hide_on_fullscreen: bool) -> bool {
    unsafe {
        let Ok(input) = OpenInputDesktop(Default::default(), false, DESKTOP_READOBJECTS) else {
            return false;
        };
        let input_name = desktop_name(input);
        let _ = CloseDesktop(input);
        let thread_name = GetThreadDesktop(GetCurrentThreadId())
            .ok()
            .and_then(desktop_name);
        if input_name.is_none() || input_name != thread_name {
            return false;
        }
        if !hide_on_fullscreen {
            return true;
        }

        // Also catch borderless fullscreen on the monitor that contains the island.
        let foreground = GetForegroundWindow();
        if foreground.0.is_null()
            || foreground == owner
            || foreground == GetShellWindow()
            || foreground == GetDesktopWindow()
        {
            return true;
        }
        let monitor = MonitorFromWindow(owner, MONITOR_DEFAULTTONULL);
        if monitor.0.is_null() || monitor != MonitorFromWindow(foreground, MONITOR_DEFAULTTONULL) {
            return true;
        }
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let mut bounds = RECT::default();
        if !GetMonitorInfoW(monitor, &mut info).as_bool()
            || DwmGetWindowAttribute(
                foreground,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&mut bounds as *mut RECT).cast(),
                size_of::<RECT>() as u32,
            )
            .is_err()
        {
            return true;
        }
        let m = info.rcMonitor;
        !(bounds.left <= m.left
            && bounds.top <= m.top
            && bounds.right >= m.right
            && bounds.bottom >= m.bottom)
    }
}

struct Surface {
    dc: HDC,
    bitmap: HGDIOBJ,
    previous: HGDIOBJ,
}

impl Surface {
    fn new(raster: Raster) -> Result<Self> {
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.0.is_null() {
                return Err(windows::core::Error::from_thread());
            }
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: raster.width,
                    biHeight: -raster.height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = ptr::null_mut();
            let bitmap = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)
            {
                Ok(bitmap) => HGDIOBJ(bitmap.0),
                Err(error) => {
                    let _ = DeleteDC(dc);
                    return Err(error);
                }
            };
            let previous = SelectObject(dc, bitmap);
            if previous.0.is_null() {
                let error = windows::core::Error::from_thread();
                let _ = DeleteObject(bitmap);
                let _ = DeleteDC(dc);
                return Err(error);
            }
            let pixels = raster.bitmap();
            ptr::copy_nonoverlapping(pixels.as_ptr(), bits.cast(), pixels.len());
            Ok(Self {
                dc,
                bitmap,
                previous,
            })
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            let _ = DeleteObject(self.bitmap);
            let _ = DeleteDC(self.dc);
        }
    }
}

/// (kirim posisi, kirim ukuran) untuk UpdateLayeredWindow. [Claude 2026-11-30] Ukuran wajib dikirim ulang saat
/// bitmap (reach) berganti: tanpa psize Windows hanya memperbarui posisi/alpha dan mengabaikan DC baru.
fn submit(previous: Option<(POINT, u8, u8)>, position: POINT, reach: u8) -> (bool, bool) {
    match previous {
        None => (true, true),
        Some((at, _, shown)) => (at != position, shown != reach),
    }
}

pub struct Overlay {
    owner: HWND,
    hwnd: HWND,
    /// Raster dasar (reach 0) yang dipakai cache; berubah = cache dibuang.
    base: Option<Raster>,
    /// [Claude 2026-11-30] Satu DIB per langkah reach (0..=REACH_STEPS), dibuat saat pertama dipakai.
    surfaces: Vec<Option<Surface>>,
    presented: Option<(POINT, u8, u8)>,
    showing: bool,
}

impl Overlay {
    pub fn new(owner: HWND, hwnd: HWND) -> Self {
        Self {
            owner,
            hwnd,
            base: None,
            surfaces: Vec::new(),
            presented: None,
            showing: false,
        }
    }

    pub fn hide(&mut self) {
        if self.showing {
            unsafe {
                let _ = ShowWindowAsync(self.hwnd, SW_HIDE);
            }
            self.showing = false;
        }
    }

    #[cfg(test)]
    fn surface_dc(&self, reach: u8) -> Option<HDC> {
        self.surfaces.get(usize::from(reach))?.as_ref().map(|s| s.dc)
    }

    pub fn present(&mut self, visual: Visual, alpha: u8, reach: u8) -> Result<()> {
        let mut rect = RECT::default();
        unsafe { GetWindowRect(self.owner, &mut rect)? };
        let scale = f64::from(unsafe { GetDpiForWindow(self.owner) }) / 96.0;
        let Some(([x, y], raster)) = visual.layout(scale) else {
            self.hide();
            return Ok(());
        };
        if alpha == 0 {
            self.hide();
            return Ok(());
        }
        if self.base != Some(raster) {
            self.base = Some(raster);
            self.surfaces = (0..=REACH_STEPS).map(|_| None).collect();
            self.presented = None;
        }
        let reach = raster.with_reach(reach);
        let slot = &mut self.surfaces[usize::from(reach.reach())];
        if slot.is_none() {
            *slot = Some(Surface::new(reach)?);
        }
        let reach = reach.reach();

        let position = POINT {
            x: rect.left + x,
            y: rect.top + y,
        };
        if self.presented != Some((position, alpha, reach)) {
            let s = self.surfaces[usize::from(reach)].as_ref().expect("DIB prepared above");
            let (moved, resized) = submit(self.presented, position, reach);
            let size = SIZE {
                cx: raster.width,
                cy: raster.height,
            };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: alpha,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            // Keep the per-pixel DIB selected. During a pulse the only input that changes
            // is SourceConstantAlpha. SetLayeredWindowAttributes cannot be mixed with ULW.
            unsafe {
                UpdateLayeredWindow(
                    self.hwnd,
                    None,
                    moved.then_some(&position),
                    resized.then_some(&size),
                    Some(s.dc),
                    Some(&POINT::default()),
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                )?;
            }
            self.presented = Some((position, alpha, reach));
        }
        if !self.showing {
            self.showing = unsafe { ShowWindowAsync(self.hwnd, SW_SHOWNOACTIVATE).as_bool() };
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::IslandShape;

    #[test]
    fn alpha_update_reuses_dib_for_hidden_win32_popup() {
        // An invisible owner lets us exercise ULW without touching the interactive UI.
        unsafe {
            let owner = CreateWindowExW(
                Default::default(),
                w!("STATIC"),
                w!(""),
                WS_POPUP,
                0,
                0,
                760,
                460,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            struct Owner(HWND);
            impl Drop for Owner {
                fn drop(&mut self) {
                    unsafe {
                        let _ = DestroyWindow(self.0);
                    }
                }
            }
            let owner = Owner(owner);
            let hwnd = create(owner.0).unwrap();
            let mut overlay = Overlay::new(owner.0, hwnd);
            overlay.showing = true; // Suppress ShowWindowAsync for this test.
            let visual = Visual {
                shape: IslandShape::default_for_style(crate::settings::IdleStyle::Glowline),
                color: [74, 183, 240],
                droplet: false,
            };
            overlay.present(visual, 80, 0).unwrap();
            let dc = overlay.surface_dc(0).unwrap();
            overlay.present(visual, 150, 0).unwrap();
            assert_eq!(Some(dc), overlay.surface_dc(0));
            assert_eq!(overlay.presented.unwrap().1, 150);

            // Equalizer: tiap langkah reach dibuat sekali lalu dipakai ulang dari cache.
            overlay.present(visual, 150, REACH_STEPS).unwrap();
            let long = overlay.surface_dc(REACH_STEPS).unwrap();
            assert_ne!(long, dc);
            assert_eq!(overlay.presented.unwrap().2, REACH_STEPS);
            overlay.present(visual, 120, 0).unwrap();
            overlay.present(visual, 120, REACH_STEPS).unwrap();
            assert_eq!(Some(dc), overlay.surface_dc(0));
            assert_eq!(Some(long), overlay.surface_dc(REACH_STEPS));
            assert!(!IsWindowVisible(hwnd).as_bool());
        }
    }

    #[test]
    fn new_bitmap_resubmits_size_so_windows_reads_the_new_dc() {
        // ULW tanpa psize hanya memperbarui posisi/alpha; DC baru (reach lain) diabaikan Windows.
        let at = POINT { x: 4, y: 0 };
        assert_eq!(submit(None, at, 0), (true, true));
        assert_eq!(submit(Some((at, 90, 3)), at, 3), (false, false));
        assert_eq!(submit(Some((at, 90, 3)), at, 7), (false, true));
        assert_eq!(submit(Some((at, 90, 3)), POINT { x: 9, y: 0 }, 3), (true, false));
    }
}
