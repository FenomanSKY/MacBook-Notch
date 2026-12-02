# MacBook Notch

**MacBook Notch** brings an Apple MacBook-inspired OLED dynamic notch, Live Wings, native hardware HUD, drag-and-drop file tray, offline voice dictation, and focus tools to **Windows 11** — built natively with **Tauri 2 (Rust)** and **Vanilla TypeScript (Vite)**.

> **Notice:** MacBook Notch is an independent open-source project for Windows. It is not affiliated with, sponsored by, or endorsed by Apple Inc. "MacBook" is a trademark of Apple Inc.

![MacBook Notch expanded media cockpit](docs/screenshots/overview.png)

| Custom Center Indicator (No Fake Camera Dot) | Live Wings Idle Strip |
|---|---|
| ![Custom Center Indicator](docs/screenshots/notch-idle.png) | ![MacBook Notch Live Wings](docs/screenshots/live-wings.png) |

| Hardware HUD (Brightness / Bluetooth) | Drag-and-Drop Tray | Appearance Settings |
|---|---|---|
| ![Hardware HUD](docs/screenshots/hud.png) | ![Drop Tray](docs/screenshots/drop-tray.png) | ![Appearance Settings](docs/screenshots/settings.png) |

---

## Which Edition Should I Download?

This project is distributed as **two separate Windows applications & repositories** so users can pick their preferred look immediately (or install **both side-by-side** with separate Start Menu names, binaries, and settings profiles):

| Edition | Repository | Windows Installer | Binary & App ID | Default Idle & Expanded Look |
|---|---|---|---|---|
| **Drop Panels** *(Half-Bowl)* | [FenomanSKY/Drop-Panels](https://github.com/FenomanSKY/Drop-Panels) | `Drop-Panels-0.1.1-x64-setup.exe` | `drop-panels.exe` (`com.glassisland.app`) | Minimal beat-reactive top bloom line -> Liquid Glass half-bowl |
| **MacBook Notch** *(OLED Notch)* | [FenomanSKY/MacBook-Notch](https://github.com/FenomanSKY/MacBook-Notch) | `MacBook-Notch-0.1.1-x64-setup.exe` | `macbook-notch.exe` (`com.glassisland.macbook-notch`) | Concave OLED notch with custom center indicator + Live Wings -> OLED / Glass notch cockpit |

- **Download MacBook Notch:** Grab `MacBook-Notch-0.1.1-x64-setup.exe` from [GitHub Releases](https://github.com/FenomanSKY/MacBook-Notch/releases/latest).
- **Looking for Drop Panels instead?** Visit [Drop-Panels](https://github.com/FenomanSKY/Drop-Panels).

---

## Highlights (MacBook Notch)

- Starts in **Apple MacBook OLED Notch** mode (`edition.json`: `"macbook-notch"`).
- **No fake webcam lens dot:** Since Windows monitors don't have a physical camera inside the top notch, the center displays your choice of live indicator — **Clock**, **Clock & Weather**, **Weather**, **CPU & RAM**, **Notifications**, or **Clean (empty)** — configurable in **Settings -> Appearance** with live preview.
- Idle state fuses smoothly into the top bezel with concave shoulders and expands **Live Wings** (spinning album art, active downloads, 5-bar music equalizer, green camera / amber mic privacy dots) while automatically compacting your center indicator so nothing crowds.
- Includes **Hardware HUD** (Volume, Brightness, Mute, Caps Lock, Bluetooth battery, Charging pulse), **Quick Mirror** webcam check, and a **3-zone Drop Tray** (`File Shelf`, `Convert`, `Compress`).
- Supports switching between **Apple OLED**, **Liquid Glass**, and **Titanium** finishes — and you can even preview/switch to the Half-Bowl layout in Settings.

### Shared Core Features (23 Built-In Tools)

- **Media & Audio:** Automatic Windows GSMTC + per-app audio detection (Spotify, YouTube Music, YouTube, Media Player), spinning vinyl record, seek/playback controls, and real-time beat reaction.
- **System & Device Info:** Live clock, keyless weather via [Open-Meteo](https://open-meteo.com/), battery/charging status, CPU/GPU/RAM/network telemetry, and hardware HUD (Volume, Brightness, Mute, Caps Lock, Bluetooth battery).
- **5-Pillar Command Center (`Ctrl+K`):** `Now`, `Focus` (Pomodoro + breathing + Streak 3x5 achievements + 3-level Focus Guard), `Desk` (Sticky notes, To-do, Calendar, Eye/Water/Prayer reminders, Quick Mirror, AI local token counter), `Files` (File Shelf, local image/PDF Convert & ZIP Compress, live Downloads tracker), and `System` (Clipboard history, Notifications, App Launcher, Settings).
- **100% Offline Voice Dictation (`Ctrl+Alt+D`):** Local speech-to-text (English & Indonesian) powered by Sherpa-ONNX with privacy-tagged clipboard paste.
- **Bilingual UI:** Switch cleanly between **English** and **Indonesian** in Settings.
- **Low Resource Footprint:** Built with Rust + Tauri 2 + WebView2 low-memory targeting (`~65 MB` typical idle footprint; `< 0.1%` idle CPU).

---

## Guide for AI Coding Agents

> This section is structured so external AI coding agents (Claude Code, Codex, Cursor, Antigravity, Copilot, OpenCode, etc.) can understand, navigate, test, and modify this repository safely without scanning every file.

### 1. Project Identity & Runtime Contract

```yaml
app_name: "MacBook Notch"
edition: "macbook-notch"
default_layout: "macbook-notch"
tauri_identifier: "com.glassisland.macbook-notch"
main_binary: "macbook-notch.exe"
target_os: "Windows 10/11 x64 (WebView2)"
frontend: "Vanilla TypeScript + Vite 7 (no React/Vue/framework)"
backend: "Rust (Tauri 2) + Win32/WinRT APIs + glass_sensors sub-crate"
ipc_contract: "CONTRACT.md (docs) + src/contract.ts (TS types) + src-tauri/src/commands.rs (Rust)"
```

### 2. Repository File Map

| Path | Role & Key Responsibilities |
|---|---|
| `edition.json` | Single build-time switch (`"drop-panels"` or `"macbook-notch"`). Read by `vite.config.ts` and `src-tauri/build.rs`. |
| `CONTRACT.md` | Authoritative IPC command, event, and settings schema shared between frontend and Rust backend. |
| `src/main.ts` | Primary UI bootstrap, view state machine (`idle` / `hover` / `detail` / `settings`), Live Wings & Bloom status orchestration, event listeners. |
| `src/contract.ts` | TypeScript interfaces matching `CONTRACT.md` and Rust serde structs. |
| `src/appearance.ts` | Appearance resolver: layout (`bowl` vs `macbook-notch`), finishes (`liquid-glass`, `apple-notch`, `titanium`), density, notch center indicator (`notchIdleIndicator`), bloom signal priority. |
| `src/notch.ts`, `src/notch.css` | MacBook Notch live center indicator renderer (Clock / Clock+Weather / Weather / CPU+RAM / Notifications / Clean) and dynamic Live Wings width sizing. |
| `src/shape.ts` | Parametric geometry & SVG paths for the half-bowl, parallel progress arc (`bowlArcGeometry`), and Apple notch concave-ear contour. |
| `src/panel.ts` | 5-Pillar Detail view rendering, `Ctrl+K` quick command palette, File Shelf/Downloads/Notes/Streak views. |
| `src/settings.ts` | Settings UI (Behavior, Appearance, Menu, Launcher, Media, Streak & Focus Guard, Weather/Reminders, Voice Dictation). |
| `src/backend.ts` | Tauri IPC client wrapper with automatic fallback to `src/mock.ts` when running in a plain browser. |
| `src/mock.ts` | Deterministic mock backend for `npm run dev` browser preview and Playwright headless QA (`?scenario=...`). |
| `src/i18n/{en,id}.ts` | Complete English and Indonesian UI dictionaries. |
| `src/v9.css`, `src/v18.css`, `src/v19.css` | Layered styles for idle bloom line, Liquid Glass/OLED/Titanium finishes, and MacBook Notch Live Wings / HUD / Drop Tray. |
| `src-tauri/tauri.conf.json` | Tauri bundle metadata (`productName`, `mainBinaryName`, `identifier`, window transparency, NSIS bundling). |
| `src-tauri/build.rs` | Reads `edition.json` -> injects compile-time `GI_DEFAULT_LAYOUT` env var and Tauri capability permissions. |
| `src-tauri/src/main.rs` | App startup, WebView2 flags (`--disable-gpu` low-RAM mode), single-instance guard, tray & background loops. |
| `src-tauri/src/commands.rs` | All `#[tauri::command]` handlers exposed to the frontend. |
| `src-tauri/src/settings.rs` | Persistent JSON settings (`%APPDATA%/com.glassisland.macbook-notch/settings.json`) and edition-aware defaults. |
| `src-tauri/src/region.rs` | Win32 GDI `SetWindowRgn` exact hit-test & click-through masking (8 px idle bar, concave notch contour, envelope batching during animations). |
| `src-tauri/src/beat_loop.rs` & `beat_overlay.rs` | WASAPI loopback audio capture + lightweight Win32 layered window rendering the live beat-reactive bloom line. |
| `src-tauri/src/drop_target.rs` & `file_tools.rs` | Native OLE `IDropTarget` registration on WebView2 child HWNDs + local image/PDF conversion & ZIP compression. |
| `src-tauri/src/voice/` | Offline Sherpa-ONNX Zipformer dictation engine + privacy-tagged clipboard `Ctrl+V` text injection (`input.rs`). |
| `src-tauri/src/guard_hosts.rs` & `guard_watch.rs` | 3-level Focus Guard (`warn` / `force_close` / `lock`), elevated hosts helper (`glass-island-guard.exe`), 10-minute cooldown protection. |
| `src-tauri/sensors/` | Standalone Rust crate for CPU/GPU/RAM/battery/network metrics and optional local AI CLI token log reader. |
| `qa/` | Unit tests (`node --test`) and Playwright headless visual/geometry/contrast audits (`verify-v18.mjs`, `verify-v19.mjs`, `ui-v7/`). |

### 3. Essential Commands (Copy-Paste Ready)

```bash
# Install JS dependencies
npm ci

# 1) Fast browser preview using mock backend (no Rust compile required)
npm run dev
# Open http://127.0.0.1:1420/?scenario=hover-music
# Other scenarios: idle, hover, hover-dense, detail-device, settings, notch-wings, notch-hud

# 2) Run all automated verification gates
npm run test:unit                  # Fast Node unit tests (UI logic, i18n, geometry, status)
npm run test:rust                  # Cargo tests (app + glass_sensors crate)
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings

# 3) Headless Chromium visual & geometry audits (one-time browser install)
npx playwright-core install chromium
npm run test:ui                    # Builds web bundle + runs all Playwright suites
node qa/ui-v18/verify-v18.mjs      # Half-bowl geometry, vinyl concentricity, overlap & contrast check
node qa/ui-v19/verify-v19.mjs      # 5 visual gates for MacBook Notch & V19 features

# 4) Native Windows desktop development & NSIS installer build
npm run tauri dev
npm run tauri build -- --bundles nsis   # Output: src-tauri/target/release/bundle/nsis/
```

Optional environment overrides:
- `VITE_EDITION=drop-panels|macbook-notch` and `GI_DEFAULT_LAYOUT=bowl|macbook-notch` — override `edition.json` at build time.
- `GI_CHROME=<path-to-chrome.exe>` — point Playwright QA scripts to an existing Chrome/Chromium binary.

### 4. Architectural Invariants (Do Not Break)

1. **Zero Continuous CSS Filter Animations at Idle:** Never run infinite CSS animations on `filter: blur(...)` or `drop-shadow(...)` elements during idle — it spikes WebView2 GPU/CPU usage.
2. **Batch `SetWindowRgn` During Transitions:** Do not call Win32 `SetWindowRgn` every animation frame; expand to a bounding envelope during transitions and tighten once settled (verified by `qa/ui-v7/region-churn.mjs`).
3. **Keep Sharp Overlays Above `backdrop-filter`:** Progress arcs and scale ticks (`.bowl-arc-overlay`) must stay above `.island-surface` so Liquid Glass blur never softens vector strokes.
4. **Keep `CONTRACT.md`, `src/contract.ts`, and Rust Serde Structs Synchronized:** Any new setting field must be added to Rust `src-tauri/src/settings.rs` first so `serde` never drops unknown fields on save.
5. **Respect `hide_on_fullscreen` Consistently:** Windows `SHQueryUserNotificationState()` can report `QUNS_BUSY` even when desktop widgets remain visible; overlay visibility gates must check `hide_on_fullscreen` identically to the main window.
6. **Windows 11 Notepad-Safe Text Injection:** Offline dictation uses privacy-tagged clipboard paste + `Ctrl+V` (`src-tauri/src/voice/input.rs`) rather than `SendInput(KEYEVENTF_UNICODE)` to avoid `VK_PACKET` character repetition in WinUI 3 RichEdit controls.

---

## Privacy & Local-First Design

- **Zero Telemetry & Zero Cloud Accounts:** All notes, clipboard history, streak data, settings, and file shelf references remain strictly local on your machine (`%APPDATA%/com.glassisland.macbook-notch/`).
- **No Bundled Keys or User Data:** This public repository contains only source code, synthetic test fixtures, and mock screenshots.
- **Keyless Weather:** Weather uses [Open-Meteo](https://open-meteo.com/) directly without API keys.
- **Optional Local Voice Model:** Offline dictation downloads the open-source Sherpa-ONNX speech model only if you enable voice dictation.
- **Transparent Focus Guard:** Website blocking writes clearly delimited `# >>> Glass Island Guard >>>` entries to `C:\Windows\System32\drivers\etc\hosts` via a one-time UAC-approved Scheduled Task helper (`glass-island-guard.exe`, preserved for upgrade compatibility) with a 10-minute cooldown before weakening rules.

## System Requirements

- **Users (Prebuilt Installer):** Windows 10 or Windows 11 (x64) with Microsoft Edge WebView2 Runtime (pre-installed on Windows 11).
- **Building from Source:** [Rust](https://rustup.rs/) (MSVC toolchain), Visual Studio Build Tools (*Desktop development with C++*), and Node.js 20.19+ or 22.12+.

## License

[MIT](LICENSE)
