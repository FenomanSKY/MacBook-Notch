// [Diubah oleh Gemini - 2026-12-08] Titik masuk MacBook Notch v2 (Pure Native Rust: CLI QA, Probe, Single-Instance, & Win32 Loop)
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod hotkeys;
mod pro_windows;
mod tray;
mod win32;

use notch_core::settings::Settings;
use notch_render::device::GraphicsDevice;
use notch_render::scenes::render_all_qa_snapshots;
use std::path::PathBuf;
use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
use windows::Win32::System::Threading::CreateMutexW;

struct InstanceMutex(HANDLE);

impl InstanceMutex {
    fn acquire() -> Option<Self> {
        let handle = unsafe { CreateMutexW(None, false, w!("Local\\MacBookNotch.V2")).ok()? };
        let already = unsafe { GetLastError() == ERROR_ALREADY_EXISTS };
        if already {
            unsafe {
                let _ = CloseHandle(handle);
            }
            None
        } else {
            Some(Self(handle))
        }
    }
}

impl Drop for InstanceMutex {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

fn install_crash_logger() {
    std::panic::set_hook(Box::new(|info| {
        let log_path = Settings::default_config_path()
            .parent()
            .map(|p| p.join("crash.log"))
            .unwrap_or_else(|| PathBuf::from("crash.log"));
        if let Some(parent) = log_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if log_path.is_file() {
            let old = log_path.with_file_name("crash.old.log");
            let _ = std::fs::rename(&log_path, old);
        }
        let bt = std::backtrace::Backtrace::capture();
        let msg = format!(
            "[{}] MacBook Notch v2.0.0 PANIC: {info}\nBacktrace:\n{bt}\n",
            chrono::Local::now().to_rfc3339()
        );
        let _ = std::fs::write(&log_path, msg);
    }));
}

fn main() {
    install_crash_logger();
    let args: Vec<String> = std::env::args().collect();

    // Mode Headless Visual QA: --render-snapshots <dir>
    if let Some(pos) = args.iter().position(|a| a == "--render-snapshots") {
        let out_dir = args
            .get(pos + 1)
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("qa/snapshots"));
        match render_all_qa_snapshots(&out_dir) {
            Ok(reports) => {
                let mut failed = 0usize;
                for rep in &reports {
                    let is_opaque = rep.name.contains("settings-")
                        || rep.name.contains("topbar-macos")
                        || rep.name.contains("launchpad-fullscreen")
                        || rep.name.contains("snip-region-overlay")
                        || rep.name.contains("color-loupe-overlay");
                    let alpha_ok = is_opaque || rep.audit.corner_max_alpha == 0;
                    let ok = !rep.hit_overlap
                        && rep.audit.non_transparent_pixels > 200
                        && alpha_ok;
                    if !ok {
                        failed += 1;
                    }
                    println!(
                        "{:<34} dpi={:>3} px={}x{} lit={:>7} cornerA={} overlap={} {}",
                        rep.name,
                        rep.dpi as u32,
                        rep.audit.width_px,
                        rep.audit.height_px,
                        rep.audit.non_transparent_pixels,
                        rep.audit.corner_max_alpha,
                        rep.hit_overlap,
                        if ok { "PASS" } else { "FAIL" }
                    );
                }
                println!(
                    "SUMMARY: {}/{} snapshots passed -> {}",
                    reports.len() - failed,
                    reports.len(),
                    out_dir.display()
                );
                if failed > 0 {
                    std::process::exit(1);
                }
                return;
            }
            Err(err) => {
                eprintln!("Snapshot render failed: {err:?}");
                std::process::exit(1);
            }
        }
    }

    // Mode Diagnostik Mandiri: --probe
    if args.iter().any(|a| a == "--probe") {
        let dev = GraphicsDevice::new_headless_warp();
        let cfg = Settings::default();
        println!(
            "MacBook Notch v2.0.0 Probe | warp_ok={} | default_shape={:?} | drag_delay={}ms",
            dev.is_ok(),
            cfg.shape,
            cfg.drag_return_delay_ms
        );
        if dev.is_err() {
            std::process::exit(1);
        }
        return;
    }

    let open_settings = args.iter().any(|a| a == "--settings");
    let _guard = match InstanceMutex::acquire() {
        Some(g) => g,
        None => return,
    };

    if let Err(err) = win32::run_app(open_settings) {
        eprintln!("MacBook Notch runtime error: {err:?}");
        std::process::exit(1);
    }
}
