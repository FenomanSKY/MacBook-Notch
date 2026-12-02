use serde::{Deserialize, Serialize};
use std::time::Duration;
use tauri::{
    AppHandle, Emitter, EventTarget, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    WindowEvent,
};

const LABEL: &str = "yt-mini";
const STATUS: &str = "focus-yt-status";

#[derive(Clone, Copy, Deserialize)]
pub(crate) struct Position {
    x: i32,
    y: i32,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MiniConfig {
    token: u32,
    id: String,
    title: String,
    volume: u8,
    always_on_top: bool,
}

pub(crate) fn test_profile() -> Option<std::path::PathBuf> {
    if cfg!(debug_assertions)
        && crate::guard_hosts::is_custom_hosts_path()
        && std::env::var("DROP_PANELS_YT_TEST_MUTE").as_deref() == Ok("1")
    {
        return std::env::var_os("WEBVIEW2_USER_DATA_FOLDER")
            .map(std::path::PathBuf::from)
            .filter(|path| path.is_absolute());
    }
    None
}

fn valid_id(id: &str) -> bool {
    id.len() == 11
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}

#[tauri::command]
pub(crate) async fn yt_mini_open(
    app: AppHandle,
    config: MiniConfig,
    position: Option<Position>,
) -> Result<Option<u64>, String> {
    if !valid_id(&config.id) || config.title.len() > 800 || config.volume > 100 {
        return Err("Pilihan video tidak valid".into());
    }

    let token = config.token;
    let mut init = serde_json::to_value(config).map_err(|err| err.to_string())?;
    init["referrer"] = format!("https://{}/", app.config().identifier).into();
    if cfg!(debug_assertions) && std::env::var("DROP_PANELS_YT_TEST_MUTE").as_deref() == Ok("1") {
        init["mute"] = true.into();
    }
    // Nilai JSON hanya dipasang pada dokumen lokal utama.
    let script = format!("if (window.top === window) window.__FOCUS_YT__ = {init};");
    let mut builder =
        WebviewWindowBuilder::new(&app, LABEL, WebviewUrl::App("yt-mini.html".into()))
            .title(crate::i18n::text(
                crate::i18n::language(&app.state::<crate::state::AppState>()),
                crate::i18n::Message::BackgroundSound,
            ))
            .inner_size(356.0, 232.0)
            .min_inner_size(200.0, 232.0)
            .decorations(false)
            .zoom_hotkeys_enabled(false)
            .disable_drag_drop_handler()
            .focused(false)
            .always_on_top(init["alwaysOnTop"].as_bool().unwrap_or(true))
            .use_https_scheme(true)
            .initialization_script(script)
            .on_navigation(|url| {
                url.path() == "/yt-mini.html"
                    && matches!(url.host_str(), Some("tauri.localhost" | "127.0.0.1"))
            })
            .on_new_window(|url, _| {
                let _ = crate::window_win::open_https_url(url.as_str());
                tauri::webview::NewWindowResponse::Deny
            });
    builder = if let Some((position, scale)) = position.and_then(|p| visible_position(&app, p)) {
        builder.position(f64::from(position.x) / scale, f64::from(position.y) / scale)
    } else {
        builder.center()
    };

    if let Some(profile) = test_profile().or_else(crate::memory::test_profile) {
        builder = builder.data_directory(profile);
    }
    let window = builder.build().map_err(|err| err.to_string())?;
    let handle = app.clone();
    window.on_window_event(move |event| {
        // [Diubah oleh Gemini - 2026-12-01] Kelola target memori WebView2 jendela yt-mini saat tidak disentuh.
        match event {
            WindowEvent::Focused(focused) => {
                if let Some(policy) = handle.try_state::<crate::memory::MemoryPolicy>() {
                    if *focused {
                        policy.wake(&handle, LABEL);
                    } else {
                        policy.schedule_idle(&handle, LABEL, crate::memory::YT_IDLE_DELAY);
                    }
                }
            }
            WindowEvent::Destroyed => {
                if let Some(policy) = handle.try_state::<crate::memory::MemoryPolicy>() {
                    policy.remove_window(LABEL);
                }
                let _ = handle.emit_to(
                    EventTarget::webview_window("main"),
                    STATUS,
                    serde_json::json!({ "token": token, "state": "closed" }),
                );
            }
            _ => {}
        }
    });
    if let Some(policy) = app.try_state::<crate::memory::MemoryPolicy>() {
        policy.schedule_idle(&app, LABEL, crate::memory::YT_IDLE_DELAY);
    }
    install_referrer(&app, &window).await.map_err(|err| {
        let _ = window.destroy();
        err.to_string()
    })?;

    Ok(if cfg!(debug_assertions) {
        std::env::var("DROP_PANELS_YT_TEST_SECONDS")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|seconds| (1..=120).contains(seconds))
    } else {
        None
    })
}

fn visible_position(app: &AppHandle, position: Position) -> Option<(Position, f64)> {
    let window = app.get_webview_window("main")?;
    window
        .available_monitors()
        .ok()?
        .into_iter()
        .find_map(|monitor| {
            let area = monitor.work_area();
            let scale = monitor.scale_factor();
            let x = i64::from(position.x) - i64::from(area.position.x);
            let y = i64::from(position.y) - i64::from(area.position.y);
            (x >= 0
                && y >= 0
                && (x as f64) + 356.0 * scale <= f64::from(area.size.width)
                && (y as f64) + 232.0 * scale <= f64::from(area.size.height))
            .then_some((position, scale))
        })
}

#[cfg(windows)]
async fn install_referrer(app: &AppHandle, window: &WebviewWindow) -> tauri::Result<()> {
    use webview2_com::{
        take_pwstr, Microsoft::Web::WebView2::Win32::*, WebResourceRequestedEventHandler,
    };
    use windows::core::{w, Interface, HSTRING, PWSTR};

    let referer = HSTRING::from(format!("https://{}/", app.config().identifier));
    let (installed, wait) = tokio::sync::oneshot::channel();
    window.with_webview(move |view| {
        // YouTube meminta identitas aplikasi desktop pada dokumen iframe pemutar.
        let attach = || unsafe {
            let core = view.controller().CoreWebView2()?;
            for pattern in [
                w!("https://www.youtube-nocookie.com/embed/*"),
                w!("https://www.youtube.com/embed/*"),
            ] {
                if let Ok(core_22) = core.cast::<ICoreWebView2_22>() {
                    core_22.AddWebResourceRequestedFilterWithRequestSourceKinds(
                        pattern,
                        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT,
                        COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_DOCUMENT,
                    )?;
                } else {
                    core.AddWebResourceRequestedFilter(
                        pattern,
                        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT,
                    )?;
                }
            }
            let handler = WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let request = args.Request()?;
                    let mut uri = PWSTR::null();
                    request.Uri(&mut uri)?;
                    let uri = take_pwstr(uri);
                    if uri.starts_with("https://www.youtube-nocookie.com/embed/")
                        || uri.starts_with("https://www.youtube.com/embed/")
                    {
                        request.Headers()?.SetHeader(w!("Referer"), &referer)?;
                    }
                }
                Ok(())
            }));
            core.add_WebResourceRequested(&handler, &mut 0)?;
            Ok::<(), windows::core::Error>(())
        };
        if let Err(err) = attach() {
            eprintln!("[yt-mini] gagal memasang referer WebView2: {err}");
        }
        let _ = installed.send(());
    })?;
    wait.await
        .map_err(|err| tauri::Error::Io(std::io::Error::other(err)))
}

#[cfg(not(windows))]
async fn install_referrer(_: &AppHandle, _: &WebviewWindow) -> tauri::Result<()> {
    Ok(())
}

#[tauri::command]
pub(crate) fn yt_mini_close(app: AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(LABEL) {
        window.destroy().map_err(|err| err.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn yt_video_title(id: String) -> Option<String> {
    if !valid_id(&id) {
        return None;
    }
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(5))
        .build()
        .ok()?;
    let watch = format!("https://www.youtube.com/watch?v={id}");
    let response = client
        .get("https://www.youtube.com/oembed")
        .query(&[("url", watch.as_str()), ("format", "json")])
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    let value = response.json::<serde_json::Value>().await.ok()?;
    value["title"]
        .as_str()
        .map(|title| title.trim().chars().take(200).collect())
}
