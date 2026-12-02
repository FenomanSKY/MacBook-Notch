// [Astra 2026-11-29]
// [Diubah oleh Gemini - 2026-12-01] Aturan ketat v16+: tutup tab browser otomatis via UIA active-tab Invoke + cadangan SendInput Ctrl+W aman (anti Ctrl+Shift+W), deteksi domain dalam query/judul, wake WebView2 sebelum notif peringatan.

use crate::{
    desktop::Apartment,
    guard::{now_ms, GuardManager, StrictMode, EVENT_GUARD_ALERT},
    guard_watch::*,
    memory::MemoryPolicy,
    screentime::{ScreenTimeDay, Store},
    state::AppState,
};
use chrono::{Local, NaiveDate, Timelike};
use std::{
    cell::Cell,
    collections::HashMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicU32, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager, State};
use windows::{
    core::{BOOL, PWSTR},
    Win32::{
        Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WPARAM},
        System::{
            Com::*,
            StationsAndDesktops::{GetThreadDesktop, GetUserObjectInformationW, UOI_IO},
            SystemInformation::GetTickCount64,
            Threading::*,
        },
        UI::{
            Accessibility::*,
            Input::KeyboardAndMouse::{
                GetAsyncKeyState, GetLastInputInfo, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD,
                KEYBDINPUT, KEYEVENTF_KEYUP, LASTINPUTINFO, VIRTUAL_KEY, VK_CONTROL, VK_LMENU,
                VK_LSHIFT, VK_LWIN, VK_MENU, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT,
            },
            WindowsAndMessaging::*,
        },
    },
};

const OBSERVE: u32 = WM_APP + 71;
const RECONFIGURE: u32 = WM_APP + 72;
thread_local! {static QUEUED: Cell<bool>=const{Cell::new(false)};}

unsafe extern "system" fn on_event(
    _: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    if hwnd != GetForegroundWindow()
        || (event == EVENT_OBJECT_NAMECHANGE && (object != OBJID_WINDOW.0 || child != 0))
    {
        return;
    }
    QUEUED.with(|q| {
        if !q.replace(true)
            && PostThreadMessageW(GetCurrentThreadId(), OBSERVE, WPARAM(0), LPARAM(0)).is_err()
        {
            q.set(false)
        }
    });
}

fn receives_input() -> bool {
    // A lock screen or secure desktop takes input away from this thread's desktop.
    unsafe {
        let Ok(desktop) = GetThreadDesktop(GetCurrentThreadId()) else {
            return false;
        };
        let mut active = BOOL::default();
        GetUserObjectInformationW(
            HANDLE(desktop.0),
            UOI_IO,
            Some((&raw mut active).cast()),
            std::mem::size_of::<BOOL>() as u32,
            None,
        )
        .is_ok()
            && active.as_bool()
    }
}

fn process(hwnd: HWND) -> Option<(u32, PathBuf)> {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = vec![0u16; 32768];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(handle);
        ok.ok()?;
        Some((
            pid,
            PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])),
        ))
    }
}

struct AddressBarInfo {
    value: String,
    focused: bool,
}

// Traverse browser chrome only. Never descend into web documents or inspect page form fields.
fn address_bar_info(uia: &IUIAutomation, hwnd: HWND) -> Option<AddressBarInfo> {
    unsafe {
        let root = uia.ElementFromHandle(hwnd).ok()?;
        let walker = uia.ControlViewWalker().ok()?;
        let mut stack = vec![root];
        let mut visited = 0;
        while let Some(el) = stack.pop() {
            visited += 1;
            if visited > 160 {
                break;
            }
            let ty = el.CurrentControlType().ok()?;
            if ty == UIA_DocumentControlTypeId {
                continue;
            }
            if ty == UIA_EditControlTypeId {
                if el.CurrentIsPassword().ok()?.as_bool() {
                    continue;
                }
                let id = el
                    .CurrentAutomationId()
                    .unwrap_or_default()
                    .to_string()
                    .to_lowercase();
                let class = el
                    .CurrentClassName()
                    .unwrap_or_default()
                    .to_string()
                    .to_lowercase();
                let name = el
                    .CurrentName()
                    .unwrap_or_default()
                    .to_string()
                    .to_lowercase();
                if id == "urlbar-input"
                    || id == "addresseditbox"
                    || class.contains("omnibox")
                    || [
                        "address and search bar",
                        "search or enter web address",
                        "bilah alamat dan penelusuran",
                        "address bar",
                    ]
                    .contains(&name.as_str())
                {
                    let focused = el
                        .CurrentHasKeyboardFocus()
                        .map(|b| b.as_bool())
                        .unwrap_or(false);
                    let value: IUIAutomationValuePattern =
                        el.GetCurrentPatternAs(UIA_ValuePatternId).ok()?;
                    let text = value.CurrentValue().ok()?.to_string();
                    return Some(AddressBarInfo {
                        value: text,
                        focused,
                    });
                }
                continue;
            }
            let mut child = walker.GetFirstChildElement(&el);
            let mut children = Vec::new();
            while let Ok(element) = child {
                if children.len() + stack.len() + visited >= 160 {
                    break;
                }
                child = walker.GetNextSiblingElement(&element);
                children.push(element);
            }
            stack.extend(children.into_iter().rev());
        }
    }
    None
}

fn address_bar(uia: &IUIAutomation, hwnd: HWND, require_committed: bool) -> Option<String> {
    let info = address_bar_info(uia, hwnd)?;
    if require_committed && info.focused {
        return None;
    }
    Some(info.value)
}

fn is_close_button_label(name: &str, automation_id: &str) -> bool {
    let n = name.trim().to_lowercase();
    let id = automation_id.trim().to_lowercase();
    id.contains("close")
        || n == "close"
        || n == "tutup"
        || n.starts_with("close ")
        || n.starts_with("tutup ")
        || n.contains("close tab")
        || n.contains("tutup tab")
        || n.contains("schließen")
        || n.contains("fermer")
        || n.contains("cerrar")
}

/// Tutup tab aktif secara bedah lewat UI Automation (Invoke pada tombol tutup TabItem yang terpilih).
/// Tidak pernah menyentuh keyboard global sehingga kebal bentrok Shift (Ctrl+Shift+W).
fn try_close_tab_uia(uia: &IUIAutomation, hwnd: HWND) -> bool {
    unsafe {
        let Ok(root) = uia.ElementFromHandle(hwnd) else {
            return false;
        };
        let Ok(walker) = uia.ControlViewWalker() else {
            return false;
        };
        let mut stack = vec![root];
        let mut visited = 0usize;
        while let Some(el) = stack.pop() {
            visited += 1;
            if visited > 260 {
                break;
            }
            let Ok(ty) = el.CurrentControlType() else {
                continue;
            };
            if ty == UIA_DocumentControlTypeId {
                continue;
            }
            if ty == UIA_TabItemControlTypeId {
                let selected = el
                    .GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(
                        UIA_SelectionItemPatternId,
                    )
                    .ok()
                    .and_then(|pat| pat.CurrentIsSelected().ok())
                    .map(|b| b.as_bool())
                    .unwrap_or(false);
                if selected {
                    // Cari tombol tutup di dalam TabItem terpilih saja (subtree kecil <= 16 node).
                    let mut tab_stack = vec![el];
                    let mut tab_visited = 0usize;
                    while let Some(node) = tab_stack.pop() {
                        tab_visited += 1;
                        if tab_visited > 16 {
                            break;
                        }
                        if node.CurrentControlType().ok() == Some(UIA_ButtonControlTypeId) {
                            let name = node.CurrentName().unwrap_or_default().to_string();
                            let auto_id = node.CurrentAutomationId().unwrap_or_default().to_string();
                            if is_close_button_label(&name, &auto_id) {
                                if let Ok(invoke) = node.GetCurrentPatternAs::<IUIAutomationInvokePattern>(
                                    UIA_InvokePatternId,
                                ) {
                                    if invoke.Invoke().is_ok() {
                                        return true;
                                    }
                                }
                            }
                        }
                        let mut c = walker.GetFirstChildElement(&node);
                        let mut kids = Vec::new();
                        while let Ok(kid) = c {
                            if kids.len() + tab_stack.len() + tab_visited >= 16 {
                                break;
                            }
                            c = walker.GetNextSiblingElement(&kid);
                            kids.push(kid);
                        }
                        tab_stack.extend(kids.into_iter().rev());
                    }
                    return false;
                }
                continue;
            }
            let mut child = walker.GetFirstChildElement(&el);
            let mut children = Vec::new();
            while let Ok(element) = child {
                if children.len() + stack.len() + visited >= 260 {
                    break;
                }
                child = walker.GetNextSiblingElement(&element);
                children.push(element);
            }
            stack.extend(children.into_iter().rev());
        }
    }
    false
}

fn key_input(vk: VIRTUAL_KEY, key_up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if key_up { KEYEVENTF_KEYUP } else { Default::default() },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn is_vk_down(vk: VIRTUAL_KEY) -> bool {
    unsafe { (GetAsyncKeyState(i32::from(vk.0)) as u16 & 0x8000) != 0 }
}

fn is_browser_target(hwnd: HWND, pid: u32) -> bool {
    !hwnd.is_invalid()
        && process(hwnd).is_some_and(|(current, path)| {
            current == pid
                && path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .is_some_and(is_browser_exe)
        })
}

/// Cadangan saat tombol tutup tab tidak tersedia di UIA (mis. F11 fullscreen, tab dipin, Firefox):
/// kirim Ctrl+W lewat SendInput hanya jika `hwnd` masih foreground dan aman dari modifier Shift/Alt/Win.
fn send_ctrl_w_safe(hwnd: HWND, pid: u32) -> bool {
    if !is_browser_target(hwnd, pid) || unsafe { GetForegroundWindow() } != hwnd {
        return false;
    }
    let unsafe_mods = [
        VK_SHIFT, VK_LSHIFT, VK_RSHIFT, VK_MENU, VK_LMENU, VK_RMENU, VK_LWIN, VK_RWIN,
    ];
    let wait_deadline = Instant::now() + Duration::from_millis(150);
    while unsafe_mods.iter().any(|&vk| is_vk_down(vk)) && Instant::now() < wait_deadline {
        if unsafe { GetForegroundWindow() } != hwnd {
            return false;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    if unsafe { GetForegroundWindow() } != hwnd || !is_browser_target(hwnd, pid) {
        return false;
    }
    let mut seq = Vec::with_capacity(unsafe_mods.len() + 4);
    for &vk in &unsafe_mods {
        if is_vk_down(vk) {
            seq.push(key_input(vk, true));
        }
    }
    let vk_w = VIRTUAL_KEY(b'W' as u16);
    seq.push(key_input(VK_CONTROL, false));
    seq.push(key_input(vk_w, false));
    seq.push(key_input(vk_w, true));
    seq.push(key_input(VK_CONTROL, true));
    let sent = unsafe { SendInput(&seq, std::mem::size_of::<INPUT>() as i32) };
    sent == seq.len() as u32
}

fn close_browser_tab(
    uia: Option<&IUIAutomation>,
    hwnd: HWND,
    pid: u32,
    allow_send_input: bool,
) -> bool {
    if !is_browser_target(hwnd, pid) {
        return false;
    }
    if let Some(u) = uia {
        if try_close_tab_uia(u, hwnd) {
            return true;
        }
    }
    allow_send_input && send_ctrl_w_safe(hwnd, pid)
}

#[cfg(test)]
fn deliver_shortcut(hwnd: HWND) -> bool {
    if hwnd.is_invalid() {
        return false;
    }
    for (msg, vk, scan) in [
        (WM_KEYDOWN, 17, 0x1d),
        (WM_KEYDOWN, 87, 0x11),
        (WM_KEYUP, 87, 0x11),
        (WM_KEYUP, 17, 0x1d),
    ] {
        let flags = 1 | (scan << 16) | if msg == WM_KEYUP { 0xc0000000u32 } else { 0 };
        if unsafe { PostMessageW(Some(hwnd), msg, WPARAM(vk), LPARAM(flags as isize)) }.is_err() {
            return false;
        }
    }
    true
}

#[derive(Clone)]
pub struct Monitor {
    store: Arc<Mutex<Store>>,
    icons: Arc<Mutex<HashMap<String, Option<String>>>>,
    target: Arc<Mutex<Option<(isize, u32)>>>,
    thread: Arc<AtomicU32>,
}
impl Monitor {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            store: Arc::new(Mutex::new(Store::new(dir.join("screentime")))),
            target: Default::default(),
            thread: Default::default(),
            icons: Default::default(),
        }
    }
    pub fn start(&self, app: AppHandle) -> std::io::Result<()> {
        let monitor = self.clone();
        std::thread::Builder::new()
            .name("guard-foreground".into())
            .spawn(move || monitor.run(app))?;
        Ok(())
    }
    pub fn sync_history(&self, guard: &GuardManager) {
        if let Ok(mut store) = self.store.lock() {
            if let Err(err) = store.set_blocked(guard.watched_domains_set()) {
                eprintln!("[guard] migrasi screen time: {err}");
            }
        }
    }

    pub fn configure(&self) {
        let tid = self.thread.load(Ordering::Acquire);
        if tid != 0 {
            unsafe {
                let _ = PostThreadMessageW(tid, RECONFIGURE, WPARAM(0), LPARAM(0));
            }
        }
    }
    pub fn shutdown(&self) {
        let tid = self.thread.swap(0, Ordering::AcqRel);
        unsafe {
            if tid != 0 {
                let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
        self.flush();
    }
    fn flush(&self) {
        if let Ok(mut store) = self.store.lock() {
            if let Err(e) = store.flush() {
                eprintln!("[guard] simpan screen time: {e}");
            }
        }
    }

    fn run(&self, app: AppHandle) {
        let _apt = Apartment::enter(COINIT_MULTITHREADED).ok();
        let mut msg = MSG::default();
        unsafe {
            let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
            self.thread.store(GetCurrentThreadId(), Ordering::Release);
        }
        let mut hooks = Vec::new();
        let mut tick = 0;
        let mut deferred = 0;
        let mut alerts = false;
        let mut strict_mode = StrictMode::Warn;
        let mut screen = false;
        let mut uia = None;
        let mut last_read = None::<Instant>;
        let mut last_lock_minimize = None::<Instant>;
        let mut current = None::<Activity>;
        let mut debounce = AlertDebouncer::new(30_000);
        let mut close_gate = StrictCloseGate::new(1_500);
        let mut lock_gate = BrowserLockGate::default();
        let clock = Instant::now();
        let mut flushed = Instant::now();
        self.configure();
        unsafe {
            while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                let mut observe = msg.message == OBSERVE;
                if observe {
                    QUEUED.with(|q| q.set(false))
                }
                if msg.message == RECONFIGURE {
                    let state = app.state::<AppState>();
                    let Ok(settings) = state.settings.read() else {
                        continue;
                    };
                    let guard_enabled = settings.guard.enabled;
                    alerts = guard_enabled && settings.guard.alerts;
                    screen = guard_enabled && settings.guard.screen_time;
                    drop(settings);
                    strict_mode = if guard_enabled {
                        app.state::<GuardManager>().strict_mode()
                    } else {
                        StrictMode::Warn
                    };
                    if strict_mode != StrictMode::Lock {
                        lock_gate.clear();
                    }
                    let watch_guard = alerts || strict_mode != StrictMode::Warn;
                    if !watch_guard {
                        *self.target.lock().unwrap() = None
                    }
                    if !screen && tick != 0 {
                        let _ = KillTimer(None, tick);
                        tick = 0;
                        self.flush();
                    }
                    if !screen && !watch_guard {
                        for h in hooks.drain(..) {
                            let _ = UnhookWinEvent(h);
                        }
                        if deferred != 0 {
                            let _ = KillTimer(None, deferred);
                            deferred = 0
                        }
                        current = None;
                        uia = None;
                        continue;
                    }
                    if hooks.is_empty() {
                        for event in [EVENT_SYSTEM_FOREGROUND, EVENT_OBJECT_NAMECHANGE] {
                            let h = SetWinEventHook(
                                event,
                                event,
                                None,
                                Some(on_event),
                                0,
                                0,
                                WINEVENT_OUTOFCONTEXT,
                            );
                            if !h.is_invalid() {
                                hooks.push(h)
                            }
                        }
                    }
                    if screen && tick == 0 {
                        tick = SetTimer(None, 0, 1000, None)
                    }
                    observe = true;
                } else if msg.message == WM_TIMER && deferred != 0 && msg.wParam.0 == deferred {
                    let _ = KillTimer(None, deferred);
                    deferred = 0;
                    observe = true;
                } else if msg.message == WM_TIMER && tick != 0 && msg.wParam.0 == tick {
                    if let Some(active) = current
                        .as_ref()
                        .filter(|a| a.hwnd == GetForegroundWindow().0 as isize)
                    {
                        let mut input = LASTINPUTINFO {
                            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
                            ..Default::default()
                        };
                        if GetLastInputInfo(&mut input).as_bool() {
                            let idle = (GetTickCount64() as u32).wrapping_sub(input.dwTime) as u64;
                            let now = Local::now();
                            if idle <= 120_000 && receives_input() {
                                let browser = is_browser_exe(&active.exe);
                                let site = if browser {
                                    uia.as_ref()
                                        .and_then(|u| address_bar(u, HWND(active.hwnd as _), true))
                                        .as_deref()
                                        .and_then(extract_domain_from_bar)
                                } else {
                                    None
                                };
                                if (!browser || site.is_some())
                                    && active.hwnd == GetForegroundWindow().0 as isize
                                {
                                    if let Ok(mut store) = self.store.lock() {
                                        let _ = store.record(
                                            now.date_naive(),
                                            now.hour() as usize,
                                            &active.exe,
                                            site.as_deref(),
                                            idle,
                                            true,
                                        );
                                    }
                                }
                            }
                        }
                    }
                    if flushed.elapsed() >= Duration::from_secs(60) {
                        self.flush();
                        flushed = Instant::now()
                    }
                } else if !observe {
                    let _ = DispatchMessageW(&msg);
                }
                let watch_guard = alerts || strict_mode != StrictMode::Warn;
                if !observe || !(watch_guard || screen) {
                    continue;
                }
                current = None;
                let hwnd = GetForegroundWindow();
                let Some((pid, path)) = process(hwnd) else {
                    *self.target.lock().unwrap() = None;
                    continue;
                };
                let Some(exe) = path
                    .file_name()
                    .and_then(|v| v.to_str())
                    .map(str::to_lowercase)
                else {
                    continue;
                };
                if screen {
                    let mut icons = self.icons.lock().unwrap();
                    if icons.len() < 256 && !icons.contains_key(&exe) {
                        icons.insert(exe.clone(), crate::launcher::screen_time_icon(&path));
                    }
                }
                let active = Activity {
                    hwnd: hwnd.0 as isize,
                    exe: exe.clone(),
                };
                if !is_browser_exe(&exe) {
                    *self.target.lock().unwrap() = None;
                    current = Some(active);
                    continue;
                }
                // Selama jeda Kunci akses (45 detik) aktif, minimalkan kembali browser jika user mencoba membukanya.
                let elapsed_now = clock.elapsed().as_millis() as u64;
                if strict_mode == StrictMode::Lock && lock_gate.is_locked(elapsed_now) {
                    let may_min = last_lock_minimize
                        .is_none_or(|at| at.elapsed() >= Duration::from_millis(400));
                    if may_min {
                        last_lock_minimize = Some(Instant::now());
                        let _ = ShowWindow(hwnd, SW_MINIMIZE);
                    }
                    *self.target.lock().unwrap() = None;
                    continue;
                }
                if let Some(last) = last_read {
                    let remaining = Duration::from_millis(500).saturating_sub(last.elapsed());
                    if !remaining.is_zero() {
                        if deferred == 0 {
                            deferred = SetTimer(None, 0, remaining.as_millis().max(1) as u32, None)
                        }
                        *self.target.lock().unwrap() = None;
                        current = Some(active);
                        continue;
                    }
                }
                last_read = Some(Instant::now());
                if uia.is_none() {
                    uia = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()
                }
                let bar = uia.as_ref().and_then(|u| address_bar_info(u, hwnd));
                let mut buf = [0u16; 2048];
                let len = GetWindowTextW(hwnd, &mut buf).max(0) as usize;
                let title = String::from_utf16_lossy(&buf[..len]);
                let guard = app.state::<GuardManager>();
                if GetForegroundWindow() != hwnd {
                    *self.target.lock().unwrap() = None;
                    continue;
                }
                if watch_guard {
                    let blocked = guard.watched_domains_set();
                    let keywords = guard.watched_keywords();
                    let found = detect_violation(
                        &exe,
                        &title,
                        bar.as_ref().map(|b| b.value.as_str()),
                        bar.as_ref().is_some_and(|b| b.focused),
                        &blocked,
                        &keywords,
                    );
                    let mut target = self.target.lock().unwrap();
                    if let Some((kind, key)) = found {
                        let elapsed_ms = clock.elapsed().as_millis() as u64;
                        let mode_now = if strict_mode == StrictMode::Warn {
                            StrictMode::Warn
                        } else {
                            guard.strict_mode()
                        };
                        if matches!(mode_now, StrictMode::ForceClose | StrictMode::Lock) {
                            if close_gate.can_close(active.hwnd, elapsed_ms) {
                                // 1) Tutup tab browser terlarang DULU saat browser masih foreground.
                                drop(target);
                                let closed = close_browser_tab(uia.as_ref(), hwnd, pid, true);
                                let mut target = self.target.lock().unwrap();
                                if closed || mode_now == StrictMode::Lock {
                                    if closed {
                                        close_gate.record_close(active.hwnd, elapsed_ms);
                                    }
                                    let lock_until = if mode_now == StrictMode::Lock {
                                        lock_gate.engage(elapsed_ms, ACCESS_LOCK_DURATION_MS);
                                        last_lock_minimize = Some(Instant::now());
                                        let _ = ShowWindow(hwnd, SW_MINIMIZE);
                                        Some(
                                            now_ms()
                                                .saturating_add(lock_gate.remaining_ms(elapsed_ms)),
                                        )
                                    } else {
                                        None
                                    };
                                    *target = None;
                                    drop(target);
                                    std::thread::sleep(Duration::from_millis(60));
                                    app.state::<MemoryPolicy>().wake(&app, "main");
                                    guard.record_alert_count();
                                    let _ = app.emit(
                                        EVENT_GUARD_ALERT,
                                        GuardAlert {
                                            kind,
                                            app: exe,
                                            matched: mask_match(kind, &key),
                                            at: now_ms(),
                                            auto_closed: closed,
                                            lock_until,
                                        },
                                    );
                                } else if alerts && debounce.should_emit(kind, &key, elapsed_ms) {
                                    *target = Some((active.hwnd, pid));
                                    app.state::<MemoryPolicy>().wake(&app, "main");
                                    guard.record_alert_count();
                                    let _ = app.emit(
                                        EVENT_GUARD_ALERT,
                                        GuardAlert {
                                            kind,
                                            app: exe,
                                            matched: mask_match(kind, &key),
                                            at: now_ms(),
                                            auto_closed: false,
                                            lock_until: None,
                                        },
                                    );
                                }
                            }
                        } else if alerts {
                            if debounce.should_emit(kind, &key, elapsed_ms) {
                                *target = Some((active.hwnd, pid));
                                app.state::<MemoryPolicy>().wake(&app, "main");
                                guard.record_alert_count();
                                let _ = app.emit(
                                    EVENT_GUARD_ALERT,
                                    GuardAlert {
                                        kind,
                                        app: exe,
                                        matched: mask_match(kind, &key),
                                        at: now_ms(),
                                        auto_closed: false,
                                        lock_until: None,
                                    },
                                );
                            } else if target.as_ref() != Some(&(active.hwnd, pid)) {
                                *target = None
                            }
                        }
                    } else {
                        *target = None
                    }
                }
                current = Some(active);
            }
            for h in hooks {
                let _ = UnhookWinEvent(h);
            }
            for id in [tick, deferred] {
                if id != 0 {
                    let _ = KillTimer(None, id);
                }
            }
        }
        self.flush();
    }
}
struct Activity {
    hwnd: isize,
    exe: String,
}

#[tauri::command]
pub fn guard_close_tab(app: AppHandle, monitor: State<'_, Monitor>) -> bool {
    let mut slot = monitor.target.lock().unwrap();
    let Some((target, pid)) = slot.take() else {
        return false;
    };
    let target_hwnd = HWND(target as _);
    let fg = unsafe { GetForegroundWindow() };
    let glass = app
        .get_webview_window("main")
        .and_then(|w| w.hwnd().ok())
        .map(|h| h.0 as isize);
    let valid = is_browser_target(target_hwnd, pid);
    if !should_close_target(Some(target), fg.0 as isize, glass, Some(target), valid) {
        return false;
    }
    let _apt = Apartment::enter(COINIT_MULTITHREADED).ok();
    let uia: Option<IUIAutomation> =
        unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok() };
    close_browser_tab(uia.as_ref(), target_hwnd, pid, fg == target_hwnd)
}

#[tauri::command]
pub async fn screentime_get(
    app: AppHandle,
    monitor: State<'_, Monitor>,
    date: Option<NaiveDate>,
    days: Option<u8>,
) -> Result<Vec<ScreenTimeDay>, String> {
    let monitor = monitor.inner().clone();
    crate::desktop::blocking(move || {
        monitor.sync_history(&app.state::<GuardManager>());
        let mut days = monitor.store.lock().map_err(|e| e.to_string())?.days(
            date.unwrap_or_else(|| Local::now().date_naive()),
            days.unwrap_or(1),
        )?;
        let icons = monitor.icons.lock().map_err(|e| e.to_string())?;
        for day in &mut days {
            for row in &mut day.apps {
                row.icon = icons.get(&row.exe).cloned().flatten();
                row.name = match row.exe.as_str() {
                    "chrome.exe" => "Google Chrome",
                    "msedge.exe" => "Microsoft Edge",
                    "firefox.exe" => "Firefox",
                    _ => row.exe.trim_end_matches(".exe"),
                }
                .to_owned();
            }
        }
        Ok(days)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::w;
    // Pesan diuji hanya di antrean jendela tersembunyi milik thread ini.
    #[test]
    fn delivers_ctrl_w_only_to_the_supplied_test_window() {
        unsafe {
            let window = CreateWindowExW(
                Default::default(),
                w!("STATIC"),
                w!("Guard QA"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            let sent = deliver_shortcut(window);
            let mut seen = Vec::new();
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, Some(window), WM_KEYDOWN, WM_KEYUP, PM_REMOVE).as_bool() {
                seen.push((msg.message, msg.wParam.0));
            }
            DestroyWindow(window).unwrap();
            assert!(sent);
            assert_eq!(
                seen,
                [
                    (WM_KEYDOWN, 17),
                    (WM_KEYDOWN, 87),
                    (WM_KEYUP, 87),
                    (WM_KEYUP, 17)
                ]
            );
        }
    }
}
