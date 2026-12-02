// [Diubah oleh Gemini - 2026-11-28] Pengelolaan jendela Windows: posisi tengah atas, WS_EX_TOOLWINDOW, SetWindowRgn, acrylic, fullscreen.
// [Diubah oleh Gemini - 2026-11-29] Fix bug kotak putih: strip WS_CAPTION/border -> WS_POPUP + DWMNCRP_DISABLED + subclass WndProc (suppress WM_NCACTIVATE/WM_NCPAINT/WM_ERASEBKGND agar UxTheme/DefWindowProcW tidak melukis titlebar GDI 34px di atas SetWindowRgn).
use crate::state::{
    AppState, AppliedRegionKey, IslandAnchor, IslandShape, StatusRect, EVENT_VISIBILITY, WINDOW_HEIGHT, WINDOW_WIDTH,
};
use crate::drag_zone::Rect;
use crate::settings::LayoutMode;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

#[cfg(windows)]
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
#[cfg(windows)]
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMNCRP_DISABLED, DWMWA_NCRENDERING_POLICY,
};
#[cfg(windows)]
use windows::Win32::Graphics::Gdi::{
    CombineRgn, CreateEllipticRgn, CreatePolygonRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, GetMonitorInfoW, MonitorFromPoint,
    ScreenToClient, SetWindowRgn, ALTERNATE, HGDIOBJ, HRGN, MONITORINFO, MONITOR_DEFAULTTOPRIMARY, RGN_AND, RGN_DIFF, RGN_OR,
};
#[cfg(windows)]
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
#[cfg(windows)]
use windows::Win32::UI::Shell::{
    SHQueryUserNotificationState, ShellExecuteW, QUNS_BUSY, QUNS_PRESENTATION_MODE,
    QUNS_RUNNING_D3D_FULL_SCREEN,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, DefWindowProcW, GetCursorPos, GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, GWLP_WNDPROC, GWL_EXSTYLE, GWL_STYLE, HWND_TOPMOST, SWP_FRAMECHANGED,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE,
    SW_SHOWNOACTIVATE, SW_SHOWNORMAL, WM_ERASEBKGND, WM_INPUT, WM_MOUSEACTIVATE, WM_NCACTIVATE, WM_NCPAINT, WNDPROC,
    MA_ACTIVATE, MA_NOACTIVATE, WS_EX_NOACTIVATE,
    WS_BORDER, WS_CAPTION, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_DLGFRAME, WS_EX_APPWINDOW,
    WS_EX_CLIENTEDGE, WS_EX_DLGMODALFRAME, WS_EX_STATICEDGE, WS_EX_TOOLWINDOW, WS_EX_WINDOWEDGE,
    WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_THICKFRAME,
};

#[cfg(windows)]
static ORIG_WNDPROC: AtomicIsize = AtomicIsize::new(0);
#[cfg(windows)]
static SUBCLASSED_HWND: AtomicIsize = AtomicIsize::new(0);

#[cfg(windows)]
static PASSIVE_STATUS: std::sync::Mutex<[Option<[i32; 5]>; 3]> = std::sync::Mutex::new([None; 3]);

#[cfg(windows)]
fn status_mouse_activation(hwnd: HWND) -> Option<LRESULT> {
    let rects = *PASSIVE_STATUS.lock().ok()?;
    if rects.iter().all(Option::is_none) { return None; }
    let mut point = POINT::default();
    unsafe { GetCursorPos(&mut point) }.ok()?;
    if !unsafe { ScreenToClient(hwnd, &mut point) }.as_bool() { return None; }
    let passive = rects.into_iter().flatten().any(|[x, y, right, bottom, _]| {
        (x..right).contains(&point.x) && (y..bottom).contains(&point.y)
    });
    // A system pill stays passive. A real click on a panel control still activates the WebView.
    Some(LRESULT(if passive { MA_NOACTIVATE } else { MA_ACTIVATE } as isize))
}

/// Subclass WndProc untuk memblokir lukisan GDI non-client (`WM_NCACTIVATE`, `WM_NCPAINT`,
/// `WM_ERASEBKGND`) pada jendela transparan yang memakai `SetWindowRgn`.
/// Tanpa ini, `tao` meneruskan `WM_NCACTIVATE` ke `DefWindowProcW` dan UxTheme melukis
/// titlebar Basic 34 px ber-alpha 0 (`RGB 200,214,224` + garis bawah `100,100,100`) yang
/// tampil sebagai kotak putih semi-transparan setelah menutup panel detail.
#[cfg(windows)]
unsafe extern "system" fn overlay_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_INPUT {
        crate::desktop_status::handle_keyboard_input(lparam);
    }
    if msg == WM_MOUSEACTIVATE {
        if let Some(result) = status_mouse_activation(hwnd) { return result; }
    }
    match msg {
        WM_NCPAINT => LRESULT(0),
        WM_NCACTIVATE => LRESULT(1),
        WM_ERASEBKGND => LRESULT(1),
        _ => {
            let orig = ORIG_WNDPROC.load(Ordering::Acquire);
            if orig != 0 {
                let proc_fn: WNDPROC = std::mem::transmute::<
                    isize,
                    Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT>,
                >(orig);
                CallWindowProcW(proc_fn, hwnd, msg, wparam, lparam)
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MonitorMetrics {
    pub monitor: Rect,
    pub work: Rect,
    pub scale: f64,
}

#[cfg(windows)]
fn hwnd_of(window: &WebviewWindow) -> Result<HWND, String> {
    window
        .hwnd()
        .map(|h| HWND(h.0))
        .map_err(|e| format!("gagal mengambil HWND: {e}"))
}

#[cfg(windows)]
pub fn primary_monitor_metrics(window: &WebviewWindow) -> Result<MonitorMetrics, String> {
    let hwnd = hwnd_of(window)?;
    unsafe {
        let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(hmon, &mut info).as_bool() {
            return Err("GetMonitorInfoW gagal".to_string());
        }
        let mut dpi_x: u32 = 0;
        let mut dpi_y: u32 = 0;
        let dpi = if GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y).is_ok()
            && dpi_x > 0
        {
            dpi_x
        } else {
            GetDpiForWindow(hwnd)
        };
        let scale = if dpi > 0 {
            dpi as f64 / 96.0
        } else {
            window.scale_factor().unwrap_or(1.0)
        };
        let rect = |r: windows::Win32::Foundation::RECT| Rect {
            left: r.left, top: r.top, right: r.right, bottom: r.bottom,
        };
        Ok(MonitorMetrics { monitor: rect(info.rcMonitor), work: rect(info.rcWork), scale })
    }
}

/// Hitung bit `GWL_STYLE` & `GWL_EXSTYLE` overlay borderless murni tanpa non-client chrome.
/// Menghapus `WS_CAPTION`/`WS_SYSMENU`/border mencegah `DefWindowProcW(WM_NCACTIVATE)` melukis
/// titlebar GDI ber-alpha 0 (kotak putih semi-transparan) di atas jendela yang memakai `SetWindowRgn`.
#[cfg(windows)]
pub fn compute_overlay_styles(style: u32, ex_style: u32) -> (u32, u32) {
    let strip_style = (WS_CAPTION
        | WS_THICKFRAME
        | WS_MINIMIZEBOX
        | WS_MAXIMIZEBOX
        | WS_SYSMENU
        | WS_BORDER
        | WS_DLGFRAME)
        .0;
    let add_style = (WS_POPUP | WS_CLIPSIBLINGS | WS_CLIPCHILDREN).0;
    let new_style = (style & !strip_style) | add_style;

    let strip_ex = (WS_EX_APPWINDOW
        | WS_EX_WINDOWEDGE
        | WS_EX_DLGMODALFRAME
        | WS_EX_CLIENTEDGE
        | WS_EX_STATICEDGE)
        .0;
    let new_ex_style = (ex_style | WS_EX_TOOLWINDOW.0) & !strip_ex;
    (new_style, new_ex_style)
}

/// Terapkan `WS_POPUP` tanpa `WS_CAPTION`/border, `WS_EX_TOOLWINDOW`, matikan non-client rendering DWM,
/// dan pasang subclass WndProc agar tidak ada lukisan GDI non-client (kotak putih) saat fokus berubah.
#[cfg(windows)]
pub fn configure_window_styles(window: &WebviewWindow) -> Result<(), String> {
    let hwnd = hwnd_of(window)?;
    unsafe {
        // Pasang subclass WndProc sekali per HWND sebelum perubahan style / aktivasi pertama.
        let hwnd_raw = hwnd.0 as isize;
        if SUBCLASSED_HWND.load(Ordering::Acquire) != hwnd_raw {
            let prev = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, overlay_wnd_proc as *const () as isize);
            if prev != 0 && prev != (overlay_wnd_proc as *const () as isize) {
                ORIG_WNDPROC.store(prev, Ordering::Release);
                SUBCLASSED_HWND.store(hwnd_raw, Ordering::Release);
            }
        }

        // Matikan rendering non-client DWM pada jendela overlay ini.
        let policy = DWMNCRP_DISABLED.0 as u32;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_NCRENDERING_POLICY,
            (&policy as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        );

        let cur_style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        let cur_ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let (new_style, new_ex_style) = compute_overlay_styles(cur_style, cur_ex_style);

        let mut changed = false;
        if new_style != cur_style {
            SetWindowLongPtrW(hwnd, GWL_STYLE, (new_style as usize) as isize);
            changed = true;
        }
        if new_ex_style != cur_ex_style {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, (new_ex_style as usize) as isize);
            changed = true;
        }
        if changed {
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE
                    | SWP_NOSIZE
                    | SWP_NOZORDER
                    | SWP_NOACTIVATE
                    | SWP_NOOWNERZORDER
                    | SWP_FRAMECHANGED,
            );
        }
    }
    Ok(())
}

/// Kode posisi dari IslandPosition::code().
pub static ISLAND_POSITION: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

pub fn window_xy(position: u8, m: MonitorMetrics, w: i32, h: i32) -> (i32, i32) {
    let x = match position {
        1 | 3 | 5 | 7 => m.monitor.left,
        2 | 4 | 6 | 8 => m.monitor.right - w,
        _ => m.monitor.left + (m.monitor.right - m.monitor.left) / 2 - w / 2,
    };
    let y = match position {
        3 | 4 => m.work.top + (m.work.bottom - m.work.top - h) / 2,
        7 | 8 => m.work.bottom - h,
        _ => m.monitor.top,
    };
    (x, y)
}

/// Posisikan jendela di monitor utama sesuai posisi dan DPI.
#[cfg(windows)]
pub fn position_island(window: &WebviewWindow) -> Result<MonitorMetrics, String> {
    let hwnd = hwnd_of(window)?;
    let m = primary_monitor_metrics(window)?;
    use tauri::Manager;
    if window.try_state::<AppState>().is_some_and(|state| state.position_drag.load(Ordering::SeqCst)) { return Ok(m); }
    let phys_w = (WINDOW_WIDTH * m.scale).round() as i32;
    let phys_h = (WINDOW_HEIGHT * m.scale).round() as i32;
    let (x, y) = window_xy(ISLAND_POSITION.load(Ordering::Relaxed), m, phys_w, phys_h);

    unsafe {
        SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            x,
            y,
            phys_w,
            phys_h,
            SWP_NOACTIVATE | SWP_NOOWNERZORDER,
        )
        .map_err(|e| format!("SetWindowPos gagal: {e}"))?;
    }
    Ok(m)
}


#[tauri::command]
pub fn position_drag(window: WebviewWindow, state: tauri::State<'_, AppState>, active: bool) -> Result<(), String> {
    if state.position_drag.swap(active, Ordering::SeqCst) == active {
        return Ok(());
    }
    if active {
        let result = (|| {
            let hwnd = hwnd_of(&window)?;
            let monitor = primary_monitor_metrics(&window)?.monitor;
            unsafe {
                SetWindowPos(hwnd, Some(HWND_TOPMOST), monitor.left, monitor.top,
                    monitor.right - monitor.left, monitor.bottom - monitor.top, SWP_NOACTIVATE | SWP_NOOWNERZORDER)
                    .map_err(|e| e.to_string())?;
                if SetWindowRgn(hwnd, None, true) == 0 {
                    return Err("Pratinjau posisi gagal dibuka.".into());
                }
            }
            Ok(())
        })();
        if result.is_ok() { return result; }
        state.position_drag.store(false, Ordering::SeqCst);
        let _ = restore_position(&window, &state);
        return result;
    }
    restore_position(&window, &state)
}

fn restore_position(window: &WebviewWindow, state: &AppState) -> Result<(), String> {
    position_island(window)?;
    let settings = state.settings.read().map_err(|e| e.to_string())?;
    let shape = IslandShape::for_appearance(&settings.appearance);
    drop(settings);
    apply_island_region(window, state, shape, true)
}

/// Tampilkan jendela tanpa mencuri fokus dari aplikasi yang sedang aktif.
#[cfg(windows)]
pub fn show_no_activate(window: &WebviewWindow) -> Result<(), String> {
    let hwnd = hwnd_of(window)?;
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
    Ok(())
}

/// Sembunyikan jendela OS sepenuhnya.
#[cfg(windows)]
pub fn hide_window_os(window: &WebviewWindow) -> Result<(), String> {
    let hwnd = hwnd_of(window)?;
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
    Ok(())
}

fn status_rect(rect: StatusRect, scale: f64) -> Option<[i32; 5]> {
    let StatusRect { x, y, w, h } = rect;
    if ![x, y, w, h].into_iter().all(f64::is_finite) || w <= 0.0 || h <= 0.0 || w > 360.0 || h > 64.0 {
        return None;
    }
    let left = x.clamp(0.0, WINDOW_WIDTH);
    let top = y.clamp(0.0, WINDOW_HEIGHT);
    let right = (x + w).clamp(0.0, WINDOW_WIDTH);
    let bottom = (y + h).clamp(0.0, WINDOW_HEIGHT);
    (right > left && bottom > top).then_some([
        (left * scale).floor() as i32, (top * scale).floor() as i32,
        (right * scale).ceil() as i32, (bottom * scale).ceil() as i32,
        (12.0 * scale).round() as i32,
    ])
}

/// Hitung koordinat region fisik dari IslandShape + scale factor + status acrylic.
pub fn compute_region_key(shape: IslandShape, scale: f64, acrylic: bool) -> AppliedRegionKey {
    let safe_scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };

    if !shape.w.is_finite()
        || !shape.h.is_finite()
        || !shape.x.is_finite()
        || !shape.y.is_finite()
        || shape.w <= 0.5
        || shape.h <= 0.5
    {
        return AppliedRegionKey {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
            ellipse: 0,
            rounded: false,
            bowl: false,
            inner: None,
            clip: None,
            notch: None,
            status: [None; 3],
        };
    }

    let status = shape.status.map_or([None; 3], |status| {
        [status.live, status.hud, status.device].map(|rect| rect.and_then(|rect| status_rect(rect, safe_scale)))
    });
    let x = shape.x.clamp(0.0, WINDOW_WIDTH);
    let y = shape.y.clamp(0.0, WINDOW_HEIGHT);
    let w = shape.w.clamp(0.0, WINDOW_WIDTH - x);
    let h = shape.h.clamp(0.0, WINDOW_HEIGHT - y);
    let r = if shape.radius.is_finite() {
        shape.radius.clamp(0.0, (w.min(h)) * 0.5)
    } else {
        0.0
    };

    let anchor = shape.anchor.unwrap_or_default();
    let px = |value: f64| (value * safe_scale).round() as i32;
    if let Some(shoulder) = shape.notch_shoulder.filter(|s| s.is_finite() && *s > 0.0) {
        let shoulder = shoulder.min(h - r).min(w / 2.0 - r);
        return AppliedRegionKey {
            left: px(x), top: px(y), right: px(x + w), bottom: px(y + h),
            ellipse: 0, rounded: false, bowl: false, inner: None, clip: None,
            notch: Some([px(shoulder), px(r)]), status,
        };
    }
    if anchor != IslandAnchor::Top && (shape.bowl == Some(true) || shape.ring.is_some()) {
        use IslandAnchor::*;
        let (cx, cy, rx, ry) = match anchor {
            Left => (0.0, y + h / 2.0, w, h / 2.0),
            Right => (WINDOW_WIDTH, y + h / 2.0, w, h / 2.0),
            TopLeft => (0.0, 0.0, w, h),
            TopRight => (WINDOW_WIDTH, 0.0, w, h),
            BottomLeft => (0.0, WINDOW_HEIGHT, w, h),
            BottomRight => (WINDOW_WIDTH, WINDOW_HEIGHT, w, h),
            Top => unreachable!(),
        };
        let bounds = |rx, ry| [px(cx - rx), px(cy - ry), px(cx + rx), px(cy + ry)];
        let [left, top, right, bottom] = bounds(rx, ry);
        let inner = shape.ring.filter(|&ring| ring.is_finite() && ring > 0.0)
            .map(|ring| ring.min(8.0).min(rx).min(ry))
            .map(|ring| bounds(rx - ring, ry - ring));
        return AppliedRegionKey {
            left, top, right, bottom, ellipse: 0, rounded: false, bowl: true, inner,
            clip: Some([0, 0, px(WINDOW_WIDTH), px(WINDOW_HEIGHT)]),
            notch: None,
            status,
        };
    }

    if acrylic && shape.pad != Some(0.0) {
        // Saat acrylic aktif: gunakan rounded region ketat agar efek blur tidak melebar keluar pill.
        let left = (x * safe_scale).floor() as i32;
        let right = ((x + w) * safe_scale).ceil() as i32;
        let bottom = ((y + h) * safe_scale).ceil() as i32;
        let r_px = (r * safe_scale).round() as i32;
        // Bila menempel di tepi atas (y <= 1px), geser top ke -r_px supaya sisi atas tetap rata menempel tepi layar.
        let top = if y <= 1.0 && r_px > 0 {
            -r_px
        } else {
            (y * safe_scale).floor() as i32
        };
        AppliedRegionKey {
            left,
            top,
            right,
            bottom,
            ellipse: (r_px * 2).max(0),
            rounded: r_px > 0,
            bowl: false,
            inner: None,
            clip: None,
            notch: None,
            status,
        }
    } else {
        // Mode standar (non-acrylic): rect + padding 16 px CSS dikali scale factor agar antialias & bayangan CSS tidak terpotong.
        let padding = shape.pad.filter(|p| p.is_finite()).map_or(16.0, |p| p.clamp(0.0, 16.0));
        let left = ((x - padding).max(0.0) * safe_scale).floor() as i32;
        let top = ((y - padding).max(0.0) * safe_scale).floor() as i32;
        let right = ((x + w + padding).min(WINDOW_WIDTH) * safe_scale).ceil() as i32;
        let bottom = ((y + h + padding).min(WINDOW_HEIGHT) * safe_scale).ceil() as i32;
        // [Claude 2026-11-30] Mangkuk: elips penuh berpusat di tepi atas (setengah atas di luar jendela).
        let bowl = shape.bowl == Some(true) && top == 0;
        AppliedRegionKey {
            left,
            top: if bowl { -bottom } else { top },
            right,
            bottom,
            ellipse: 0,
            rounded: false,
            bowl,
            inner: None,
            clip: None,
            notch: None,
            status,
        }
    }
}

#[cfg(all(test, windows))]
#[test]
fn notch_region_keeps_the_bezel_and_excludes_transparent_corners() {
    use windows::Win32::Graphics::Gdi::PtInRegion;

    let shape: IslandShape = serde_json::from_value(serde_json::json!({
        "x": 288.0, "y": 0.0, "w": 184.0, "h": 30.0, "radius": 14.0,
        "notchShoulder": 7.0, "pad": 0.0
    })).unwrap();
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let key = compute_region_key(shape, scale, false);
        let region = create_region(key).unwrap();
        let contains = |x: f64, y: f64| unsafe {
            PtInRegion(region, ((shape.x + x) * scale).round() as i32, (y * scale).round() as i32).as_bool()
        };
        let points = [contains(3.0, 0.0), contains(92.0, 28.0), contains(3.0, 10.0), contains(9.0, 26.0)];
        unsafe { let _ = DeleteObject(HGDIOBJ(region.0)); }
        assert_eq!(points, [true, true, false, false], "DPI scale {scale}");
    }
}

/// Terapkan `SetWindowRgn` untuk klik-tembus area di luar pulau; aman dipanggil 60x/detik.
#[cfg(windows)]
pub fn apply_island_region(
    window: &WebviewWindow,
    state: &AppState,
    shape: IslandShape,
    force: bool,
) -> Result<(), String> {
    if state.position_drag.load(Ordering::SeqCst) { return Ok(()); }
    let layout_changed = state.last_shape.read().is_ok_and(|last| {
        last.notch_shoulder.is_some() != shape.notch_shoulder.is_some()
    });
    if layout_changed {
        let layout = if shape.notch_shoulder.is_some() { LayoutMode::MacbookNotch } else { LayoutMode::Bowl };
        if let Ok(settings) = state.settings.read() {
            let position = settings.appearance.position.for_layout(layout).code();
            let previous = ISLAND_POSITION.swap(position, Ordering::Relaxed);
            if previous != position {
                if let Err(error) = position_island(window) {
                    ISLAND_POSITION.store(previous, Ordering::Relaxed);
                    return Err(error);
                }
            }
        }
    }
    if let Ok(mut guard) = state.last_shape.write() {
        *guard = shape;
    }
    // [Diubah oleh Gemini - 2026-11-29] Tandai panel terbuka/tertutup untuk penjadwalan loop idle v4.1.
    // [Diubah oleh Gemini - 2026-12-01] Turunkan target memori WebView2 saat idle dan bangunkan segera saat terbuka.
    let open = match shape.anchor.unwrap_or_default() {
        IslandAnchor::Top if shape.notch_shoulder.is_some() => shape.w > 316.0 || shape.h > 120.0,
        IslandAnchor::Top => shape.h > 50.0,
        IslandAnchor::Left | IslandAnchor::Right => shape.w > 8.0,
        _ => shape.ring.is_none() && shape.h > 0.5,
    };
    state.set_panel_open(open);
    if let Some(policy) = window.app_handle().try_state::<crate::memory::MemoryPolicy>() {
        if open {
            policy.wake_window(window);
        } else {
            policy.schedule_idle(window.app_handle(), window.label(), crate::memory::MAIN_IDLE_DELAY);
        }
    }
    apply_region_only(window, state, shape, force)
}

/// [Claude 2026-11-30] Pasang region tanpa mengubah `last_shape` (dipakai zona drop sementara saat menyeret file).
#[cfg(windows)]
pub fn apply_region_only(
    window: &WebviewWindow,
    state: &AppState,
    shape: IslandShape,
    force: bool,
) -> Result<(), String> {
    if state.position_drag.load(Ordering::SeqCst) { return Ok(()); }
    let acrylic = state
        .settings
        .read()
        .map(|s| s.appearance.acrylic)
        .unwrap_or(false);
    let hwnd = hwnd_of(window)?;
    let scale = unsafe {
        let dpi = GetDpiForWindow(hwnd);
        if dpi > 0 {
            dpi as f64 / 96.0
        } else {
            window.scale_factor().unwrap_or(1.0)
        }
    };

    let key = compute_region_key(shape, scale, acrylic);
    if !force {
        if let Ok(guard) = state.last_region.read() {
            if *guard == Some(key) {
                return Ok(());
            }
        }
    }

    unsafe {
        let rgn = create_region(key)?;
        // Setelah SetWindowRgn berhasil (non-zero), sistem Windows mengambil alih kepemilikan HRGN.
        // Hanya hapus manual bila SetWindowRgn gagal agar tidak bocor GDI handle.
        let res = SetWindowRgn(hwnd, Some(rgn), true);
        if res == 0 {
            let _ = DeleteObject(HGDIOBJ(rgn.0));
            return Err("SetWindowRgn gagal".to_string());
        }
    }

    let [live, hud, device] = key.status;
    apply_status_activation(hwnd, [if key.notch.is_some() { live } else { None }, hud, device]);
    if let Ok(mut guard) = state.last_region.write() {
        *guard = Some(key);
    }
    Ok(())
}

#[cfg(windows)]
fn apply_status_activation(hwnd: HWND, rects: [Option<[i32; 5]>; 3]) {
    *PASSIVE_STATUS.lock().unwrap_or_else(|e| e.into_inner()) = rects;
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let passive = WS_EX_NOACTIVATE.0 as isize;
        let next = if rects.iter().any(Option::is_some) { style | passive } else { style & !passive };
        if next != style {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);
            let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0,
                SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOOWNERZORDER | SWP_NOZORDER);
        }
    }
}

#[cfg(windows)]
fn notch_region(key: AppliedRegionKey, [shoulder, radius]: [i32; 2]) -> HRGN {
    // Match the four circular arcs in src/notch.ts before rounding to physical pixels.
    use std::f64::consts::FRAC_PI_2;
    let [left, top, right, bottom] = [key.left, key.top, key.right, key.bottom];
    let mut points = Vec::with_capacity(68);
    for (x, y, r, from, to) in [
        (left, top + shoulder, shoulder, -1.0, 0.0),
        (left + shoulder + radius, bottom - radius, radius, 2.0, 1.0),
        (right - shoulder - radius, bottom - radius, radius, 1.0, 0.0),
        (right, top + shoulder, shoulder, 2.0, 3.0),
    ] {
        for step in 0..=16 {
            let angle = (from + (to - from) * f64::from(step) / 16.0) * FRAC_PI_2;
            points.push(POINT {
                x: x + (f64::from(r) * angle.cos()).round() as i32,
                y: y + (f64::from(r) * angle.sin()).round() as i32,
            });
        }
    }
    unsafe { CreatePolygonRgn(&points, ALTERNATE) }
}

/// Buat HRGN, potong elips di tepi jendela, dan kosongkan pusat cincin bila ada.
#[cfg(windows)]
fn create_region(key: AppliedRegionKey) -> Result<HRGN, String> {
    unsafe {
        let region = if let Some(notch) = key.notch {
            notch_region(key, notch)
        } else if key.bowl {
            CreateEllipticRgn(key.left, key.top, key.right, key.bottom)
        } else if key.rounded {
            CreateRoundRectRgn(key.left, key.top, key.right, key.bottom, key.ellipse, key.ellipse)
        } else {
            CreateRectRgn(key.left, key.top, key.right, key.bottom)
        };
        if region.0.is_null() {
            return Err("gagal membuat HRGN".to_string());
        }
        let combine = |other: HRGN, mode| {
            if other.0.is_null() {
                return false;
            }
            let ok = CombineRgn(Some(region), Some(region), Some(other), mode).0 != 0;
            let _ = DeleteObject(HGDIOBJ(other.0));
            ok
        };
        let inner_ok = key.inner.is_none_or(|[l, t, r, b]| combine(CreateEllipticRgn(l, t, r, b), RGN_DIFF));
        let clip_ok = key.clip.is_none_or(|[l, t, r, b]| combine(CreateRectRgn(l, t, r, b), RGN_AND));
        let statuses_ok = key.notch.is_some() || key.status.into_iter().flatten().all(|[l, t, r, b, d]| {
            combine(CreateRoundRectRgn(l, t, r, b, d, d), RGN_OR)
        });
        if !inner_ok || !clip_ok || !statuses_ok {
            let _ = DeleteObject(HGDIOBJ(region.0));
            return Err("gagal menggabungkan HRGN".to_string());
        }
        Ok(region)
    }
}

/// Terapkan atau hapus efek acrylic Windows via `window-vibrancy`, lalu segarkan region jendela.
pub fn apply_acrylic_setting(window: &WebviewWindow, state: &AppState, enabled: bool) {
    let res = if enabled {
        window_vibrancy::apply_acrylic(window, Some((18, 22, 34, 150)))
    } else {
        window_vibrancy::clear_acrylic(window)
    };
    if let Err(err) = res {
        eprintln!("[acrylic] gagal menerapkan acrylic={enabled}: {err}");
    }

    let shape = state.last_shape.read().map(|g| *g).unwrap_or_else(|_| {
        let style = state
            .settings
            .read()
            .map(|s| s.appearance.idle_style)
            .unwrap_or_default();
        IslandShape::default_for_style(style)
    });
    if let Err(err) = apply_island_region(window, state, shape, true) {
        eprintln!("[acrylic] gagal menyegarkan region setelah toggle acrylic: {err}");
    }
}

/// Cek apakah ada aplikasi layar penuh (game D3D, video fullscreen, presentasi) via SHQueryUserNotificationState.
#[cfg(windows)]
pub fn is_fullscreen_app_active() -> bool {
    unsafe {
        match SHQueryUserNotificationState() {
            Ok(state) => {
                state == QUNS_BUSY
                    || state == QUNS_RUNNING_D3D_FULL_SCREEN
                    || state == QUNS_PRESENTATION_MODE
            }
            Err(_) => false,
        }
    }
}

/// Sinkronkan status visibilitas efektif, emit `island://visibility`, dan atur jendela OS tanpa mencuri fokus.
pub fn reconcile_visibility(app: &AppHandle, state: &AppState) {
    let next = state.effective_visibility();
    let changed = {
        let mut guard = match state.last_visibility.write() {
            Ok(g) => g,
            Err(_) => return,
        };
        if *guard == next {
            false
        } else {
            *guard = next;
            true
        }
    };

    crate::tray::refresh(state);

    if !changed {
        return;
    }

    state.notify_loops();
    let gen = state.visibility_gen.fetch_add(1, Ordering::SeqCst) + 1;

    if next.visible {
        if let Some(window) = app.get_webview_window("main") {
            let _ = configure_window_styles(&window);
            let _ = position_island(&window);
            let shape = state.last_shape.read().map(|g| *g).unwrap_or_else(|_| {
                let style = state
                    .settings
                    .read()
                    .map(|s| s.appearance.idle_style)
                    .unwrap_or_default();
                IslandShape::default_for_style(style)
            });
            let _ = apply_island_region(&window, state, shape, true);
            let _ = show_no_activate(&window);
        }
        if state.is_panel_open() {
            if let Some(policy) = app.try_state::<crate::memory::MemoryPolicy>() {
                policy.wake(app, "main");
            }
        }
        let _ = app.emit(EVENT_VISIBILITY, next);
    } else {
        // Emit lebih dulu supaya UI bisa menjalankan animasi tetes terserap ke atas (~400 ms),
        // lalu sembunyikan jendela OS jika status masih tersembunyi.
        if let Some(policy) = app.try_state::<crate::memory::MemoryPolicy>() {
            policy.schedule_idle(app, "main", crate::memory::HIDDEN_IDLE_DELAY);
        }
        let _ = app.emit(EVENT_VISIBILITY, next);
        let app_clone = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(450)).await;
            let state = app_clone.state::<AppState>();
            if state.visibility_gen.load(Ordering::SeqCst) == gen
                && !state.effective_visibility().visible
            {
                if let Some(window) = app_clone.get_webview_window("main") {
                    let _ = hide_window_os(&window);
                }
            }
        });
    }
}

/// Buka URL HTTPS di browser bawaan Windows via ShellExecuteW (tanpa shell `cmd /c`).
#[cfg(windows)]
pub fn open_https_url(url: &str) -> Result<(), String> {
    let parsed = reqwest::Url::parse(url).map_err(|_| "URL tidak valid".to_string())?;
    if parsed.scheme() != "https" || parsed.host().is_none() {
        return Err("Hanya URL https:// yang diizinkan".to_string());
    }
    let normalized = parsed.as_str();
    if normalized.chars().any(|c| c.is_control()) {
        return Err("URL mengandung karakter kontrol".to_string());
    }

    let op: Vec<u16> = "open\0".encode_utf16().collect();
    let target: Vec<u16> = normalized
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let res = ShellExecuteW(
            None,
            windows::core::PCWSTR(op.as_ptr()),
            windows::core::PCWSTR(target.as_ptr()),
            windows::core::PCWSTR::null(),
            windows::core::PCWSTR::null(),
            SW_SHOWNORMAL,
        );
        if (res.0 as isize) <= 32 {
            return Err(format!("ShellExecuteW gagal (kode {})", res.0 as isize));
        }
    }
    Ok(())
}

/// Skala DPI jendela (1.0 = 96 DPI).
#[cfg(windows)]
fn window_scale(window: &WebviewWindow, hwnd: HWND) -> f64 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi > 0 {
        dpi as f64 / 96.0
    } else {
        window.scale_factor().unwrap_or(1.0)
    }
}

/// [Claude 2026-11-30] Kotak layar fisik sebuah bentuk (tanpa padding bila `pad = Some(0)`).
#[cfg(windows)]
pub fn shape_screen_rect(window: &WebviewWindow, shape: IslandShape) -> Option<crate::drag_zone::Rect> {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
    let hwnd = hwnd_of(window).ok()?;
    let key = compute_region_key(shape, window_scale(window, hwnd), false);
    let mut rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rect).ok()? };
    Some(crate::drag_zone::Rect {
        left: rect.left + key.left,
        top: rect.top + key.top,
        right: rect.left + key.right,
        bottom: rect.top + key.bottom,
    })
}

/// [Claude 2026-11-30] Zona drop sementara: perluas region garis idle selama file/objek diseret dari tempat lain.
/// Hanya membaca status tombol (`GetAsyncKeyState`) dan posisi kursor; tanpa hook global.
#[cfg(windows)]
pub fn spawn_drag_zone_loop(app: tauri::AppHandle) {
    use crate::drag_zone::{drop_zone_for, DragZoneTracker, ZoneAction};
    use tauri::Manager;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

    std::thread::spawn(move || {
        let mut tracker = DragZoneTracker::default();
        let mut was_held = false;
        loop {
            std::thread::sleep(std::time::Duration::from_millis(40));
            // GetAsyncKeyState membaca tombol fisik; kiri atau kanan (seret kanan juga bisa menjatuhkan file).
            let held = unsafe {
                (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0
                    || (GetAsyncKeyState(VK_RBUTTON.0 as i32) as u16 & 0x8000) != 0
            };
            if held && !was_held {
                // Drag file selalu diawali tekanan tombol: pastikan penerima drop kita masih terpasang
                // (WebView2 bisa menggantinya). Murah: beberapa GetPropW, daftar ulang hanya bila berubah.
                if let Some(window) = app.get_webview_window("main") {
                    let owner = window.clone();
                    let _ = window.run_on_main_thread(move || crate::drop_target::ensure_registered(&owner));
                }
            }
            was_held = held;
            if !held && !tracker.active() {
                tracker.tick(false, (0, 0), None);
                continue;
            }
            let Some(window) = app.get_webview_window("main") else { continue };
            let state = app.state::<AppState>();
            let shape = state.last_shape.read().map(|g| *g).unwrap_or_else(|_| IslandShape::default_idle());
            let zone = drop_zone_for(shape);
            let rect = zone.and_then(|z| shape_screen_rect(&window, z));
            let mut point = POINT::default();
            let cursor = if unsafe { GetCursorPos(&mut point) }.is_ok() { (point.x, point.y) } else { (i32::MIN, i32::MIN) };
            let action = tracker.tick(held, cursor, rect);
            if action == ZoneAction::Idle {
                continue;
            }
            let handle = app.clone();
            let owner = window.clone();
            let _ = window.run_on_main_thread(move || {
                let state = handle.state::<AppState>();
                let _ = match (action, zone) {
                    (ZoneAction::Expand, Some(zone))
                        if state.last_shape.read().is_ok_and(|latest| *latest == shape) =>
                    {
                        if let Some(policy) = handle.try_state::<crate::memory::MemoryPolicy>() {
                            policy.wake_window(&owner);
                        }
                        apply_region_only(&owner, &state, zone, false)
                    }
                    (ZoneAction::Restore, _) => {
                        let shape = state.last_shape.read().map(|g| *g).unwrap_or_else(|_| IslandShape::default_idle());
                        apply_region_only(&owner, &state, shape, true)
                    }
                    _ => Ok(()),
                };
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_xy_uses_monitor_edges_and_work_area_height() {
        use crate::settings::IslandPosition::*;
        let m = MonitorMetrics {
            monitor: Rect { left: -1920, top: -1080, right: 0, bottom: 0 },
            work: Rect { left: -1920, top: -1050, right: 0, bottom: -48 },
            scale: 1.5,
        };
        let cases = [
            (TopCenter, (-1530, -1080)),
            (TopLeft, (-1920, -1080)),
            (TopRight, (-1140, -1080)),
            (LeftCenter, (-1920, -894)),
            (RightCenter, (-1140, -894)),
            (CornerTopLeft, (-1920, -1080)),
            (CornerTopRight, (-1140, -1080)),
            (CornerBottomLeft, (-1920, -738)),
            (CornerBottomRight, (-1140, -738)),
        ];
        for (position, xy) in cases {
            assert_eq!(window_xy(position.code(), m, 1140, 690), xy, "{position:?}");
        }
        assert_eq!(window_xy(255, m, 1140, 690), (-1530, -1080));
    }

    #[test]
    fn new_bowls_are_ellipses_centered_on_their_anchors() {
        use IslandAnchor::*;
        let cases = [
            (Left, 0.0, 10.0, 228.0, 440.0, [-342, 15, 342, 675], [150, 345], [300, 550]),
            (Right, 532.0, 10.0, 228.0, 440.0, [798, 15, 1482, 675], [990, 345], [840, 550]),
            (TopLeft, 0.0, 0.0, 300.0, 300.0, [-450, -450, 450, 450], [150, 150], [380, 380]),
            (TopRight, 460.0, 0.0, 300.0, 300.0, [690, -450, 1590, 450], [990, 150], [760, 380]),
            (BottomLeft, 0.0, 160.0, 300.0, 300.0, [-450, 240, 450, 1140], [150, 540], [380, 310]),
            (BottomRight, 460.0, 160.0, 300.0, 300.0, [690, 240, 1590, 1140], [990, 540], [760, 310]),
        ];
        for (anchor, x, y, w, h, bounds, inside, outside) in cases {
            let shape = IslandShape { x, y, w, h, radius: 0.0, pad: None, bowl: Some(true), anchor: Some(anchor), ring: None, status: None, notch_shoulder: None };
            let key = compute_region_key(shape, 1.5, false);
            assert!(key.bowl);
            assert_eq!([key.left, key.top, key.right, key.bottom], bounds);
            assert_eq!(key.inner, None);
            assert_eq!(key.clip, Some([0, 0, 1140, 690]));
            assert_eq!(key, compute_region_key(shape, 1.5, true));
            assert_gdi_region(key, inside, outside);
        }
    }

    #[test]
    fn new_idle_regions_keep_the_desktop_clickable() {
        use crate::settings::{IdleStyle, IslandPosition::*};
        for scale in [1.0, 1.25, 1.5] {
            for position in [LeftCenter, RightCenter] {
                let idle = IslandShape::initial(IdleStyle::Glowline, position);
                let key = compute_region_key(idle, scale, false);
                assert!(!key.bowl);
                assert_eq!((key.right - key.left, key.bottom - key.top),
                    ((8.0 * scale) as i32, (220.0 * scale) as i32));
                assert_eq!(key, compute_region_key(idle, scale, true));
            }
            for (position, cx, cy, dx, dy) in [
                (CornerTopLeft, 0.0, 0.0, 1.0, 1.0),
                (CornerTopRight, WINDOW_WIDTH, 0.0, -1.0, 1.0),
                (CornerBottomLeft, 0.0, WINDOW_HEIGHT, 1.0, -1.0),
                (CornerBottomRight, WINDOW_WIDTH, WINDOW_HEIGHT, -1.0, -1.0),
            ] {
                let idle = IslandShape::initial(IdleStyle::Glowline, position);
                let key = compute_region_key(idle, scale, false);
                let inner = key.inner.unwrap();
                assert!(key.bowl);
                assert_eq!(inner[0] - key.left, (8.0 * scale) as i32);
                let p = |x, y| [((cx + dx * x) * scale) as i32, ((cy + dy * y) * scale) as i32];
                assert_gdi_region(key, p(57.0, 56.0), p(45.0, 45.0));
                assert_gdi_region(key, p(57.0, 56.0), p(46.0, 32.0));
                assert_gdi_region(key, p(57.0, 56.0), p(-5.0, 79.0));
            }
        }
    }

    #[cfg(windows)]
    fn assert_gdi_region(key: AppliedRegionKey, [ix, iy]: [i32; 2], [ox, oy]: [i32; 2]) {
        use windows::Win32::Graphics::Gdi::PtInRegion;
        let region = create_region(key).unwrap();
        unsafe {
            let inside = PtInRegion(region, ix, iy).as_bool();
            let outside = PtInRegion(region, ox, oy).as_bool();
            let _ = DeleteObject(HGDIOBJ(region.0));
            assert!(inside, "inside {ix}, {iy}");
            assert!(!outside, "outside {ox}, {oy}");
        }
    }

    #[cfg(not(windows))]
    fn assert_gdi_region(_: AppliedRegionKey, _: [i32; 2], _: [i32; 2]) {}

    #[test]
    fn region_non_acrylic_adds_16px_padding_scaled() {
        let shape = IslandShape::default_idle(); // x=348, y=0, w=64, h=34
        let k = compute_region_key(shape, 1.5, false);
        assert!(!k.rounded);
        // (348-16)*1.5 = 498, (348+64+16)*1.5 = 642, bottom = (34+16)*1.5 = 75
        assert_eq!(k.left, 498);
        assert_eq!(k.top, 0);
        assert_eq!(k.right, 642);
        assert_eq!(k.bottom, 75);
    }

    #[test]
    fn region_acrylic_is_rounded_and_clamped_top() {
        let shape = IslandShape {
            x: 270.0,
            y: 0.0,
            w: 220.0,
            h: 38.0,
            radius: 19.0,
            pad: None,
            bowl: None,
            anchor: None,
            ring: None,
            status: None,
            notch_shoulder: None,
        };
        let k = compute_region_key(shape, 1.0, true);
        assert!(k.rounded);
        assert_eq!(k.left, 270);
        assert_eq!(k.top, -19);
        assert_eq!(k.right, 490);
        assert_eq!(k.bottom, 38);
        assert_eq!(k.ellipse, 38);
    }

    /// [Claude 2026-11-30] Mangkuk hover: region elips (pusat di tepi atas) agar sudut kosong kiri/kanan
    /// tidak menghalangi klik ke aplikasi di belakangnya.
    #[test]
    fn region_bowl_is_elliptic_half_with_padding() {
        let bowl = IslandShape { x: 160.0, y: 0.0, w: 440.0, h: 136.0, radius: 0.0, pad: None, bowl: Some(true), anchor: None, ring: None, status: None, notch_shoulder: None };
        let k = compute_region_key(bowl, 1.5, false);
        assert!(k.bowl);
        // x: (160-16)*1.5=216 .. (600+16)*1.5=924; dasar (136+16)*1.5=228; elips dicerminkan ke atas tepi layar.
        assert_eq!((k.left, k.top, k.right, k.bottom), (216, -228, 924, 228));
        let rect = IslandShape { bowl: None, ..bowl };
        assert!(!compute_region_key(rect, 1.5, false).bowl);
    }

    #[cfg(windows)]
    #[test]
    fn status_pills_extend_the_region_without_filling_the_gap_at_high_dpi() {
        let mut shape = IslandShape::default_for_style(crate::settings::IdleStyle::Glowline);
        shape.status = Some(crate::state::StatusRegions {
            live: Some(StatusRect { x: 335.0, y: 12.0, w: 90.0, h: 24.0 }),
            hud: Some(StatusRect { x: 284.0, y: 40.0, w: 192.0, h: 38.0 }),
            device: Some(StatusRect { x: 0.0, y: 150.0, w: f64::NAN, h: 40.0 }),
        });
        let key = compute_region_key(shape, 1.5, false);
        assert_eq!(key.status[2], None);
        assert_gdi_region(key, [570, 7], [570, 15]);
        assert_gdi_region(key, [570, 33], [570, 57]);
        assert_gdi_region(key, [570, 90], [120, 90]);
    }

    #[test]
    fn region_zero_size_produces_empty_region() {
        let shape = IslandShape {
            x: 100.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
            radius: 0.0,
            pad: None,
            bowl: None,
            anchor: None,
            ring: None,
            status: None,
            notch_shoulder: None,
        };
        let k = compute_region_key(shape, 1.25, false);
        assert_eq!((k.left, k.top, k.right, k.bottom), (0, 0, 0, 0));
    }

    #[test]
    fn region_glowline_idle_and_drag_progression_are_valid() {
        // [Claude 2026-11-30] Bug user: garis idle menutup tab browser di bawahnya karena region 48 px fisik
        // (16 px tinggi + padding 16 px). Garis kini hanya setinggi glow (8 px) dan tanpa padding.
        let idle = IslandShape::default_for_style(crate::settings::IdleStyle::Glowline);
        assert_eq!((idle.w, idle.h, idle.pad), (220.0, 8.0, Some(0.0)));
        // Pada scale 1.5: 270*1.5=405 .. 490*1.5=735, bottom = 8*1.5 = 12 px fisik
        let k_idle = compute_region_key(idle, 1.5, false);
        assert_eq!((k_idle.left, k_idle.top, k_idle.right, k_idle.bottom), (405, 0, 735, 12));

        // Simulasi drag 60 Hz: tinggi & lebar membesar halus dari 16px ke 150px
        let drag_40 = IslandShape {
            x: 240.0,
            y: 0.0,
            w: 280.0,
            h: 56.0,
            radius: 16.0,
            pad: None,
            bowl: None,
            anchor: None,
            ring: None,
            status: None,
            notch_shoulder: None,
        };
        let k_drag = compute_region_key(drag_40, 1.5, false);
        assert_eq!((k_drag.left, k_drag.top, k_drag.right, k_drag.bottom), (336, 0, 804, 108));
        assert!(k_drag.bottom > k_idle.bottom);
    }

    #[cfg(windows)]
    #[test]
    fn overlay_styles_strip_caption_and_edges_and_set_popup() {
        // Style bawaan tao 0.38.0 untuk jendela decorations:false (terbukti memicu kotak putih):
        let tao_style: u32 = 0x14CB_0000;
        let tao_ex: u32 = 0x0000_0198;
        let (style, ex) = compute_overlay_styles(tao_style, tao_ex);
        assert_eq!(style & WS_CAPTION.0, 0);
        assert_eq!(style & WS_SYSMENU.0, 0);
        assert_eq!(style & WS_BORDER.0, 0);
        assert_eq!(style & WS_DLGFRAME.0, 0);
        assert_eq!(style & WS_THICKFRAME.0, 0);
        assert_eq!(style & WS_MINIMIZEBOX.0, 0);
        assert_eq!(style & WS_MAXIMIZEBOX.0, 0);
        assert_ne!(style & WS_POPUP.0, 0);
        assert_ne!(style & WS_CLIPSIBLINGS.0, 0);
        assert_ne!(style & WS_CLIPCHILDREN.0, 0);
        assert_ne!(ex & WS_EX_TOOLWINDOW.0, 0);
        assert_eq!(ex & WS_EX_APPWINDOW.0, 0);
        assert_eq!(ex & WS_EX_WINDOWEDGE.0, 0);
    }
}
