// [Diubah oleh Gemini - 2026-12-01] Kebijakan hemat RAM WebView2 v16: ICoreWebView2_19::SetMemoryUsageTargetLevel(LOW/NORMAL) saat idle/aktif + merge argumen browser aman.
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Manager, WebviewWindow};

pub const MAIN_IDLE_DELAY: Duration = Duration::from_secs(5);
pub const STARTUP_IDLE_DELAY: Duration = Duration::from_secs(6);
pub const HIDDEN_IDLE_DELAY: Duration = Duration::from_secs(2);
pub const NOTE_IDLE_DELAY: Duration = Duration::from_secs(8);
pub const YT_IDLE_DELAY: Duration = Duration::from_secs(15);
pub const VOICE_PILL_IDLE_DELAY: Duration = Duration::from_secs(4);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryLevel {
    Normal,
    Low,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct WindowEntry {
    active: bool,
    level: MemoryLevel,
    generation: u64,
}

impl Default for WindowEntry {
    fn default() -> Self {
        Self {
            active: true,
            level: MemoryLevel::Normal,
            generation: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Transition {
    ApplyNow(MemoryLevel),
    ScheduleLow(u64),
    Noop,
}

#[derive(Default)]
struct Tracker {
    windows: HashMap<String, WindowEntry>,
}

impl Tracker {
    fn mark_active(&mut self, label: &str) -> Transition {
        let entry = self.windows.entry(label.to_owned()).or_default();
        entry.active = true;
        entry.generation = entry.generation.wrapping_add(1);
        if entry.level != MemoryLevel::Normal {
            entry.level = MemoryLevel::Normal;
            Transition::ApplyNow(MemoryLevel::Normal)
        } else {
            Transition::Noop
        }
    }

    fn mark_idle(&mut self, label: &str) -> Transition {
        let entry = self.windows.entry(label.to_owned()).or_default();
        if !entry.active && entry.level == MemoryLevel::Low {
            return Transition::Noop;
        }
        entry.active = false;
        entry.generation = entry.generation.wrapping_add(1);
        Transition::ScheduleLow(entry.generation)
    }

    fn commit_low(&mut self, label: &str, generation: u64) -> bool {
        let Some(entry) = self.windows.get_mut(label) else {
            return false;
        };
        if entry.active || entry.generation != generation || entry.level == MemoryLevel::Low {
            return false;
        }
        entry.level = MemoryLevel::Low;
        true
    }

    fn remove(&mut self, label: &str) {
        self.windows.remove(label);
    }

    #[cfg(test)]
    fn level_of(&self, label: &str) -> Option<MemoryLevel> {
        self.windows.get(label).map(|entry| entry.level)
    }
}

pub struct MemoryPolicy {
    enabled: bool,
    tracker: Mutex<Tracker>,
}

impl MemoryPolicy {
    pub fn new() -> Self {
        let disable_qa = ram_qa_enabled()
            && std::env::var("DROP_PANELS_DISABLE_MEMORY_DIET").as_deref() == Ok("1");
        Self {
            enabled: !disable_qa,
            tracker: Mutex::new(Tracker::default()),
        }
    }

    pub fn wake(&self, app: &AppHandle, label: &str) {
        if !self.enabled {
            return;
        }
        let transition = {
            let Ok(mut tracker) = self.tracker.lock() else {
                return;
            };
            tracker.mark_active(label)
        };
        if let Transition::ApplyNow(level) = transition {
            if let Some(window) = app.get_webview_window(label) {
                apply_webview_memory_level(&window, level);
            }
        }
    }

    pub fn wake_window(&self, window: &WebviewWindow) {
        if !self.enabled {
            return;
        }
        let transition = {
            let Ok(mut tracker) = self.tracker.lock() else {
                return;
            };
            tracker.mark_active(window.label())
        };
        if let Transition::ApplyNow(level) = transition {
            apply_webview_memory_level(window, level);
        }
    }

    pub fn schedule_idle(&self, app: &AppHandle, label: &str, delay: Duration) {
        if !self.enabled {
            return;
        }
        let transition = {
            let Ok(mut tracker) = self.tracker.lock() else {
                return;
            };
            tracker.mark_idle(label)
        };
        let Transition::ScheduleLow(generation) = transition else {
            return;
        };
        let app_clone = app.clone();
        let owned_label = label.to_owned();
        let delay = qa_scaled_delay(delay);
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(delay).await;
            let should_apply = {
                let policy = app_clone.state::<MemoryPolicy>();
                let Ok(mut tracker) = policy.tracker.lock() else {
                    return;
                };
                tracker.commit_low(&owned_label, generation)
            };
            if should_apply {
                if let Some(window) = app_clone.get_webview_window(&owned_label) {
                    apply_webview_memory_level(&window, MemoryLevel::Low);
                }
            }
        });
    }

    pub fn remove_window(&self, label: &str) {
        if let Ok(mut tracker) = self.tracker.lock() {
            tracker.remove(label);
        }
    }
}

fn qa_scaled_delay(delay: Duration) -> Duration {
    if ram_qa_enabled() {
        if let Ok(ms) = std::env::var("DROP_PANELS_QA_IDLE_MS") {
            if let Ok(parsed) = ms.trim().parse::<u64>() {
                if (100..=30_000).contains(&parsed) {
                    return Duration::from_millis(parsed);
                }
            }
        }
    }
    delay
}

pub fn ram_qa_enabled() -> bool {
    std::env::var("DROP_PANELS_RAM_QA").as_deref() == Ok("1")
        && crate::guard_hosts::is_custom_hosts_path()
        && std::env::var_os("GLASS_GUARD_DATA_DIR").is_some_and(|v| !v.is_empty())
}

pub fn test_profile() -> Option<PathBuf> {
    if !ram_qa_enabled() {
        return None;
    }
    std::env::var_os("WEBVIEW2_USER_DATA_FOLDER")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

/// Gabungkan flag bawaan Chromium/WebView2 tanpa menimpa override eksplisit pengguna atau QA.
pub fn merge_browser_args(existing: Option<&str>, defaults: &[&str]) -> String {
    let base = existing.unwrap_or("").trim();
    let tokens: Vec<&str> = base.split_whitespace().collect();
    let has_gpu_override = tokens.iter().any(|tok| {
        *tok == "--disable-gpu"
            || *tok == "--enable-gpu"
            || *tok == "--disable-gpu-compositing"
            || tok.starts_with("--use-gl=")
            || tok.starts_with("--use-angle=")
    });
    let mut out: Vec<String> = tokens.into_iter().map(str::to_owned).collect();
    for &flag in defaults {
        let key = flag.split('=').next().unwrap_or(flag);
        if (key == "--disable-gpu" || key == "--disable-gpu-compositing") && has_gpu_override {
            continue;
        }
        let already = out
            .iter()
            .any(|item| item.split('=').next().unwrap_or(item) == key);
        if !already {
            out.push(flag.to_owned());
        }
    }
    out.join(" ")
}

/// Terapkan flag bawaan WebView2 sebelum runtime Tauri membuat Environment WebView2.
#[cfg(windows)]
pub fn configure_default_browser_args(defaults: &[&str]) {
    if defaults.is_empty() {
        return;
    }
    if std::env::var("DROP_PANELS_KEEP_BROWSER_ARGS").as_deref() == Ok("1") {
        return;
    }
    let existing = std::env::var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS").ok();
    let merged = merge_browser_args(existing.as_deref(), defaults);
    if !merged.is_empty() {
        // Dipanggil tunggal di awal `main()` sebelum thread lain aktif.
        unsafe {
            std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", merged);
        }
    }
}

#[cfg(windows)]
fn apply_webview_memory_level(window: &WebviewWindow, level: MemoryLevel) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    };
    use windows::core::Interface;

    let target = match level {
        MemoryLevel::Normal => COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        MemoryLevel::Low => COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
    };
    let label = window.label().to_owned();
    if let Err(err) = window.with_webview(move |view| {
        let apply = || unsafe {
            let core = view.controller().CoreWebView2()?;
            if let Ok(core_19) = core.cast::<ICoreWebView2_19>() {
                core_19.SetMemoryUsageTargetLevel(target)?;
            }
            Ok::<(), windows::core::Error>(())
        };
        if let Err(err) = apply() {
            eprintln!("[memory:{label}] gagal mengatur MemoryUsageTargetLevel: {err}");
        }
    }) {
        eprintln!("[memory] gagal mengakses webview: {err}");
    }
}

#[cfg(not(windows))]
fn apply_webview_memory_level(_window: &WebviewWindow, _level: MemoryLevel) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracker_debounces_low_and_cancels_when_reawakened() {
        let mut tracker = Tracker::default();
        let Transition::ScheduleLow(gen1) = tracker.mark_idle("main") else {
            panic!("harus menjadwalkan LOW saat idle pertama");
        };
        assert_eq!(tracker.level_of("main"), Some(MemoryLevel::Normal));

        // Bangun sebelum timer selesai -> batalkan generasi lama.
        assert_eq!(tracker.mark_active("main"), Transition::Noop);
        assert!(!tracker.commit_low("main", gen1));
        assert_eq!(tracker.level_of("main"), Some(MemoryLevel::Normal));

        // Idle lagi -> generasi baru berhasil commit ke LOW.
        let Transition::ScheduleLow(gen2) = tracker.mark_idle("main") else {
            panic!("harus menjadwalkan LOW kembali");
        };
        assert_ne!(gen1, gen2);
        assert!(tracker.commit_low("main", gen2));
        assert_eq!(tracker.level_of("main"), Some(MemoryLevel::Low));

        // Idle berulang saat sudah LOW -> noop.
        assert_eq!(tracker.mark_idle("main"), Transition::Noop);

        // Bangun dari LOW -> langsung terapkan NORMAL.
        assert_eq!(
            tracker.mark_active("main"),
            Transition::ApplyNow(MemoryLevel::Normal)
        );
        assert_eq!(tracker.level_of("main"), Some(MemoryLevel::Normal));
    }

    #[test]
    fn tracker_isolates_windows_and_cleans_up_on_remove() {
        let mut tracker = Tracker::default();
        let Transition::ScheduleLow(g_note) = tracker.mark_idle("note-overlay-0") else {
            panic!("expected schedule");
        };
        let Transition::ScheduleLow(g_yt) = tracker.mark_idle("yt-mini") else {
            panic!("expected schedule");
        };
        assert!(tracker.commit_low("note-overlay-0", g_note));
        assert_eq!(tracker.level_of("note-overlay-0"), Some(MemoryLevel::Low));
        assert_eq!(tracker.level_of("yt-mini"), Some(MemoryLevel::Normal));

        tracker.remove("yt-mini");
        assert!(!tracker.commit_low("yt-mini", g_yt));
        assert_eq!(tracker.level_of("yt-mini"), None);
    }

    #[test]
    fn merge_browser_args_preserves_existing_and_respects_gpu_override() {
        let merged = merge_browser_args(
            Some("--remote-debugging-port=9555"),
            &["--disable-gpu", "--disable-background-networking"],
        );
        assert_eq!(
            merged,
            "--remote-debugging-port=9555 --disable-gpu --disable-background-networking"
        );

        let with_gpu = merge_browser_args(
            Some("--enable-gpu --remote-debugging-port=9555"),
            &["--disable-gpu", "--disable-background-networking"],
        );
        assert_eq!(
            with_gpu,
            "--enable-gpu --remote-debugging-port=9555 --disable-background-networking"
        );

        let no_dup = merge_browser_args(
            Some("--renderer-process-limit=2"),
            &["--renderer-process-limit=1", "--disable-sync"],
        );
        assert_eq!(no_dup, "--renderer-process-limit=2 --disable-sync");
    }
}
