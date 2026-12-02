// [Diubah oleh Gemini - 2026-11-28] Titik masuk aplikasi Tauri 2 Glass Island.
// [Diubah oleh Gemini - 2026-11-29] Daftarkan command v2 media_seek dan set_app_volume; paksa latar transparan (0,0,0,0) dan jaga style overlay saat ScaleFactorChanged.
// [Diubah oleh Gemini - 2026-11-29] Daftarkan modul & command v5: notes_load, notes_save, notes_image_put/get/delete, clipboard_read, serta pembersihan gambar yatim saat start.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod i18n;
mod launcher;
mod endpoint;
mod edge_state;
mod desktop_status;
mod device_status;
mod downloads;
mod brightness;
mod desktop;
mod clipboard;
mod clipboard_history;
mod lyrics;
// [Diubah oleh Gemini - 2026-12-01] Tambah modul kebijakan hemat RAM WebView2 v16.
mod memory;
mod mixer;
mod commands;
mod drag_zone;
mod drop_target;
mod file_tools;
mod loops;
#[cfg(windows)]
mod banner_policy;
#[cfg(windows)]
mod beat_loop;
#[cfg(windows)]
mod beat_overlay;
mod beat_visual;
// [Diubah oleh Gemini - 2026-11-29]
mod guard;
mod guard_hosts;
mod guard_watch;
// [Astra 2026-11-29]
mod screentime;
mod guard_watch_native;
mod notes;
mod note_overlay;
mod settings;
mod shelf;
mod state;
mod system;
mod tray;
mod weather;
mod voice;
mod window_win;
mod yt_mini;

use crate::settings::load_settings;
use crate::state::{AppState, IslandShape};
use crate::window_win::{
    apply_acrylic_setting, apply_island_region, configure_window_styles, position_island,
    reconcile_visibility, show_no_activate,
};
use std::sync::atomic::Ordering;
use tauri::{Manager, WindowEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};

fn main() {
    // [Diubah oleh Gemini - 2026-12-01] Terapkan argumen browser hemat RAM WebView2 hasil benchmark A/B v16 (--disable-gpu hemat ~144 MiB Private / ~225 MiB Working Set, +1,15 poin CPU sistem, 60 fps p95 16,7 ms).
    #[cfg(windows)]
    memory::configure_default_browser_args(&[
        "--disable-gpu",
        "--disable-background-networking",
        "--disable-component-update",
        "--disable-sync",
    ]);
    let mut context = tauri::generate_context!();
    let test_profile = voice::test_profile()
        .or_else(yt_mini::test_profile)
        .or_else(memory::test_profile);
    if test_profile.is_some() {
        if let Some(main) = context.config_mut().app.windows.iter_mut().find(|win| win.label == "main") {
            main.create = false;
        }
    }
    let builder = tauri::Builder::default();
    let builder = if test_profile.is_some() {
        builder
    } else {
        builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            // Jika pengguna menjalankan ulang Glass Island, tampilkan pulau bila sempat disembunyikan.
            let state = app.state::<AppState>();
            if state.user_hidden.swap(false, Ordering::SeqCst) {
                reconcile_visibility(app, &state);
            } else if let Some(window) = app.get_webview_window("main") {
                let _ = position_island(&window);
                let _ = show_no_activate(&window);
            }
        }))
    };
    builder
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec![]),
        ))
        .setup(move |app| {
            // Tauri membuat direktori WebView sebelum runtime membaca override profil.
            if let Some(profile) = test_profile {
                if let Some(main) = app.config().app.windows.iter().find(|win| win.label == "main") {
                    tauri::WebviewWindowBuilder::from_config(app.handle(), main)?
                        .data_directory(profile)
                        .build()?;
                }
            }
            // [Astra 2026-11-29] Isolasi startup saat kedua path fixture diberikan.
            let fixture=std::env::var_os("GLASS_GUARD_DATA_DIR")
                .filter(|p|!p.is_empty() && guard_hosts::is_custom_hosts_path())
                .map(|dir|std::path::PathBuf::from(dir).join("app-data"));
            let config_dir = fixture.clone().or_else(|| app
                .path()
                .app_config_dir().ok())
                .unwrap_or_else(|| std::env::temp_dir().join("glass-island"));
            let initial_settings = load_settings(&config_dir);

            // [Claude 2026-11-30] Nama aplikasi berubah Glass Island -> Drop Panels. Entri autostart lama (nama lama,
            // exe lama) dihapus agar saat login tidak terbuka dua pulau; entri baru dibuat sinkronisasi di bawah.
            #[cfg(windows)]
            if fixture.is_none() {
                remove_legacy_autostart();
            }

            // Selaraskan status autostart bila berbeda dari settings tersimpan.
            let autolaunch = app.autolaunch();
            if let Ok(enabled_now) = autolaunch.is_enabled() {
                if fixture.is_none() && enabled_now != initial_settings.behavior.autostart {
                    let res = if initial_settings.behavior.autostart {
                        autolaunch.enable()
                    } else {
                        autolaunch.disable()
                    };
                    if let Err(err) = res {
                        eprintln!("[autostart] gagal sinkronisasi saat startup: {err}");
                    }
                }
            }

            let app_state = AppState::new(config_dir, initial_settings.clone());
            app.manage(app_state);
            // [Diubah oleh Gemini - 2026-12-01] Kelola kebijakan target memori WebView2 v16.
            app.manage(memory::MemoryPolicy::new());
            let is_fixture = fixture.is_some();
            let data_dir = match fixture { Some(dir)=>dir, None=>app.path().app_data_dir()? };
            let fixture_downloads = is_fixture.then(|| data_dir.join("Downloads"));
            #[cfg(windows)]
            if !is_fixture {
                let banners = banner_policy::BannerPolicy::new(&data_dir);
                if let Err(err) = banners.recover() {
                    eprintln!("[notifikasi] gagal memulihkan cadangan banner Windows: {err}");
                }
                app.manage(banners);
            }
            app.manage(voice::Voice::new(app.handle(), &data_dir, is_fixture));
            app.state::<voice::Voice>().startup(app.handle(), &initial_settings);
            app.manage(lyrics::Lyrics::new(&data_dir));
            app.manage(clipboard_history::History::new(&data_dir, initial_settings.clipboard.max_items));
            #[cfg(windows)]
            if !is_fixture { clipboard_history::start(app.handle().clone()); }
            app.manage(launcher::Catalog::new(&data_dir));
            endpoint::start_monitor(app.handle().clone());
            app.manage(shelf::Shelf::new(data_dir.clone()));
            app.manage(file_tools::FileJobs::default());
            // [Astra 2026-11-29]
            let guard=guard::GuardManager::new(&data_dir);
            let monitor=guard_watch_native::Monitor::new(guard.guard_dir().to_owned());
            monitor.sync_history(&guard);
            app.manage(guard);
            app.manage(monitor.clone());
            monitor.start(app.handle().clone())?;
            guard::spawn_guard_loop(app.handle().clone());
            app.manage(note_overlay::Overlays::new(data_dir.clone()));
            let notes_store = notes::NotesStore::new(data_dir);
            notes_store.cleanup_orphans_on_start();
            app.manage(notes_store);

            let state = app.state::<AppState>();
            if let Some(window) = app.get_webview_window("main") {
                if let Err(err) = configure_window_styles(&window) {
                    eprintln!("[window] gagal mengatur style overlay borderless: {err}");
                }
                let _ = desktop_status::register_caps(&window);
                if let Err(err) = window.set_background_color(Some(tauri::window::Color(0, 0, 0, 0)))
                {
                    eprintln!("[window] gagal mengatur warna latar transparan: {err}");
                }
                window_win::ISLAND_POSITION.store(
                    initial_settings.appearance.position.for_layout(initial_settings.appearance.layout_mode).code(),
                    std::sync::atomic::Ordering::Relaxed,
                );
                if let Err(err) = position_island(&window) {
                    eprintln!("[window] gagal memposisikan jendela: {err}");
                }
                if initial_settings.appearance.acrylic {
                    apply_acrylic_setting(&window, &state, true);
                }
                if let Err(err) = apply_island_region(
                    &window,
                    &state,
                    IslandShape::for_appearance(&initial_settings.appearance),
                    true,
                ) {
                    eprintln!("[window] gagal menerapkan region awal: {err}");
                }
                if let Err(err) = show_no_activate(&window) {
                    eprintln!("[window] gagal menampilkan jendela tanpa fokus: {err}");
                }
                if !state.is_panel_open() {
                    app.state::<memory::MemoryPolicy>().schedule_idle(
                        app.handle(),
                        "main",
                        memory::STARTUP_IDLE_DELAY,
                    );
                }

                // Re-posisi & perbarui region otomatis saat DPI / scale factor berubah.
                let app_handle = app.handle().clone();
                window.on_window_event(move |event| {
                    if matches!(event, WindowEvent::ScaleFactorChanged { .. }) {
                        if let Some(win) = app_handle.get_webview_window("main") {
                            let st = app_handle.state::<AppState>();
                            let _ = configure_window_styles(&win);
                            let _ = position_island(&win);
                            let shape = st.last_shape.read().map(|g| *g).unwrap_or_else(|_| {
                                let style = st
                                    .settings
                                    .read()
                                    .map(|s| s.appearance.idle_style)
                                    .unwrap_or_default();
                                IslandShape::default_for_style(style)
                            });
                            let _ = apply_island_region(&win, &st, shape, true);
                        }
                    }
                });
            }

            if let Err(err) = tray::setup_tray(app.handle(), &state) {
                eprintln!("[tray] gagal inisialisasi tray: {err}");
            }

            desktop_status::start_privacy(app.handle().clone());
            downloads::start(app.handle().clone(), fixture_downloads);
            brightness::start_monitor(app.handle().clone());
            loops::start_all(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            voice::voice_status,
            voice::voice_toggle,
            voice::voice_devices,
            voice::voice_meter,
            voice::voice_note,
            voice::voice_model,
            voice::voice_copy,
            voice::voice_fixture,
            i18n::get_language,
            i18n::set_language,
            // [Astra 2026-11-29]
            guard::guard_state,
            guard::guard_set_start,
            guard::guard_reset,
            guard::guard_resisted,
            guard::guard_blocker_status,
            guard::guard_blocker_install,
            guard::guard_blocker_uninstall,
            guard::guard_blocker_set,
            guard::guard_pending_cancel,
            guard_watch_native::guard_close_tab,
            guard_watch_native::screentime_get,
            commands::get_snapshot,
            commands::media_control,
            commands::media_seek,
            commands::set_app_volume,
            commands::island_shape,
            window_win::position_drag,
            beat_loop::beat_visual,
            commands::get_settings,
            commands::set_settings,
            commands::open_external,
            commands::quit_app,
            commands::notify_access,
            file_tools::file_pick,
            file_tools::file_webp_input,
            file_tools::file_run,
            file_tools::file_cancel,
            file_tools::file_open,
            file_tools::file_discard,
            shelf::shelf_list,
            shelf::shelf_add,
            shelf::shelf_remove,
            shelf::shelf_clear,
            shelf::shelf_start_drag,
            downloads::downloads_open,
            downloads::downloads_start_drag,
            shelf::shelf_reveal,
            note_overlay::note_overlay_open,
            note_overlay::note_overlay_restore,
            note_overlay::note_overlay_publish,
            note_overlay::note_overlay_request,
            note_overlay::note_overlay_control,
            notes::notes_load,
            notes::notes_save,
            notes::notes_image_put,
            notes::notes_image_get,
            notes::notes_image_delete,
            clipboard::clipboard_read,
            clipboard_history::clipboard_history_list,
            clipboard_history::clipboard_history_action,
            lyrics::lyrics_get,
            mixer::mixer_list,
            mixer::mixer_set,
            yt_mini::yt_mini_open,
            yt_mini::yt_mini_close,
            yt_mini::yt_video_title,
            launcher::apps_list,
            launcher::app_launch,
            endpoint::audio_master_get,
            endpoint::audio_master_set,
            endpoint::audio_devices,
            endpoint::audio_set_default,
            brightness::brightness_get,
            brightness::brightness_set,
        ])
        .build(context)
        .expect("gagal menjalankan Drop Panels")
        .run(|app,event| {
            // [Astra 2026-11-29]
            if matches!(event, tauri::RunEvent::ExitRequested { .. }) {
                app.state::<note_overlay::Overlays>().prepare_exit();
            }
            if matches!(event, tauri::RunEvent::Exit) {
                app.state::<AppState>().status_stopping.store(true, Ordering::Relaxed);
                endpoint::stop_monitor(app);
                app.state::<note_overlay::Overlays>().save();
                #[cfg(windows)]
                if let Some(banners) = app.try_state::<banner_policy::BannerPolicy>() {
                    banners.shutdown();
                }
                app.state::<guard_watch_native::Monitor>().shutdown();
            }
        });
}

/// Nama entri `HKCU\...\Run` sebelum aplikasi berganti nama menjadi Drop Panels.
const LEGACY_AUTOSTART_NAMES: [&str; 1] = ["Glass Island"];

#[cfg(windows)]
fn remove_legacy_autostart() {
    use windows::core::HSTRING;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE,
    };
    let mut key = HKEY::default();
    let path = HSTRING::from(r"Software\Microsoft\Windows\CurrentVersion\Run");
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, &path, Some(0), KEY_SET_VALUE, &mut key).is_ok() {
            for name in LEGACY_AUTOSTART_NAMES {
                let _ = RegDeleteValueW(key, &HSTRING::from(name));
            }
            let _ = RegCloseKey(key);
        }
    }
}
