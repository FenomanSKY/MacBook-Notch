// [Diubah oleh Gemini - 2026-12-01] Ganti injeksi SendInput(KEYEVENTF_UNICODE) menjadi tempel clipboard
// berlabel privasi + Ctrl+V bertahap + pulihkan clipboard berjaga sequence number.
// Akar masalah: Notepad Windows 11 (RichEditD2DPT) memproses VK_PACKET secara asinkron dengan slot tunggal,
// sehingga paket KEYEVENTF_UNICODE berturut-turut menimpa huruf sebelumnya menjadi pengulangan karakter terakhir.
use super::{hotkey::Chord, VoiceError};
use std::{
    mem::size_of,
    time::{Duration, Instant},
};
use windows::{
    core::w,
    Win32::{
        Foundation::{CloseHandle, GlobalFree, HANDLE, HGLOBAL},
        Security::{
            GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TokenIntegrityLevel,
            TOKEN_MANDATORY_LABEL, TOKEN_QUERY,
        },
        System::{
            DataExchange::{
                CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber,
                IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW,
                SetClipboardData,
            },
            Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE},
            Ole::{CF_DIB, CF_DIBV5, CF_HDROP, CF_OEMTEXT, CF_TEXT, CF_UNICODETEXT},
            Threading::{
                GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
            },
        },
        UI::{
            Input::KeyboardAndMouse::{
                GetAsyncKeyState, MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD,
                KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, VIRTUAL_KEY,
                VK_CONTROL, VK_V,
            },
            WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId},
        },
    },
};

const CLIPBOARD_RETRIES: usize = 10;
const CLIPBOARD_RETRY_DELAY: Duration = Duration::from_millis(15);
const MAX_SNAPSHOT_FORMAT_BYTES: usize = 16 * 1024 * 1024;
const MAX_SNAPSHOT_TOTAL_BYTES: usize = 32 * 1024 * 1024;
const PASTE_KEY_DELAY: Duration = Duration::from_millis(15);
const PASTE_SETTLE_STEPS: usize = 8;
const PASTE_SETTLE_STEP: Duration = Duration::from_millis(15);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub hwnd: usize,
    thread: u32,
    pid: u32,
}

impl Target {
    pub fn foreground() -> Option<Self> {
        let hwnd = unsafe { GetForegroundWindow() };
        let mut pid = 0;
        let thread = unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        (thread != 0).then_some(Self {
            hwnd: hwnd.0 as usize,
            thread,
            pid,
        })
    }
}

fn check_target(
    expected: Option<Target>,
    current: Option<Target>,
    elevated: bool,
) -> Result<(), VoiceError> {
    if expected.is_none() || expected != current {
        Err(VoiceError::FocusChanged)
    } else if elevated {
        Err(VoiceError::Admin)
    } else {
        Ok(())
    }
}

struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn integrity(process: HANDLE) -> Option<u32> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
        let token = OwnedHandle(token);
        let mut length = 0;
        let _ = GetTokenInformation(token.0, TokenIntegrityLevel, None, 0, &mut length);
        if length == 0 {
            return None;
        }
        let mut buffer = vec![0usize; (length as usize).div_ceil(size_of::<usize>())];
        GetTokenInformation(
            token.0,
            TokenIntegrityLevel,
            Some(buffer.as_mut_ptr().cast()),
            length,
            &mut length,
        )
        .ok()?;
        let label = &*buffer.as_ptr().cast::<TOKEN_MANDATORY_LABEL>();
        let count = *GetSidSubAuthorityCount(label.Label.Sid);
        if count == 0 {
            return None;
        }
        Some(*GetSidSubAuthority(label.Label.Sid, u32::from(count - 1)))
    }
}

fn higher_integrity(target: Target) -> bool {
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, target.pid) else {
            return false;
        };
        let process = OwnedHandle(process);
        matches!((integrity(GetCurrentProcess()), integrity(process.0)), (Some(own), Some(other)) if other > own)
    }
}

pub fn key_down(key: u32) -> bool {
    unsafe { GetAsyncKeyState(key as i32) < 0 }
}

pub fn held(chord: Chord) -> bool {
    key_down(chord.key)
        && [(1, 0x12), (2, 0x11), (4, 0x10)]
            .into_iter()
            .all(|(modifier, key)| chord.modifiers & modifier == 0 || key_down(key))
}

fn modifiers_down() -> bool {
    [0x10, 0x11, 0x12, 0x5b, 0x5c].into_iter().any(key_down)
}

fn clipboard_utf16_bytes(text: &str) -> Vec<u8> {
    let mut normalized = String::with_capacity(text.len() + 8);
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                normalized.push_str("\r\n");
            }
            '\n' => normalized.push_str("\r\n"),
            _ => normalized.push(ch),
        }
    }
    normalized
        .encode_utf16()
        .chain([0u16])
        .flat_map(u16::to_le_bytes)
        .collect()
}

fn key_event(vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}

fn paste_key_phases(ctrl_scan: u16, v_scan: u16) -> ([INPUT; 1], [INPUT; 2], [INPUT; 1]) {
    let down = KEYBD_EVENT_FLAGS(0);
    (
        [key_event(VK_CONTROL, ctrl_scan, down)],
        [
            key_event(VK_V, v_scan, down),
            key_event(VK_V, v_scan, KEYEVENTF_KEYUP),
        ],
        [key_event(VK_CONTROL, ctrl_scan, KEYEVENTF_KEYUP)],
    )
}

trait PasteDriver {
    type Snapshot;
    fn preflight(&mut self) -> Result<(), VoiceError>;
    fn snapshot_clipboard(&mut self) -> Result<Self::Snapshot, VoiceError>;
    fn write_clipboard(&mut self, utf16_bytes: &[u8]) -> Result<u32, VoiceError>;
    fn clipboard_seq(&self) -> u32;
    fn send_events(&mut self, events: &[INPUT]) -> Result<usize, VoiceError>;
    fn sleep(&mut self, duration: Duration);
    fn restore_clipboard(&mut self, snapshot: &Self::Snapshot);
}

fn deliver_via_clipboard(
    text: &str,
    ctrl_scan: u16,
    v_scan: u16,
    driver: &mut impl PasteDriver,
) -> Result<(), (VoiceError, String)> {
    if text.is_empty() {
        return Ok(());
    }
    driver.preflight().map_err(|err| (err, text.to_owned()))?;
    let before_seq = driver.clipboard_seq();
    let snapshot = driver
        .snapshot_clipboard()
        .map_err(|err| (err, text.to_owned()))?;
    let payload = clipboard_utf16_bytes(text);
    let written_seq = match driver.write_clipboard(&payload) {
        Ok(seq) => seq,
        Err(err) => {
            if driver.clipboard_seq() != before_seq {
                driver.restore_clipboard(&snapshot);
            }
            return Err((err, text.to_owned()));
        }
    };

    if let Err(err) = driver.preflight() {
        if driver.clipboard_seq() == written_seq {
            driver.restore_clipboard(&snapshot);
        }
        return Err((err, text.to_owned()));
    }

    let (ctrl_down, v_tap, ctrl_up) = paste_key_phases(ctrl_scan, v_scan);
    match driver.send_events(&ctrl_down) {
        Ok(n) if n == ctrl_down.len() => {}
        Ok(_) => {
            if driver.clipboard_seq() == written_seq {
                driver.restore_clipboard(&snapshot);
            }
            return Err((VoiceError::InputBlocked, text.to_owned()));
        }
        Err(err) => {
            if driver.clipboard_seq() == written_seq {
                driver.restore_clipboard(&snapshot);
            }
            return Err((err, text.to_owned()));
        }
    }

    driver.sleep(PASTE_KEY_DELAY);
    let v_res = driver.send_events(&v_tap);
    driver.sleep(PASTE_KEY_DELAY);
    let up_res = driver.send_events(&ctrl_up);

    let paste_ok =
        matches!(v_res, Ok(n) if n == v_tap.len()) && matches!(up_res, Ok(n) if n == ctrl_up.len());
    if !paste_ok {
        if driver.clipboard_seq() == written_seq {
            driver.restore_clipboard(&snapshot);
        }
        let err = match (v_res, up_res) {
            (Err(err), _) | (_, Err(err)) => err,
            _ => VoiceError::InputBlocked,
        };
        return Err((err, text.to_owned()));
    }

    for _ in 0..PASTE_SETTLE_STEPS {
        if driver.clipboard_seq() != written_seq {
            break;
        }
        driver.sleep(PASTE_SETTLE_STEP);
    }

    if driver.clipboard_seq() == written_seq {
        driver.restore_clipboard(&snapshot);
    }
    Ok(())
}

struct ClipboardGuard;

impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

struct GlobalLockGuard(HGLOBAL);

impl Drop for GlobalLockGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = GlobalUnlock(self.0);
        }
    }
}

fn open_clipboard_with_retry() -> Result<ClipboardGuard, VoiceError> {
    for attempt in 0..CLIPBOARD_RETRIES {
        if unsafe { OpenClipboard(None) }.is_ok() {
            return Ok(ClipboardGuard);
        }
        if attempt + 1 < CLIPBOARD_RETRIES {
            std::thread::sleep(CLIPBOARD_RETRY_DELAY);
        }
    }
    Err(VoiceError::InputBlocked)
}

fn privacy_formats() -> [u32; 3] {
    unsafe {
        [
            RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing")),
            RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory")),
            RegisterClipboardFormatW(w!("CanUploadToCloudClipboard")),
        ]
    }
}

fn snapshot_allowlist() -> Vec<u32> {
    let mut formats = vec![
        u32::from(CF_UNICODETEXT.0),
        u32::from(CF_TEXT.0),
        u32::from(CF_OEMTEXT.0),
        u32::from(CF_DIBV5.0),
        u32::from(CF_DIB.0),
        u32::from(CF_HDROP.0),
    ];
    unsafe {
        for name in [w!("PNG"), w!("HTML Format"), w!("Rich Text Format")] {
            let id = RegisterClipboardFormatW(name);
            if id != 0 {
                formats.push(id);
            }
        }
    }
    formats
}

struct ClipboardSnapshot {
    entries: Vec<(u32, Vec<u8>)>,
}

fn capture_clipboard_snapshot() -> Result<ClipboardSnapshot, VoiceError> {
    let _guard = open_clipboard_with_retry()?;
    let mut entries = Vec::new();
    let mut total = 0usize;
    unsafe {
        for format in snapshot_allowlist() {
            if IsClipboardFormatAvailable(format).is_err() {
                continue;
            }
            let Ok(handle) = GetClipboardData(format) else {
                continue;
            };
            if handle.0.is_null() {
                continue;
            }
            let hglobal = HGLOBAL(handle.0);
            let size = GlobalSize(hglobal);
            if size == 0
                || size > MAX_SNAPSHOT_FORMAT_BYTES
                || total.saturating_add(size) > MAX_SNAPSHOT_TOTAL_BYTES
            {
                continue;
            }
            let ptr = GlobalLock(hglobal).cast::<u8>();
            if ptr.is_null() {
                continue;
            }
            let _unlock = GlobalLockGuard(hglobal);
            let bytes = std::slice::from_raw_parts(ptr, size).to_vec();
            total += bytes.len();
            entries.push((format, bytes));
        }
    }
    Ok(ClipboardSnapshot { entries })
}

unsafe fn set_hglobal_data(format: u32, bytes: &[u8]) -> Result<(), VoiceError> {
    let mem = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).map_err(|_| VoiceError::InputBlocked)?;
    let ptr = GlobalLock(mem).cast::<u8>();
    if ptr.is_null() {
        let _ = GlobalFree(Some(mem));
        return Err(VoiceError::InputBlocked);
    }
    std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
    let _ = GlobalUnlock(mem);
    if SetClipboardData(format, Some(HANDLE(mem.0))).is_err() {
        let _ = GlobalFree(Some(mem));
        return Err(VoiceError::InputBlocked);
    }
    Ok(())
}

fn write_privacy_tags() -> Result<(), VoiceError> {
    let zero = 0u32.to_le_bytes();
    for format in privacy_formats() {
        if format != 0 {
            unsafe {
                set_hglobal_data(format, &zero)?;
            }
        }
    }
    Ok(())
}

fn write_dictated_clipboard(utf16_bytes: &[u8]) -> Result<u32, VoiceError> {
    {
        let _guard = open_clipboard_with_retry()?;
        unsafe {
            EmptyClipboard().map_err(|_| VoiceError::InputBlocked)?;
            write_privacy_tags()?;
            set_hglobal_data(u32::from(CF_UNICODETEXT.0), utf16_bytes)?;
        }
    }
    Ok(unsafe { GetClipboardSequenceNumber() })
}

fn restore_clipboard_snapshot(snapshot: &ClipboardSnapshot) {
    let Ok(_guard) = open_clipboard_with_retry() else {
        return;
    };
    unsafe {
        if EmptyClipboard().is_err() {
            return;
        }
        if snapshot.entries.is_empty() {
            return;
        }
        let _ = write_privacy_tags();
        for (format, bytes) in &snapshot.entries {
            let _ = set_hglobal_data(*format, bytes);
        }
    }
}

struct WinPasteDriver<'a, F: Fn() -> bool> {
    target: Option<Target>,
    fixture: bool,
    deadline: Instant,
    cancelled: &'a F,
}

impl<F: Fn() -> bool> PasteDriver for WinPasteDriver<'_, F> {
    type Snapshot = ClipboardSnapshot;

    fn preflight(&mut self) -> Result<(), VoiceError> {
        check_target(self.target, Target::foreground(), false)?;
        let target = self.target.ok_or(VoiceError::FocusChanged)?;
        if self.fixture
            && (std::env::var("GI_ALLOW_SENDINPUT").as_deref() != Ok("1")
                || target.pid != std::process::id())
        {
            return Err(VoiceError::InputBlocked);
        }
        if higher_integrity(target) {
            return Err(VoiceError::Admin);
        }
        while modifiers_down() && Instant::now() < self.deadline && !(self.cancelled)() {
            std::thread::sleep(Duration::from_millis(10));
        }
        check_target(Some(target), Target::foreground(), false)?;
        if modifiers_down() || (self.cancelled)() {
            return Err(VoiceError::InputBlocked);
        }
        Ok(())
    }

    fn snapshot_clipboard(&mut self) -> Result<Self::Snapshot, VoiceError> {
        capture_clipboard_snapshot()
    }

    fn write_clipboard(&mut self, utf16_bytes: &[u8]) -> Result<u32, VoiceError> {
        write_dictated_clipboard(utf16_bytes)
    }

    fn clipboard_seq(&self) -> u32 {
        unsafe { GetClipboardSequenceNumber() }
    }

    fn send_events(&mut self, events: &[INPUT]) -> Result<usize, VoiceError> {
        Ok(unsafe { SendInput(events, size_of::<INPUT>() as i32) } as usize)
    }

    fn sleep(&mut self, duration: Duration) {
        std::thread::sleep(duration);
    }

    fn restore_clipboard(&mut self, snapshot: &Self::Snapshot) {
        restore_clipboard_snapshot(snapshot);
    }
}

pub fn send(
    target: Option<Target>,
    text: &str,
    fixture: bool,
    cancelled: impl Fn() -> bool,
) -> Result<(), (VoiceError, String)> {
    let mut driver = WinPasteDriver {
        target,
        fixture,
        deadline: Instant::now() + Duration::from_millis(350),
        cancelled: &cancelled,
    };
    let ctrl_scan = unsafe { MapVirtualKeyW(u32::from(VK_CONTROL.0), MAPVK_VK_TO_VSC) } as u16;
    let v_scan = unsafe { MapVirtualKeyW(u32::from(VK_V.0), MAPVK_VK_TO_VSC) } as u16;
    deliver_via_clipboard(text, ctrl_scan, v_scan, &mut driver)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::KEYEVENTF_UNICODE;

    struct FakeDriver {
        preflights: Vec<Result<(), VoiceError>>,
        send_results: Vec<Result<usize, VoiceError>>,
        clipboard: Vec<u8>,
        seq: u32,
        seq_bump_on_sleep: Option<usize>,
        sleep_calls: usize,
        sent_batches: Vec<Vec<(u16, u16, u32)>>,
        restored: Vec<Vec<u8>>,
        written: Vec<Vec<u8>>,
        snapshot_calls: usize,
    }

    impl FakeDriver {
        fn new(initial: &[u8]) -> Self {
            Self {
                preflights: vec![Ok(()), Ok(())],
                send_results: vec![Ok(1), Ok(2), Ok(1)],
                clipboard: initial.to_vec(),
                seq: 10,
                seq_bump_on_sleep: None,
                sleep_calls: 0,
                sent_batches: Vec::new(),
                restored: Vec::new(),
                written: Vec::new(),
                snapshot_calls: 0,
            }
        }
    }

    impl PasteDriver for FakeDriver {
        type Snapshot = Vec<u8>;

        fn preflight(&mut self) -> Result<(), VoiceError> {
            if self.preflights.is_empty() {
                Ok(())
            } else {
                self.preflights.remove(0)
            }
        }

        fn snapshot_clipboard(&mut self) -> Result<Self::Snapshot, VoiceError> {
            self.snapshot_calls += 1;
            Ok(self.clipboard.clone())
        }

        fn write_clipboard(&mut self, utf16_bytes: &[u8]) -> Result<u32, VoiceError> {
            self.clipboard = utf16_bytes.to_vec();
            self.written.push(utf16_bytes.to_vec());
            self.seq += 1;
            Ok(self.seq)
        }

        fn clipboard_seq(&self) -> u32 {
            self.seq
        }

        fn send_events(&mut self, events: &[INPUT]) -> Result<usize, VoiceError> {
            let batch = events
                .iter()
                .map(|inp| unsafe {
                    (
                        inp.Anonymous.ki.wVk.0,
                        inp.Anonymous.ki.wScan,
                        inp.Anonymous.ki.dwFlags.0,
                    )
                })
                .collect();
            self.sent_batches.push(batch);
            if self.send_results.is_empty() {
                Ok(events.len())
            } else {
                self.send_results.remove(0)
            }
        }

        fn sleep(&mut self, _duration: Duration) {
            self.sleep_calls += 1;
            if self.seq_bump_on_sleep == Some(self.sleep_calls) {
                self.seq += 1;
                self.clipboard = b"USER_NEW_COPY".to_vec();
            }
        }

        fn restore_clipboard(&mut self, snapshot: &Self::Snapshot) {
            self.clipboard = snapshot.clone();
            self.restored.push(snapshot.clone());
            self.seq += 1;
        }
    }

    #[test]
    fn routes_to_original_non_elevated_window() {
        let a = Target {
            hwnd: 1,
            thread: 1,
            pid: 5,
        };
        let b = Target { hwnd: 2, ..a };
        assert!(check_target(Some(a), Some(a), false).is_ok());
        assert!(matches!(
            check_target(Some(a), Some(b), false),
            Err(VoiceError::FocusChanged)
        ));
        assert!(matches!(
            check_target(Some(a), Some(a), true),
            Err(VoiceError::Admin)
        ));
        assert!(check_target(None, None, false).is_err());
    }

    #[test]
    fn clipboard_utf16_normalizes_newlines_and_preserves_spaces_unicode_and_emoji() {
        let source = " jadi gini Éléna!\nBaris 2\r\nBaris 3\r😀?";
        let bytes = clipboard_utf16_bytes(source);
        assert_eq!(bytes.len() % 2, 0);
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| u16::from_le_bytes(*p))
            .collect();
        assert_eq!(units.last(), Some(&0));
        let decoded = String::from_utf16(&units[..units.len() - 1]).expect("valid UTF-16");
        assert_eq!(decoded, " jadi gini Éléna!\r\nBaris 2\r\nBaris 3\r\n😀?");
    }

    #[test]
    fn paste_key_phases_use_paced_ctrl_v_without_unicode_packets() {
        let (ctrl_down, v_tap, ctrl_up) = paste_key_phases(0x1d, 0x2f);
        let all: Vec<&INPUT> = ctrl_down
            .iter()
            .chain(v_tap.iter())
            .chain(ctrl_up.iter())
            .collect();
        assert_eq!(all.len(), 4);
        for inp in &all {
            let flags = unsafe { inp.Anonymous.ki.dwFlags };
            assert_eq!(flags.0 & KEYEVENTF_UNICODE.0, 0);
        }
        unsafe {
            assert_eq!(ctrl_down[0].Anonymous.ki.wVk, VK_CONTROL);
            assert_eq!(ctrl_down[0].Anonymous.ki.wScan, 0x1d);
            assert_eq!(ctrl_down[0].Anonymous.ki.dwFlags, KEYBD_EVENT_FLAGS(0));
            assert_eq!(v_tap[0].Anonymous.ki.wVk, VK_V);
            assert_eq!(v_tap[0].Anonymous.ki.wScan, 0x2f);
            assert_eq!(v_tap[0].Anonymous.ki.dwFlags, KEYBD_EVENT_FLAGS(0));
            assert_eq!(v_tap[1].Anonymous.ki.wVk, VK_V);
            assert_eq!(v_tap[1].Anonymous.ki.dwFlags, KEYEVENTF_KEYUP);
            assert_eq!(ctrl_up[0].Anonymous.ki.wVk, VK_CONTROL);
            assert_eq!(ctrl_up[0].Anonymous.ki.dwFlags, KEYEVENTF_KEYUP);
        }
    }

    #[test]
    fn deliver_via_clipboard_writes_pastes_settles_and_restores_snapshot() {
        let mut driver = FakeDriver::new(b"OLD_CLIPBOARD");
        let res = deliver_via_clipboard(" jadi gini", 0x1d, 0x2f, &mut driver);
        assert!(res.is_ok());
        assert_eq!(driver.snapshot_calls, 1);
        assert_eq!(driver.written, vec![clipboard_utf16_bytes(" jadi gini")]);
        assert_eq!(driver.sent_batches.len(), 3);
        assert_eq!(driver.sent_batches[0], vec![(VK_CONTROL.0, 0x1d, 0)]);
        assert_eq!(
            driver.sent_batches[1],
            vec![(VK_V.0, 0x2f, 0), (VK_V.0, 0x2f, KEYEVENTF_KEYUP.0)]
        );
        assert_eq!(
            driver.sent_batches[2],
            vec![(VK_CONTROL.0, 0x1d, KEYEVENTF_KEYUP.0)]
        );
        assert_eq!(driver.restored, vec![b"OLD_CLIPBOARD".to_vec()]);
        assert_eq!(driver.clipboard, b"OLD_CLIPBOARD");
    }

    #[test]
    fn deliver_via_clipboard_always_releases_ctrl_when_v_fails_and_restores_clipboard() {
        let mut driver = FakeDriver::new(b"KEEP_ME");
        driver.send_results = vec![Ok(1), Ok(0), Ok(1)];
        let res = deliver_via_clipboard("Halo", 0x1d, 0x2f, &mut driver);
        assert!(matches!(res, Err((VoiceError::InputBlocked, tail)) if tail == "Halo"));
        assert_eq!(driver.sent_batches.len(), 3);
        assert_eq!(
            driver.sent_batches[2],
            vec![(VK_CONTROL.0, 0x1d, KEYEVENTF_KEYUP.0)]
        );
        assert_eq!(driver.clipboard, b"KEEP_ME");
    }

    #[test]
    fn deliver_via_clipboard_does_not_clobber_clipboard_when_sequence_changes() {
        let mut driver = FakeDriver::new(b"OLD");
        // 2 sleep untuk key pacing, lalu sleep ke-3 terjadi di fase settle.
        driver.seq_bump_on_sleep = Some(3);
        let res = deliver_via_clipboard("Halo", 0x1d, 0x2f, &mut driver);
        assert!(res.is_ok());
        assert!(driver.restored.is_empty());
        assert_eq!(driver.clipboard, b"USER_NEW_COPY");
    }

    #[test]
    fn deliver_via_clipboard_aborts_before_clipboard_when_preflight_fails() {
        let mut driver = FakeDriver::new(b"UNTOUCHED");
        driver.preflights = vec![Err(VoiceError::Admin)];
        let res = deliver_via_clipboard("Halo", 0x1d, 0x2f, &mut driver);
        assert!(matches!(res, Err((VoiceError::Admin, tail)) if tail == "Halo"));
        assert_eq!(driver.snapshot_calls, 0);
        assert!(driver.written.is_empty());
        assert!(driver.sent_batches.is_empty());
        assert_eq!(driver.clipboard, b"UNTOUCHED");
    }

    #[test]
    fn deliver_via_clipboard_restores_without_pasting_if_focus_changes_mid_flight() {
        let mut driver = FakeDriver::new(b"PREV");
        driver.preflights = vec![Ok(()), Err(VoiceError::FocusChanged)];
        let res = deliver_via_clipboard("Halo", 0x1d, 0x2f, &mut driver);
        assert!(matches!(res, Err((VoiceError::FocusChanged, tail)) if tail == "Halo"));
        assert!(driver.sent_batches.is_empty());
        assert_eq!(driver.clipboard, b"PREV");
    }

    #[test]
    fn deliver_via_clipboard_skips_empty_text() {
        let mut driver = FakeDriver::new(b"STAY");
        assert!(deliver_via_clipboard("", 0x1d, 0x2f, &mut driver).is_ok());
        assert_eq!(driver.snapshot_calls, 0);
        assert!(driver.written.is_empty());
        assert!(driver.sent_batches.is_empty());
    }

    // [Diubah oleh Gemini - 2026-12-01] Tes integrasi langsung ke Notepad Windows 11 (RichEditD2DPT).
    // Dijalankan pada desktop interaktif dengan Notepad aktif di depan (opt-in #[ignore]).
    #[test]
    #[ignore = "butuh desktop interaktif dengan Windows 11 Notepad aktif di foreground"]
    fn live_notepad_win11_dictation_preserves_text_and_clipboard() {
        use windows::Win32::{
            Foundation::{LPARAM, WPARAM},
            UI::WindowsAndMessaging::{
                FindWindowExW, FindWindowW, SendMessageW, SetForegroundWindow, WM_GETTEXT,
                WM_GETTEXTLENGTH,
            },
        };

        let log_path = std::env::var("GI_LIVE_NOTEPAD_LOG").ok();
        let write_log = |msg: &str| {
            if let Some(path) = &log_path {
                let _ = std::fs::write(path, msg);
            }
        };

        let notepad = unsafe { FindWindowW(w!("Notepad"), None) }
            .expect("Windows 11 Notepad harus terbuka sebelum menjalankan tes ini");
        unsafe {
            let _ = SetForegroundWindow(notepad);
        }
        std::thread::sleep(Duration::from_millis(250));
        let target = Target::foreground().expect("foreground window tidak ditemukan");
        assert_eq!(
            target.hwnd, notepad.0 as usize,
            "Notepad tidak berada di foreground; batalkan agar tidak menempel ke jendela lain"
        );

        // Isi clipboard sentinel milik pengguna sebelum dikte.
        let sentinel = "CLIPBOARD_PENGGUNA_UTUH_2026";
        unsafe {
            OpenClipboard(None).expect("OpenClipboard sentinel");
            EmptyClipboard().expect("EmptyClipboard sentinel");
            let bytes: Vec<u8> = sentinel
                .encode_utf16()
                .chain([0u16])
                .flat_map(u16::to_le_bytes)
                .collect();
            let mem = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).expect("GlobalAlloc sentinel");
            let ptr = GlobalLock(mem).cast::<u8>();
            assert!(!ptr.is_null());
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
            let _ = GlobalUnlock(mem);
            if let Err(err) = SetClipboardData(u32::from(CF_UNICODETEXT.0), Some(HANDLE(mem.0))) {
                let _ = GlobalFree(Some(mem));
                let _ = CloseClipboard();
                panic!("SetClipboardData sentinel gagal: {err}");
            }
            let _ = CloseClipboard();
        }

        let segments = [
            "Halo",
            " jadi gini",
            " jadi gini",
            " kenapa",
            " hasilnya masih i gini woi kon",
            " Éléna!\nBaris dua 😀?",
        ];
        for seg in segments {
            send(Some(target), seg, false, || false)
                .unwrap_or_else(|(err, tail)| panic!("input::send gagal ({err:?}): {tail:?}"));
            std::thread::sleep(Duration::from_millis(60));
        }
        std::thread::sleep(Duration::from_millis(250));

        // Baca isi aktual dari kontrol RichEditD2DPT di Notepad Windows 11.
        let actual = unsafe {
            let textbox = FindWindowExW(Some(notepad), None, w!("NotepadTextBox"), None)
                .expect("NotepadTextBox tidak ditemukan");
            let richedit = FindWindowExW(Some(textbox), None, w!("RichEditD2DPT"), None)
                .expect("RichEditD2DPT tidak ditemukan");
            let len = SendMessageW(richedit, WM_GETTEXTLENGTH, Some(WPARAM(0)), Some(LPARAM(0))).0
                as usize;
            let mut buf = vec![0u16; len + 2];
            let read = SendMessageW(
                richedit,
                WM_GETTEXT,
                Some(WPARAM(buf.len())),
                Some(LPARAM(buf.as_mut_ptr() as isize)),
            )
            .0 as usize;
            String::from_utf16_lossy(&buf[..read])
        };

        // Baca kembali isi clipboard pengguna setelah dikte selesai.
        let clipboard_after = unsafe {
            let mut value = None;
            if OpenClipboard(None).is_ok() {
                if let Ok(handle) = GetClipboardData(u32::from(CF_UNICODETEXT.0)) {
                    if !handle.0.is_null() {
                        let hglobal = HGLOBAL(handle.0);
                        let size = GlobalSize(hglobal);
                        let ptr = GlobalLock(hglobal).cast::<u8>();
                        if !ptr.is_null() && size >= 2 {
                            let bytes = std::slice::from_raw_parts(ptr, size);
                            let units: Vec<u16> = bytes
                                .as_chunks::<2>()
                                .0
                                .iter()
                                .map(|pair| u16::from_le_bytes(*pair))
                                .take_while(|&u| u != 0)
                                .collect();
                            value = Some(String::from_utf16_lossy(&units));
                            let _ = GlobalUnlock(hglobal);
                        }
                    }
                }
                let _ = CloseClipboard();
            }
            value
        };

        // Cek juga bahwa clipboard hasil pemulihan tetap ditandai ExcludeClipboardContentFromMonitorProcessing
        // sehingga riwayat clipboard Drop Panels tidak tercemar teks dikte maupun duplikat pemulihan.
        let history_excluded = unsafe {
            let mut flag = false;
            if OpenClipboard(None).is_ok() {
                let excl =
                    RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"));
                flag = excl != 0 && IsClipboardFormatAvailable(excl).is_ok();
                let _ = CloseClipboard();
            }
            flag
        };

        let expected = segments.concat();
        let normalized_actual = actual.replace("\r\n", "\n");
        let report = format!(
            "EXPECTED: {expected:?}\nACTUAL  : {normalized_actual:?}\nMATCH   : {}\nCLIPBOARD_AFTER: {clipboard_after:?}\nCLIPBOARD_OK   : {}\nHISTORY_EXCLUDED: {history_excluded}\n",
            normalized_actual == expected,
            clipboard_after.as_deref() == Some(sentinel),
        );
        write_log(&report);
        assert_eq!(normalized_actual, expected, "teks Notepad korup:\n{report}");
        assert_eq!(
            clipboard_after.as_deref(),
            Some(sentinel),
            "clipboard pengguna berubah:\n{report}"
        );
        assert!(
            history_excluded,
            "tag ExcludeClipboardContentFromMonitorProcessing tidak terpasang:\n{report}"
        );
    }
}
