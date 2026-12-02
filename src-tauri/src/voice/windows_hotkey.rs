use super::{hotkey::Chord, input, VoiceError};
use std::{sync::mpsc, time::Duration};
use tauri::{AppHandle, Manager};
use windows::Win32::{
    Foundation::{LPARAM, WPARAM},
    System::Threading::GetCurrentThreadId,
    UI::{
        Input::KeyboardAndMouse::{
            RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_NOREPEAT,
        },
        WindowsAndMessaging::{
            GetMessageW, KillTimer, PeekMessageW, PostThreadMessageW, SetTimer, MSG, PM_NOREMOVE,
            WM_APP, WM_HOTKEY, WM_TIMER,
        },
    },
};

const CONFIGURE: u32 = WM_APP + 44;
type Request = (Option<Chord>, mpsc::SyncSender<Result<(), VoiceError>>);

pub struct GlobalHotkey {
    id: u32,
    requests: mpsc::Sender<Request>,
}

impl GlobalHotkey {
    pub fn new(app: AppHandle) -> Option<Self> {
        let (requests, pending) = mpsc::channel::<Request>();
        let (send_id, id) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("voice-hotkey".into())
            .spawn(move || unsafe {
                let mut message = MSG::default();
                let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
                if send_id.send(GetCurrentThreadId()).is_err() {
                    return;
                }
                let mut current = None;
                let mut slot = 1;
                let mut timer = 0;
                while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                    match message.message {
                        CONFIGURE => {
                            let Ok((next, reply)) = pending.try_recv() else {
                                continue;
                            };
                            let result = if next == current {
                                Ok(())
                            } else {
                                let other = 3 - slot;
                                let registered = next.is_none_or(|chord| {
                                    RegisterHotKey(
                                        None,
                                        other,
                                        HOT_KEY_MODIFIERS(chord.modifiers) | MOD_NOREPEAT,
                                        chord.key,
                                    )
                                    .is_ok()
                                });
                                if registered {
                                    if current.is_some() {
                                        let _ = UnregisterHotKey(None, slot);
                                    }
                                    if timer != 0 {
                                        let _ = KillTimer(None, timer);
                                        timer = 0;
                                    }
                                    current = next;
                                    slot = other;
                                    Ok(())
                                } else {
                                    Err(VoiceError::HotkeyBusy)
                                }
                            };
                            let _ = reply.send(result);
                        }
                        WM_HOTKEY if message.wParam.0 == slot as usize => {
                            if let Some(chord) = current {
                                let voice = app.state::<super::Voice>();
                                if voice.hotkey_event(&app, true) {
                                    if input::held(chord) {
                                        if timer == 0 {
                                            timer = SetTimer(None, 0, 25, None);
                                        }
                                    } else {
                                        voice.hotkey_event(&app, false);
                                    }
                                }
                            }
                        }
                        WM_TIMER
                            if timer != 0
                                && message.wParam.0 == timer
                                && current.is_none_or(|chord| !input::held(chord)) =>
                        {
                            let _ = KillTimer(None, timer);
                            timer = 0;
                            app.state::<super::Voice>().hotkey_event(&app, false);
                        }
                        _ => {}
                    }
                }
                if current.is_some() {
                    let _ = UnregisterHotKey(None, slot);
                }
            })
            .ok()?;
        Some(Self {
            id: id.recv_timeout(Duration::from_secs(3)).ok()?,
            requests,
        })
    }

    pub fn configure(&self, chord: Option<Chord>) -> Result<(), VoiceError> {
        let (send, recv) = mpsc::sync_channel(1);
        self.requests
            .send((chord, send))
            .map_err(|_| VoiceError::HotkeyBusy)?;
        unsafe { PostThreadMessageW(self.id, CONFIGURE, WPARAM(0), LPARAM(0)) }
            .map_err(|_| VoiceError::HotkeyBusy)?;
        recv.recv_timeout(Duration::from_secs(3))
            .map_err(|_| VoiceError::HotkeyBusy)?
    }
}
