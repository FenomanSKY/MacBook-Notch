use crate::{
    i18n::{self, Message},
    settings::IslandPosition,
    state::AppState,
};
use tauri::{
    AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};
use windows::Win32::{
    Foundation::HWND,
    Graphics::Gdi::{CreateRoundRectRgn, DeleteObject, SetWindowRgn},
    UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, ShowWindow, GWL_EXSTYLE, SW_HIDE, WS_EX_NOACTIVATE,
    },
};

pub const LABEL: &str = "voice-pill";
const WIDTH: f64 = 320.0;
const LISTENING_HEIGHT: f64 = 76.0;
const INTERACTIVE_HEIGHT: f64 = 144.0;

pub fn sync(app: &AppHandle, visible: bool, interactive: bool) {
    let owner = app.clone();
    let _ = app.run_on_main_thread(move || {
        if !visible {
            if let Some(window) = owner.get_webview_window(LABEL) {
                if let Ok(hwnd) = window.hwnd() {
                    unsafe {
                        let _ = ShowWindow(HWND(hwnd.0), SW_HIDE);
                    }
                }
            }
            // [Diubah oleh Gemini - 2026-12-01] Turunkan target memori pil dikte saat tersembunyi.
            if let Some(policy) = owner.try_state::<crate::memory::MemoryPolicy>() {
                policy.schedule_idle(&owner, LABEL, crate::memory::VOICE_PILL_IDLE_DELAY);
            }
            return;
        }
        let window = if let Some(window) = owner.get_webview_window(LABEL) {
            window
        } else {
            let title = i18n::text(i18n::language(&owner.state::<AppState>()), Message::Voice);
            let mut builder =
                WebviewWindowBuilder::new(&owner, LABEL, WebviewUrl::App("voice-pill.html".into()))
                    .title(title)
                    .inner_size(WIDTH, LISTENING_HEIGHT)
                    .transparent(true)
                    .decorations(false)
                    .always_on_top(true)
                    .skip_taskbar(true)
                    .resizable(false)
                    .shadow(false)
                    .focused(false)
                    .focusable(false)
                    .visible(false);
            if let Some(profile) = super::test_profile().or_else(crate::memory::test_profile) {
                builder = builder.data_directory(profile);
            }
            let Ok(window) = builder.build() else {
                return;
            };
            if let Ok(hwnd) = window.hwnd() {
                let hwnd = HWND(hwnd.0);
                unsafe {
                    let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                    SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | WS_EX_NOACTIVATE.0 as isize);
                }
            }
            window
        };
        if let Some(policy) = owner.try_state::<crate::memory::MemoryPolicy>() {
            policy.wake_window(&window);
        }
        place(&owner, &window, interactive);
        let _ = window.set_ignore_cursor_events(!interactive);
        let _ = crate::window_win::show_no_activate(&window);
    });
}

fn place(app: &AppHandle, window: &WebviewWindow, interactive: bool) {
    let Some(main) = app.get_webview_window("main") else {
        return;
    };
    let Ok(monitor) = crate::window_win::primary_monitor_metrics(&main) else {
        return;
    };
    let state = app.state::<AppState>();
    let settings = state
        .settings
        .read()
        .map(|value| value.appearance.clone())
        .unwrap_or_default();
    let scale = monitor.scale;
    let width = (WIDTH * scale).round() as i32;
    let logical_height = if interactive {
        INTERACTIVE_HEIGHT
    } else {
        LISTENING_HEIGHT
    };
    let height = (logical_height * scale).round() as i32;
    let gap = (10.0 * scale).round() as i32;
    let inset = (42.0 * scale * settings.scale).round() as i32;
    let work = monitor.work;
    let right = work.right - width - gap;
    let center_x = work.left + (work.right - work.left - width) / 2;
    let center_y = work.top + (work.bottom - work.top - height) / 2;
    use IslandPosition::*;
    let (x, y) = match settings.position {
        TopCenter => (center_x, monitor.monitor.top + inset),
        TopLeft | CornerTopLeft => (work.left + gap, monitor.monitor.top + inset),
        TopRight | CornerTopRight => (right, monitor.monitor.top + inset),
        LeftCenter => (monitor.monitor.left + inset, center_y),
        RightCenter => (monitor.monitor.right - width - inset, center_y),
        CornerBottomLeft => (work.left + gap, work.bottom - height - inset),
        CornerBottomRight => (right, work.bottom - height - inset),
    };
    let _ = window.set_position(PhysicalPosition::new(
        x.clamp(work.left, (work.right - width).max(work.left)),
        y.clamp(work.top, (work.bottom - height).max(work.top)),
    ));
    let _ = window.set_size(PhysicalSize::new(width as u32, height as u32));
    if let Ok(hwnd) = window.hwnd() {
        let round = (32.0 * scale).round() as i32;
        unsafe {
            let region = CreateRoundRectRgn(0, 0, width + 1, height + 1, round, round);
            if SetWindowRgn(HWND(hwnd.0), Some(region), true) == 0 {
                let _ = DeleteObject(region.into());
            }
        }
    }
}
