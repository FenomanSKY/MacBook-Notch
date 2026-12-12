// [Diubah oleh Gemini - 2026-12-12] Kanal lock-free BeatLoopback WASAPI 30Hz (bass + onset beat + energi pita lebar identik Glass Island) + fallback MasterPeakMeter, 0% beban saat hening

use crate::audio_synth::SoundEngine;
use crate::audio_win::{sample_audio_sessions, toggle_mute_pid, MasterPeakMeter};
use crate::banner_win::BannerSuppressor;
use crate::beat_win::BeatLoopback;
use crate::clipboard_win::{copy_text_to_clipboard, ClipboardMonitor};
use crate::desktop_pro_win::{
    detect_whatsapp_incoming_call, empty_recycle_bin, enumerate_dock_items,
    get_active_foreground_app, get_foreground_window_menus, get_master_volume_pct,
    list_recent_downloads, load_latest_user_photo_bgra, query_recycle_bin,
    read_browser_profile_badges, scan_start_menu_apps, set_display_projection,
    set_master_volume_pct, set_monitor_brightness, step_master_volume, TaskbarGuard,
};
use crate::downloads_win::scan_user_downloads;
use crate::file_tools_win::{compress_paths_to_zip, convert_shelf_file};
use crate::guard_win::{
    trigger_install_guard_helper, trigger_sync_hosts_via_task, GuardRuntimeMonitor,
};
use crate::lan_transfer::LanTransferServer;
use crate::media_win::MediaMonitor;
use crate::net_win::{
    ask_gemini_byok_mode, fetch_lyrics_lrclib, fetch_rates_frankfurter, fetch_weather_open_meteo,
    has_saved_ai_key, save_ai_key_dpapi,
};
use crate::privacy_win::read_privacy_status;
use crate::snip_ocr_win::{
    capture_screen_and_ocr, crop_save_and_ocr_region, generate_and_apply_wallpaper,
    sample_cursor_pixel_hex,
};
use crate::system_win::SystemMetricsMonitor;
use crate::tokens_win::scan_ai_tokens_today;
use crate::voice_memo_win::VoiceMemoRecorder;
use crate::{SensorCommand, SensorSnapshot, WM_APP_SENSOR_UPDATE};
use chrono::Local;
use notch_core::bloom::MediaBeatSample;
use notch_core::guard::{now_ms, GuardDoc};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

struct SharedBeatState {
    level_bits: AtomicU32,
    energy_bits: AtomicU32,
    onset: AtomicBool,
}

impl SharedBeatState {
    fn new() -> Self {
        Self {
            level_bits: AtomicU32::new(0.0f32.to_bits()),
            energy_bits: AtomicU32::new(0.0f32.to_bits()),
            onset: AtomicBool::new(false),
        }
    }

    fn store(&self, s: MediaBeatSample) {
        self.level_bits
            .store(s.level.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
        self.energy_bits
            .store(s.energy.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
        if s.beat {
            self.onset.store(true, Ordering::Release);
        }
    }

    fn take(&self) -> MediaBeatSample {
        MediaBeatSample {
            level: f32::from_bits(self.level_bits.load(Ordering::Relaxed)).clamp(0.0, 1.0),
            energy: f32::from_bits(self.energy_bits.load(Ordering::Relaxed)).clamp(0.0, 1.0),
            beat: self.onset.swap(false, Ordering::AcqRel),
        }
    }
}

pub struct SensorHub {
    cmd_tx: Sender<SensorCommand>,
    latest: Arc<Mutex<Option<SensorSnapshot>>>,
    expanded_flag: Arc<AtomicBool>,
    bloom_mode_flag: Arc<AtomicBool>,
    live_beat: Arc<SharedBeatState>,
    join: Option<JoinHandle<()>>,
}

impl SensorHub {
    pub fn start(target_hwnd: HWND) -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel::<SensorCommand>();
        let latest = Arc::new(Mutex::new(None));
        let expanded_flag = Arc::new(AtomicBool::new(false));
        let bloom_mode_flag = Arc::new(AtomicBool::new(false));
        let live_beat = Arc::new(SharedBeatState::new());

        let hwnd_raw = target_hwnd.0 as usize;
        let latest_bg = Arc::clone(&latest);
        let expanded_bg = Arc::clone(&expanded_flag);
        let bloom_bg = Arc::clone(&bloom_mode_flag);
        let beat_bg = Arc::clone(&live_beat);

        let join = thread::Builder::new()
            .name("notch-sensors".to_string())
            .spawn(move || {
                run_worker(hwnd_raw, cmd_rx, latest_bg, expanded_bg, bloom_bg, beat_bg);
            })
            .ok();

        Self {
            cmd_tx,
            latest,
            expanded_flag,
            bloom_mode_flag,
            live_beat,
            join,
        }
    }

    pub fn set_expanded(&self, expanded: bool) {
        let prev = self.expanded_flag.swap(expanded, Ordering::Relaxed);
        if expanded && !prev {
            let _ = self.cmd_tx.send(SensorCommand::RefreshNow);
        }
    }

    /// Memberi tahu sensor hub apakah mode visual Garis Bloom sedang tampil agar WASAPI Loopback dipantau real-time 30 Hz.
    pub fn set_bloom_mode(&self, active: bool) {
        let prev = self.bloom_mode_flag.swap(active, Ordering::Relaxed);
        if active && !prev {
            let _ = self.cmd_tx.send(SensorCommand::RefreshNow);
        }
    }

    /// Mengambil sampel beat WASAPI Loopback terbaru (`level`, `beat`, `energy`) secara lock-free (0 alokasi).
    pub fn take_live_beat(&self) -> MediaBeatSample {
        self.live_beat.take()
    }

    /// Membaca puncak energi audio live (`0.0..=1.0`) secara lock-free.
    pub fn live_beat_peak(&self) -> f32 {
        let s = self.live_beat.take();
        s.level.max(s.energy)
    }

    pub fn send(&self, cmd: SensorCommand) {
        let _ = self.cmd_tx.send(cmd);
    }

    pub fn take_latest(&self) -> Option<SensorSnapshot> {
        self.latest.lock().ok().and_then(|mut g| g.take())
    }
}

impl Drop for SensorHub {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(SensorCommand::Shutdown);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

fn run_worker(
    hwnd_raw: usize,
    cmd_rx: Receiver<SensorCommand>,
    latest: Arc<Mutex<Option<SensorSnapshot>>>,
    expanded_flag: Arc<AtomicBool>,
    bloom_mode_flag: Arc<AtomicBool>,
    live_beat: Arc<SharedBeatState>,
) {
    let com_ok = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };

    let mut sys_mon = SystemMetricsMonitor::default();
    let mut media_mon = MediaMonitor::default();
    let mut master_meter = MasterPeakMeter::default();
    let mut beat_loopback: Option<BeatLoopback> = None;
    let mut beat_endpoint_check = Instant::now();
    let mut beat_retry_after = Instant::now();
    let mut last_audio_activity = Instant::now() - Duration::from_secs(10);
    let mut clip_mon = ClipboardMonitor::default();
    let mut guard_mon = GuardRuntimeMonitor::default();
    let mut banner_sup = BannerSuppressor::new(BannerSuppressor::default_path());
    let mut sound_eng = SoundEngine::default();
    let mut taskbar_guard = TaskbarGuard::new(TaskbarGuard::default_marker());
    let mut lan_server: Option<LanTransferServer> = None;
    let mut voice_rec: Option<VoiceMemoRecorder> = None;

    let today_str = Local::now().format("%Y-%m-%d").to_string();
    let mut guard_doc = GuardDoc::load_or_default(&GuardDoc::default_path(), now_ms(), &today_str);
    let mut screen_time_enabled = true;

    let mut last_tokens_at = Instant::now() - Duration::from_secs(60);
    let mut cached_tokens = crate::tokens_win::AiTokenTotals::default();
    let mut last_downloads_at = Instant::now() - Duration::from_secs(60);
    let mut cached_downloads = Vec::new();
    let mut last_launcher_at = Instant::now() - Duration::from_secs(300);
    let mut last_dock_at = Instant::now() - Duration::from_secs(60);
    let mut last_wa_at = Instant::now() - Duration::from_secs(60);
    let mut last_lyrics_key = String::new();
    let mut last_clip_text = String::new();
    let mut last_master_vol: Option<u8> = get_master_volume_pct();
    let mut dock_polling_active = false;
    let mut dock_pinned_list: Vec<String> = Vec::new();
    let mut topbar_polling_active = false;
    let mut last_pro_extras_at = Instant::now() - Duration::from_secs(300);
    let mut ai_key_cached = has_saved_ai_key();
    let mut pending_memo_saved: Option<String> = None;

    // Buffer kejadian sekali-kirim yang muncul akibat perintah pengguna
    let mut pending_weather: Option<(i16, String)> = None;
    let mut pending_lyrics: Option<Vec<notch_core::navigation::LyricLine>> = None;
    let mut pending_rates: Option<BTreeMap<String, f64>> = None;
    let mut pending_ocr: Option<String> = None;
    let mut pending_color: Option<String> = None;
    let mut pending_ai_reply: Option<String> = None;
    let mut pending_toast: Option<String> = None;

    loop {
        let expanded = expanded_flag.load(Ordering::Relaxed);
        let sys = sys_mon.sample();
        let media = media_mon.sample();
        let privacy = read_privacy_status();
        if expanded {
            last_master_vol = get_master_volume_pct();
        }
        let master_vol = last_master_vol;

        let media_playing_now = media.playing;
        let master_peak_now = if media_playing_now || bloom_mode_flag.load(Ordering::Relaxed) {
            if let Some(lb) = beat_loopback.as_mut() {
                if let Ok(s) = lb.poll() {
                    if s.level > 0.008 || s.energy > 0.008 || s.beat {
                        last_audio_activity = Instant::now();
                    }
                    live_beat.store(s);
                    s.level.max(s.energy)
                } else {
                    beat_loopback = None;
                    beat_retry_after = Instant::now() + Duration::from_secs(2);
                    let p = master_meter.sample();
                    live_beat.store(MediaBeatSample {
                        level: p,
                        beat: false,
                        energy: p,
                    });
                    p
                }
            } else {
                let p = master_meter.sample();
                if p > 0.008 {
                    last_audio_activity = Instant::now();
                }
                live_beat.store(MediaBeatSample {
                    level: p,
                    beat: false,
                    energy: p,
                });
                p
            }
        } else {
            beat_loopback = None;
            live_beat.store(MediaBeatSample::default());
            0.0
        };
        let (audio_apps, session_peak) = if expanded || media_playing_now {
            sample_audio_sessions()
        } else {
            (Vec::new(), 0.0)
        };
        let beat_level = session_peak.max(master_peak_now);

        if last_tokens_at.elapsed() >= Duration::from_secs(60)
            || (expanded && last_tokens_at.elapsed() >= Duration::from_secs(12))
        {
            cached_tokens = scan_ai_tokens_today(Local::now().date_naive());
            last_tokens_at = Instant::now();
        }

        if last_downloads_at.elapsed() >= Duration::from_secs(8)
            || (expanded && last_downloads_at.elapsed() >= Duration::from_secs(2))
        {
            cached_downloads = scan_user_downloads();
            last_downloads_at = Instant::now();
        }

        let new_clipboard_text = clip_mon.poll_new_text();
        if let Some(ref txt) = new_clipboard_text {
            last_clip_text = txt.clone();
        }

        // Focus Guard + Screen Time aktif terus di latar (ringan, throttled UIA)
        let guard_upd = guard_mon.sample(&guard_doc, screen_time_enabled);

        // Launcher Start Menu + Desktop dipindai sekali saat startup/panel dibuka (tiap 5 menit, maks 96 aplikasi berikon)
        let launcher_apps = if last_launcher_at.elapsed() >= Duration::from_secs(300) {
            last_launcher_at = Instant::now();
            Some(scan_start_menu_apps(96))
        } else {
            None
        };

        // Dock items disegarkan saat Dock diaktifkan atau panel terbuka
        let dock_items = if (dock_polling_active || expanded)
            && last_dock_at.elapsed() >= Duration::from_secs(3)
        {
            last_dock_at = Instant::now();
            Some(enumerate_dock_items(&dock_pinned_list))
        } else {
            None
        };

        // Ekstra Windows Pro (Downloads Stack, Recycle Bin, Profil Browser, Photo Gallery) tiap 20 detik
        let (dock_downloads_entries, recycle_bin_stats, browser_profiles, widget_photo) =
            if last_pro_extras_at.elapsed() >= Duration::from_secs(20) {
                last_pro_extras_at = Instant::now();
                (
                    Some(list_recent_downloads(8)),
                    Some(query_recycle_bin()),
                    Some(read_browser_profile_badges()),
                    load_latest_user_photo_bgra(240),
                )
            } else {
                (None, None, None, None)
            };

        // WhatsApp incoming call detector tiap 5 detik (hemat EnumWindows saat idle)
        let wa_caller = if last_wa_at.elapsed() >= Duration::from_secs(5) {
            last_wa_at = Instant::now();
            detect_whatsapp_incoming_call()
        } else {
            None
        };

        // File baru yang diunggah dari HP lewat server LAN
        let lan_new_files: Vec<PathBuf> = lan_server
            .as_ref()
            .map(LanTransferServer::take_received_files)
            .unwrap_or_default();
        if !lan_new_files.is_empty() {
            pending_toast = Some(format!(
                "{} file diterima dari HP ke Rak File",
                lan_new_files.len()
            ));
        }

        let (active_window_app, active_window_title, active_window_menus) = if topbar_polling_active
        {
            let (a, t) = get_active_foreground_app();
            let menus = get_foreground_window_menus();
            (Some(a), Some(t), Some(menus))
        } else {
            (None, None, None)
        };

        let snap = SensorSnapshot {
            battery_pct: sys.battery_pct,
            battery_charging: sys.battery_charging,
            cpu_pct: sys.cpu_pct,
            ram_pct: sys.ram_pct,
            ram_used_gb: sys.ram_used_gb,
            ram_total_gb: sys.ram_total_gb,
            master_volume_pct: master_vol,
            media,
            audio_apps,
            beat_level,
            privacy,
            claude_tokens_today: cached_tokens.claude_today,
            codex_tokens_today: cached_tokens.codex_today,
            ai_est_cost_usd: cached_tokens.est_cost_usd,
            codex_limit_pct: cached_tokens.codex_limit_pct,
            downloads: cached_downloads.clone(),
            new_clipboard_text,
            guard_alert: guard_upd.alert,
            guard_hosts_applied: guard_upd.hosts_applied,
            guard_helper_installed: guard_upd.helper_installed,
            guard_lock_remaining_secs: guard_upd.locked_remaining_secs,
            screen_time: guard_upd.screen_time,
            weather_update: pending_weather.take(),
            lyrics_update: pending_lyrics.take(),
            rates_update: pending_rates.take(),
            ocr_result: pending_ocr.take(),
            picked_color_hex: pending_color.take(),
            lan_url: lan_server.as_ref().map(|s| s.url.clone()),
            lan_active: lan_server.is_some(),
            lan_new_files,
            ai_key_configured: ai_key_cached,
            ai_reply: pending_ai_reply.take(),
            wa_caller,
            launcher_apps,
            dock_items,
            active_window_app,
            active_window_title,
            active_window_menus,
            dock_downloads_entries,
            recycle_bin_stats,
            browser_profiles,
            widget_photo,
            voice_memo_recording: voice_rec.is_some(),
            voice_memo_saved: pending_memo_saved.take(),
            toast_message: pending_toast.take(),
        };

        if let Ok(mut guard) = latest.lock() {
            *guard = Some(snap);
        }
        unsafe {
            let _ = PostMessageW(
                Some(HWND(hwnd_raw as *mut core::ffi::c_void)),
                WM_APP_SENSOR_UPDATE,
                WPARAM(0),
                LPARAM(0),
            );
        }

        // Adaptif hemat CPU: 1,2 dtk saat panel terbuka/lock aktif, 2,5 dtk saat idle + Guard, 4 dtk saat Guard off.
        // Saat musik aktif atau mode Garis Bloom tampil, lakukan sub-sampling puncak audio master 25 Hz (40 ms, 1 COM call mikro)
        // tanpa menjalankan ulang scan sistem/Guard/Downloads yang berat!
        let sleep_dur = if expanded || guard_upd.locked_remaining_secs > 0 {
            Duration::from_millis(1_200)
        } else if guard_doc.blocker.enabled {
            Duration::from_millis(2_500)
        } else {
            Duration::from_secs(4)
        };

        let deadline = Instant::now() + sleep_dur;
        let received_cmd = loop {
            let now_t = Instant::now();
            if now_t >= deadline {
                break Err(RecvTimeoutError::Timeout);
            }
            let rem = deadline.saturating_duration_since(now_t);
            let bloom_on = bloom_mode_flag.load(Ordering::Relaxed);
            let want_beat = media_playing_now || bloom_on;
            if !want_beat && beat_loopback.is_some() {
                beat_loopback = None;
                live_beat.store(MediaBeatSample::default());
            }
            let step = if media_playing_now
                || (bloom_on && last_audio_activity.elapsed() < Duration::from_secs(2))
            {
                rem.min(Duration::from_millis(34))
            } else if bloom_on {
                rem.min(Duration::from_millis(180))
            } else {
                rem
            };
            match cmd_rx.recv_timeout(step) {
                Err(RecvTimeoutError::Timeout) => {
                    if media_playing_now || bloom_mode_flag.load(Ordering::Relaxed) {
                        if beat_endpoint_check.elapsed() >= Duration::from_secs(2) {
                            beat_endpoint_check = Instant::now();
                            if beat_loopback
                                .as_ref()
                                .is_some_and(|stream| !stream.is_default())
                            {
                                beat_loopback = None;
                            }
                        }
                        if beat_loopback.is_none() && Instant::now() >= beat_retry_after {
                            match BeatLoopback::start() {
                                Ok(lb) => {
                                    beat_loopback = Some(lb);
                                    beat_endpoint_check = Instant::now();
                                }
                                Err(_) => {
                                    beat_retry_after = Instant::now() + Duration::from_secs(2);
                                }
                            }
                        }
                        let sample = if let Some(lb) = beat_loopback.as_mut() {
                            match lb.poll() {
                                Ok(s) => s,
                                Err(_) => {
                                    beat_loopback = None;
                                    beat_retry_after = Instant::now() + Duration::from_secs(2);
                                    let p = master_meter.sample();
                                    MediaBeatSample {
                                        level: p,
                                        beat: false,
                                        energy: p,
                                    }
                                }
                            }
                        } else {
                            let p = master_meter.sample();
                            MediaBeatSample {
                                level: p,
                                beat: false,
                                energy: p,
                            }
                        };
                        if sample.level > 0.008 || sample.energy > 0.008 || sample.beat {
                            last_audio_activity = Instant::now();
                        }
                        live_beat.store(sample);
                    }
                }
                other => break other,
            }
        };

        match received_cmd {
            Ok(SensorCommand::Shutdown) | Err(RecvTimeoutError::Disconnected) => break,
            Ok(SensorCommand::RefreshNow) => continue,
            Ok(SensorCommand::Media(mcmd)) => {
                let _ = media_mon.control(mcmd);
                thread::sleep(Duration::from_millis(120));
            }
            Ok(SensorCommand::ToggleMutePid(pid)) => {
                let _ = toggle_mute_pid(pid);
            }
            Ok(SensorCommand::StepMasterVolume(delta)) => {
                if let Some(v) = step_master_volume(delta) {
                    last_master_vol = Some(v);
                    pending_toast = Some(format!("Volume Master: {v}%"));
                }
            }
            Ok(SensorCommand::SetMasterVolumePct(pct)) => {
                if let Some(v) = set_master_volume_pct(pct) {
                    last_master_vol = Some(v);
                }
            }
            Ok(SensorCommand::SetBrightness(pct)) => {
                if set_monitor_brightness(pct) {
                    pending_toast = Some(format!("Kecerahan: {pct}%"));
                } else {
                    pending_toast = Some("Kecerahan panel eksternal tidak didukung WMI".to_string());
                }
            }
            Ok(SensorCommand::SetDisplayProjection(mode)) => {
                if set_display_projection(mode) {
                    pending_toast = Some(format!("Proyeksi layar: {}", mode.label_id()));
                } else {
                    pending_toast = Some("Gagal menjalankan DisplaySwitch Windows".to_string());
                }
            }
            Ok(SensorCommand::CopyClipboard(text)) => {
                let _ = copy_text_to_clipboard(&text);
                last_clip_text = text;
            }
            Ok(SensorCommand::UpdateGuardConfig {
                doc,
                screen_time_enabled: st,
            }) => {
                guard_doc = *doc;
                screen_time_enabled = st;
            }
            Ok(SensorCommand::InstallGuardHelper(cfg_path)) => {
                match trigger_install_guard_helper(&cfg_path) {
                    Ok(()) => {
                        pending_toast =
                            Some("Prompt UAC helper hosts dibuka — ikuti konfirmasi".to_string());
                    }
                    Err(e) => {
                        pending_toast = Some(format!("Pasang helper: {e}"));
                    }
                }
            }
            Ok(SensorCommand::SyncGuardHosts) => {
                let ok = trigger_sync_hosts_via_task();
                pending_toast = Some(if ok {
                    "Daftar blokir hosts disinkronkan".to_string()
                } else {
                    "Helper hosts belum terpasang (klik Pasang Helper)".to_string()
                });
            }
            Ok(SensorCommand::SetHideWindowsBanners(on)) => {
                banner_sup.set_enabled(on);
                pending_toast = Some(if on {
                    "Banner notifikasi Windows disembunyikan".to_string()
                } else {
                    "Banner notifikasi Windows dipulihkan".to_string()
                });
            }
            Ok(SensorCommand::SetAmbientSound(kind)) => {
                sound_eng.set_ambient(kind);
            }
            Ok(SensorCommand::PlayTone(preset)) => {
                sound_eng.play_tone(preset);
            }
            Ok(SensorCommand::PlayLocalWav(path)) => {
                if !sound_eng.play_local_wav(&path) {
                    sound_eng.play_tone(notch_core::settings::TonePreset::AdzanChime);
                }
            }
            Ok(SensorCommand::CompressShelfZip(paths)) => match compress_paths_to_zip(&paths) {
                Ok(out) => {
                    pending_toast = Some(format!(
                        "ZIP siap: {}",
                        out.file_name().and_then(|s| s.to_str()).unwrap_or("arsip.zip")
                    ));
                }
                Err(e) => pending_toast = Some(format!("Kompres gagal: {e}")),
            },
            Ok(SensorCommand::ConvertShelfFirst(path)) => match convert_shelf_file(&path) {
                Ok(out) => {
                    pending_toast = Some(format!(
                        "Konversi selesai: {}",
                        out.file_name().and_then(|s| s.to_str()).unwrap_or("hasil")
                    ));
                }
                Err(e) => pending_toast = Some(format!("Konversi gagal: {e}")),
            },
            Ok(SensorCommand::RunScreenSnipOcr) => match capture_screen_and_ocr() {
                Ok((path, text)) => {
                    if !text.is_empty() {
                        let _ = copy_text_to_clipboard(&text);
                        pending_ocr = Some(text);
                        pending_toast = Some("Snip tersimpan & teks OCR disalin!".to_string());
                    } else {
                        pending_toast = Some(format!(
                            "Snip tersimpan: {}",
                            path.file_name().and_then(|s| s.to_str()).unwrap_or("snip.bmp")
                        ));
                    }
                }
                Err(e) => pending_toast = Some(format!("Snip gagal: {e}")),
            },
            Ok(SensorCommand::PickCursorColor) => {
                if let Some((hex, _, _, _)) = sample_cursor_pixel_hex() {
                    let _ = copy_text_to_clipboard(&hex);
                    pending_color = Some(hex.clone());
                    pending_toast = Some(format!("Warna {hex} disalin ke clipboard"));
                }
            }
            Ok(SensorCommand::ToggleLanTransfer(enable)) => {
                if enable {
                    if lan_server.is_none() {
                        match LanTransferServer::start() {
                            Ok(srv) => {
                                pending_toast = Some("Server LAN Transfer HP aktif".to_string());
                                lan_server = Some(srv);
                            }
                            Err(e) => pending_toast = Some(format!("LAN gagal: {e}")),
                        }
                    }
                } else {
                    lan_server = None;
                    pending_toast = Some("Server LAN Transfer ditutup".to_string());
                }
            }
            Ok(SensorCommand::RefreshCurrencyRates) => match fetch_rates_frankfurter() {
                Ok(map) => {
                    pending_rates = Some(map);
                    pending_toast = Some("Kurs mata uang diperbarui".to_string());
                }
                Err(e) => pending_toast = Some(format!("Kurs offline: {e}")),
            },
            Ok(SensorCommand::RefreshWeather { lat, lon }) => {
                if let Ok(w) = fetch_weather_open_meteo(lat, lon) {
                    pending_weather = Some(w);
                }
            }
            Ok(SensorCommand::FetchLyrics { title, artist }) => {
                let key = format!("{title}|{artist}");
                if key != last_lyrics_key {
                    last_lyrics_key = key;
                    if let Ok(lines) = fetch_lyrics_lrclib(&title, &artist) {
                        pending_lyrics = Some(lines);
                    }
                }
            }
            Ok(SensorCommand::SaveAiKeyFromClipboard) => {
                let txt = clip_mon
                    .poll_new_text()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| last_clip_text.clone());
                match save_ai_key_dpapi(&txt) {
                    Ok(()) => {
                        ai_key_cached = true;
                        pending_toast = Some("API Key Gemini tersimpan terenkripsi DPAPI".to_string())
                    }
                    Err(e) => pending_toast = Some(e),
                }
            }
            Ok(SensorCommand::SaveAiKeyDirect(raw_key)) => match save_ai_key_dpapi(&raw_key) {
                Ok(()) => {
                    ai_key_cached = true;
                    pending_toast = Some("API Key Gemini tersimpan terenkripsi DPAPI".to_string());
                }
                Err(e) => pending_toast = Some(e),
            },
            Ok(SensorCommand::AskAiFromClipboard { mode, fast_model }) => {
                let prompt = clip_mon
                    .poll_new_text()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| last_clip_text.clone());
                match ask_gemini_byok_mode(&prompt, mode, fast_model) {
                    Ok(ans) => {
                        let _ = copy_text_to_clipboard(&ans);
                        pending_ai_reply = Some(ans);
                        pending_toast = Some("Jawaban AI disalin ke clipboard".to_string());
                    }
                    Err(e) => {
                        pending_ai_reply = Some(e.clone());
                        pending_toast = Some(e);
                    }
                }
            }
            Ok(SensorCommand::AskAiPrompt {
                prompt,
                mode,
                fast_model,
            }) => match ask_gemini_byok_mode(&prompt, mode, fast_model) {
                Ok(ans) => {
                    let _ = copy_text_to_clipboard(&ans);
                    pending_ai_reply = Some(ans);
                    pending_toast = Some("Jawaban AI disalin ke clipboard".to_string());
                }
                Err(e) => {
                    pending_ai_reply = Some(e.clone());
                    pending_toast = Some(e);
                }
            },
            Ok(SensorCommand::CropSnipOcr {
                screen_w,
                screen_h,
                screen_bgra,
                x,
                y,
                w,
                h,
            }) => match crop_save_and_ocr_region(screen_w, screen_h, &screen_bgra, x, y, w, h) {
                Ok((path, ocr)) => {
                    if !ocr.is_empty() {
                        let _ = copy_text_to_clipboard(&ocr);
                        pending_ocr = Some(ocr);
                        pending_toast = Some("Potongan disimpan + teks OCR disalin".to_string());
                    } else {
                        pending_toast = Some(format!(
                            "Potongan tersimpan: {}",
                            path.file_name().and_then(|s| s.to_str()).unwrap_or("snip.bmp")
                        ));
                    }
                }
                Err(e) => pending_toast = Some(e),
            },
            Ok(SensorCommand::ToggleVoiceMemo) => {
                if let Some(rec) = voice_rec.take() {
                    if let Some(saved) = rec.stop_and_save() {
                        let name = saved
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("Memo.wav")
                            .to_string();
                        pending_memo_saved = Some(saved.to_string_lossy().into_owned());
                        pending_toast = Some(format!("Memo suara disimpan: {name}"));
                    } else {
                        pending_toast = Some("Rekaman terlalu pendek".to_string());
                    }
                } else {
                    match VoiceMemoRecorder::start() {
                        Ok(rec) => {
                            voice_rec = Some(rec);
                            pending_toast = Some("Merekam memo suara offline (.WAV)...".to_string());
                        }
                        Err(e) => pending_toast = Some(e),
                    }
                }
            }
            Ok(SensorCommand::RefreshLauncherApps) => {
                last_launcher_at = Instant::now() - Duration::from_secs(600);
            }
            Ok(SensorCommand::SetTopBarPolling(on)) => {
                topbar_polling_active = on;
            }
            Ok(SensorCommand::ApplyWallpaper { kind, grain }) => {
                match generate_and_apply_wallpaper(kind, grain) {
                    Ok(_) => {
                        pending_toast = Some(format!("Wallpaper {} diterapkan", kind.label_id()));
                    }
                    Err(e) => pending_toast = Some(format!("Wallpaper gagal: {e}")),
                }
            }
            Ok(SensorCommand::SetTaskbarHidden(hide)) => {
                taskbar_guard.set_hidden(hide);
                pending_toast = Some(if hide {
                    "Taskbar disembunyikan (otomatis pulih saat keluar)".to_string()
                } else {
                    "Taskbar Windows dipulihkan".to_string()
                });
            }
            Ok(SensorCommand::RefreshDockItems(pinned)) => {
                dock_polling_active = true;
                dock_pinned_list = pinned;
                last_dock_at = Instant::now() - Duration::from_secs(60);
            }
            Ok(SensorCommand::RefreshProExtras) => {
                last_pro_extras_at = Instant::now() - Duration::from_secs(300);
            }
            Ok(SensorCommand::EmptyRecycleBin) => {
                if empty_recycle_bin() {
                    last_pro_extras_at = Instant::now() - Duration::from_secs(300);
                    pending_toast = Some("Recycle Bin berhasil dikosongkan".to_string());
                } else {
                    pending_toast = Some("Recycle Bin sudah kosong atau batal".to_string());
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
    }

    guard_mon.flush();
    banner_sup.restore();
    sound_eng.stop();
    taskbar_guard.set_hidden(false);
    drop(voice_rec);
    drop(lan_server);

    if com_ok {
        unsafe {
            CoUninitialize();
        }
    }
}
