use crate::edge_state::{
    active_app, CapsLock, HudEvent, HudKind, PrivacyStatus, PrivacyUse, EVENT_HUD, EVENT_PRIVACY,
};
use crate::state::AppState;
use std::{
    mem::size_of,
    sync::{atomic::Ordering, Mutex},
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use windows::core::{w, HSTRING, PCWSTR, PWSTR};
use windows::Win32::{
    Foundation::{
        CloseHandle, ERROR_NO_MORE_ITEMS, HANDLE, HWND, LPARAM, WAIT_OBJECT_0, WAIT_TIMEOUT,
    },
    System::{
        Registry::*,
        Threading::{CreateEventW, WaitForSingleObject},
    },
    UI::{
        Input::KeyboardAndMouse::{GetKeyState, VK_CAPITAL},
        Input::{
            GetRawInputData, RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE,
            RAWINPUTHEADER, RIDEV_INPUTSINK, RID_INPUT, RIM_TYPEKEYBOARD,
        },
        WindowsAndMessaging::RI_KEY_BREAK,
    },
};

struct Key(HKEY);
impl Key {
    fn open(root: HKEY, path: PCWSTR, access: REG_SAM_FLAGS) -> windows::core::Result<Self> {
        let mut key = HKEY::default();
        unsafe { RegOpenKeyExW(root, path, Some(0), access, &mut key) }.ok()?;
        Ok(Self(key))
    }

    fn qword(&self, name: PCWSTR) -> Option<u64> {
        let mut value = 0u64;
        let mut bytes = size_of::<u64>() as u32;
        let result = unsafe {
            RegGetValueW(
                self.0,
                PCWSTR::null(),
                name,
                RRF_RT_REG_QWORD,
                None,
                Some((&mut value as *mut u64).cast()),
                Some(&mut bytes),
            )
        };
        (result.is_ok() && bytes == 8).then_some(value)
    }

    fn records(&self, records: &mut Vec<(String, u64, Option<u64>)>) {
        // Registry key names have at most 255 UTF-16 code units.
        let mut name = [0u16; 256];
        for index in 0.. {
            let mut len = name.len() as u32;
            let result = unsafe {
                RegEnumKeyExW(
                    self.0,
                    index,
                    Some(PWSTR(name.as_mut_ptr())),
                    &mut len,
                    None,
                    None,
                    None,
                    None,
                )
            };
            if result == ERROR_NO_MORE_ITEMS || !result.is_ok() {
                break;
            }
            let value = String::from_utf16_lossy(&name[..len as usize]);
            if value.eq_ignore_ascii_case("NonPackaged") {
                continue;
            }
            let wide = HSTRING::from(&value);
            if let Ok(record) = Self::open(self.0, PCWSTR(wide.as_ptr()), KEY_QUERY_VALUE) {
                let start = record.qword(w!("LastUsedTimeStart")).unwrap_or(0);
                records.push((value, start, record.qword(w!("LastUsedTimeStop"))));
            }
        }
    }

    fn active_app(&self, name: PCWSTR) -> Option<String> {
        let capability = Self::open(self.0, name, KEY_READ).ok()?;
        let mut records = Vec::new();
        capability.records(&mut records);
        if let Ok(desktop) = Self::open(capability.0, w!("NonPackaged"), KEY_READ) {
            desktop.records(&mut records);
        }
        active_app(records.iter().map(|(key, start, stop)| PrivacyUse {
            key,
            start: *start,
            stop: *stop,
        }))
    }

    fn notify(&self, event: HANDLE) -> windows::core::Result<()> {
        unsafe {
            RegNotifyChangeKeyValue(
                self.0,
                true,
                REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET,
                Some(event),
                true,
            )
        }
        .ok()
    }
}
impl Drop for Key {
    fn drop(&mut self) {
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

struct EventHandle(HANDLE);
impl Drop for EventHandle {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn publish_privacy(app: &AppHandle, state: &AppState, next: PrivacyStatus) {
    let mut current = state.privacy.write().unwrap_or_else(|e| e.into_inner());
    if *current != next {
        *current = next.clone();
        drop(current);
        let _ = app.emit(EVENT_PRIVACY, next);
    }
}

pub fn start_privacy(app: AppHandle) {
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let Ok(event) = (unsafe { CreateEventW(None, false, false, PCWSTR::null()) }) else {
            return;
        };
        let event = EventHandle(event);
        while !state.status_stopping.load(Ordering::Relaxed) {
            let store = Key::open(HKEY_CURRENT_USER,
                w!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore"),
                KEY_READ | KEY_NOTIFY);
            if let Ok(store) = store {
                while !state.status_stopping.load(Ordering::Relaxed)
                    && store.notify(event.0).is_ok()
                {
                    let camera_app = store.active_app(w!("webcam"));
                    let mic_app = store.active_app(w!("microphone"));
                    let next = PrivacyStatus {
                        camera_active: camera_app.is_some(),
                        mic_active: mic_app.is_some(),
                        camera_app,
                        mic_app,
                    };
                    publish_privacy(&app, &state, next);
                    loop {
                        match unsafe { WaitForSingleObject(event.0, 1000) } {
                            WAIT_OBJECT_0 => break,
                            WAIT_TIMEOUT if !state.status_stopping.load(Ordering::Relaxed) => {}
                            _ => return,
                        }
                    }
                }
            } else {
                publish_privacy(&app, &state, PrivacyStatus::default());
            }
            std::thread::sleep(Duration::from_secs(6));
        }
    });
}

static CAPS: Mutex<Option<(CapsLock, AppHandle)>> = Mutex::new(None);

fn caps_key_state() -> bool {
    (unsafe { GetKeyState(i32::from(VK_CAPITAL.0)) } & 1) != 0
}

pub fn register_caps(window: &WebviewWindow) -> windows::core::Result<()> {
    let Ok(hwnd) = window.hwnd() else {
        return Ok(());
    };
    let device = RAWINPUTDEVICE {
        usUsagePage: 1,
        usUsage: 6,
        dwFlags: RIDEV_INPUTSINK,
        hwndTarget: HWND(hwnd.0),
    };
    unsafe {
        RegisterRawInputDevices(&[device], size_of::<RAWINPUTDEVICE>() as u32)?;
    }
    *CAPS.lock().unwrap_or_else(|e| e.into_inner()) =
        Some((CapsLock::new(caps_key_state()), window.app_handle().clone()));
    Ok(())
}

pub fn handle_keyboard_input(parameter: LPARAM) {
    let mut event = RAWINPUT::default();
    let mut bytes = size_of::<RAWINPUT>() as u32;
    let result = unsafe {
        GetRawInputData(
            HRAWINPUT(parameter.0 as *mut _),
            RID_INPUT,
            Some((&mut event as *mut RAWINPUT).cast()),
            &mut bytes,
            size_of::<RAWINPUTHEADER>() as u32,
        )
    };
    if result == u32::MAX || event.header.dwType != RIM_TYPEKEYBOARD.0 {
        return;
    }
    let key = unsafe { event.data.keyboard };
    if key.VKey != VK_CAPITAL.0 {
        return;
    }
    let mut caps = CAPS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((caps, app)) = caps.as_mut() {
        if let Some(active) = caps.input(u32::from(key.Flags) & RI_KEY_BREAK == 0, caps_key_state())
        {
            let _ = app.emit(
                EVENT_HUD,
                HudEvent {
                    kind: HudKind::Capslock,
                    value: None,
                    active: Some(active),
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::{Result, HSTRING};

    struct RegistryFixture(HSTRING);

    impl Drop for RegistryFixture {
        fn drop(&mut self) {
            let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &self.0) };
        }
    }

    fn seed_key(path: &HSTRING) -> Result<Key> {
        let mut key = HKEY::default();
        unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                path,
                None,
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_ALL_ACCESS,
                None,
                &mut key,
                None,
            )
            .ok()?;
        }
        Ok(Key(key))
    }

    fn write_usage(root: &str, relative: &str, start: u64, stop: u64) -> Result<()> {
        let key = seed_key(&HSTRING::from(format!(r"{root}\{relative}")))?;
        for (name, value) in [
            (w!("LastUsedTimeStart"), start),
            (w!("LastUsedTimeStop"), stop),
        ] {
            unsafe {
                RegSetValueExW(key.0, name, Some(0), REG_QWORD, Some(&value.to_le_bytes())).ok()?;
            }
        }
        Ok(())
    }

    #[test]
    fn privacy_reads_native_qwords_and_ignores_inactive_entries() -> Result<()> {
        let root = format!(r"Software\DropPanelsTest-{}", uuid::Uuid::new_v4());
        let fixture = RegistryFixture(HSTRING::from(root.as_str()));
        let key = seed_key(&fixture.0)?;
        write_usage(&root, r"webcam\Microsoft.WindowsCamera_8wekyb3d8bbwe", 1, 0)?;
        write_usage(&root, r"webcam\NonPackaged\C:#Video#meeting.exe", 2, 0)?;
        write_usage(&root, r"microphone\NonPackaged\C:#Video#meeting.exe", 3, 4)?;
        assert_eq!(key.active_app(w!("webcam")).as_deref(), Some("meeting.exe"));
        assert_eq!(key.active_app(w!("microphone")), None);
        write_usage(&root, r"webcam\NonPackaged\C:#Video#meeting.exe", 2, 5)?;
        assert_eq!(
            key.active_app(w!("webcam")).as_deref(),
            Some("Microsoft.WindowsCamera")
        );
        Ok(())
    }
}
