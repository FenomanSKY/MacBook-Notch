<!-- [Diubah oleh Gemini - 2026-12-10] Dokumentasi utama MacBook Notch v2.0.0 (Pure Native Rust + Anti-Porn 18+ Global & ID + Launcher Berikon + Windows Pro Suite Lengkap) -->
# MacBook Notch v2 (Pure Native Rust)

Interactive macOS-inspired Dynamic Island & Desktop Productivity Suite for Windows 10/11 — engineered in **100% Pure Native Rust** using **Direct3D 11 + Direct2D 1 + DirectWrite + DirectComposition + `DwmFlush` VSync**.

**Zero WebView2 · Zero Electron · Zero Node.js runtime · ~1.3 MB release binary · 0 active network sockets at idle · MIT License.**

---

## Key Features

### 1. Native Notch & Nook Shell (`notch_core` + `notch_render` + `notch_app`)
- **Click-Through Presisi (`SetWindowRgn` + `HTTRANSPARENT`):** Area di luar kontur kapsul 100% klik-tembus ke aplikasi di belakangnya pada seluruh DPI (100%–150%+).
- **5 Bentuk Notch:** *Floating* (default OLED pill), *Attached* (kuping cekung 4-busur), *Garis Bloom* (mode 1-klik `Ctrl+Shift+H`), *Notch Ganda*, dan *Ramping*.
- **3 Material & 4 Bahasa:** *Apple OLED*, *Liquid Glass*, *Titanium* (Dark & Light) dengan dukungan `id`, `en`, `ms`, dan `ar` (RTL).
- **Drag-Aside 3 Detik:** Tarik kapsul bebas ke mana saja tanpa membuka menu; kembali mulus berpegas setelah jeda 3 detik.
- **Command Palette (`Ctrl+K`)** & **Settings 7-Tab** native dengan saklar iOS dan pratinjau langsung.

### 2. Fitur Unggulan Fokus & Produktivitas (Unik MacBook Notch)
- **Focus Guard 3-Tingkat + Anti-Porn 18+ (Global & Indonesia):**
  - 3 tingkat ketat: **Peringatan** · **Tutup Tab** (UIA + `Ctrl+W` aman) · **Kunci Browser 45 Detik**.
  - **640+ domain situs dewasa Global & Indonesia** (JAV, Hentai, streaming 18+ lokal & internasional) + **60+ kata kunci** terkurasi + saklar khusus **Anti-Porn 18+** (mematikan wajib jeda 10 menit).
  - **Pengelola Daftar Situs Terblokir langsung di Pengaturan (`Fokus & Guard`):** lihat, cari, filter (*Kustom Saya* / *Anti-Porn 18+* / *Semua*), gulir halaman, tambah domain ketik langsung, dan hapus domain kustom (dengan cooldown 10 menit).
  - Helper elevated terpisah **`macbook-notch-guard.exe`** untuk sinkronisasi Windows `hosts` & Scheduled Task (UAC 1×).
- **Anti-PMO Streak 3×5 + Tanaman Tumbuh:** Check-in harian, 15 lencana pencapaian, kutipan terkurasi harian (tanpa teks Arab), dan latihan napas 4-4-4-4.
- **Screen Time Harian Lokal:** Melacak aplikasi & situs aktif harian, otomatis mengecualikan idle (>120 dtk) dan menyaring situs terblokir.
- **Token AI (Claude Code + Codex):** Pemantau log lokal harian lengkap dengan estimasi biaya USD dan % limit Codex.
- **Drop Tray 3-Zona Otomatis + Unduhan Live:** Drag-and-drop berkas (`WM_DROPFILES`) otomatis membuka Rak File bahkan saat Notch dalam mode bar tipis / garis bloom, kompres ZIP lokal (`tar.exe`), konversi JPG→PDF 1.4 / kompres JPG, serta pemantau unduhan browser aktif.
- **Auto-Close Mulus Saat Mouse Menjauh:** Panel terbuka menutup otomatis begitu kursor meninggalkan area Notch (kecuali saat disematkan/pin, mengetik input inline, atau peringatan Focus Guard aktif).
- **Catatan Mini, To-Do, `.ics` Lokal, & Sticky Note Melayang:** Input langsung + parser kalender `.ics` RFC 5545 lokal + Sticky Note yang bisa ditarik dan tersimpan posisinya.
- **Sembunyikan Banner Notifikasi Windows:** `ShowBanner=0` rekursif per AUMID di `HKCU` dengan jurnal pemulihan otomatis saat dimatikan/keluar.
- **Audio Fokus Prosedural & Ibadah:** 4 suara fokus offline (Hujan, Brown, Pink, Ombak), 7 nada chime prosedural, pemutar adzan lokal, 5 waktu Salat Kemenag astronomi 100% offline, Hidrasi, dan Mata 20-20-20.

### 3. Utilitas Interaktif & Suite Desktop ala macOS
- **Sampul Album GSMTC Nyata + WASAPI Mixer + Floating Lyrics (LRCLIB opt-in).**
- **Screen Snip Wilayah + WinRT OCR Lokal:** Overlay layar penuh interaktif — tarik area untuk memotong tangkapan layar ke `Pictures\Screenshots` sekaligus ekstrak teks otomatis ke clipboard.
- **Color Picker Loupe 9×9:** Overlay lup piksel 9×9 mengikuti kursor dengan nilai `#RRGGBB`, `RGB`, dan `HSL` 1-klik salin.
- **Memo Suara Offline (`.WAV`)** via WinMM `waveInOpen` langsung tersimpan di `Documents\MacBookNotch-Memos`.
- **Transfer File HP ↔ PC (LAN QR Code):** Server HTTP Rust lokal (`8731–8740`) dengan token acak `/u/<token>`, CSP ketat, encoder QR ISO/IEC 18004 pure Rust, dan 0 eksekusi otomatis.
- **Keuangan Lokal Offline + Kurs Frankfurter** & **Asisten AI BYOK (Gemini 4-Mode: Tanya / Ringkas / Rapikan / Terjemah, API Key terenkripsi Windows DPAPI)**.
- **Launcher Aplikasi Berikon Windows Asli + Pengaturan Pin:** Menyaring pintasan sistem tak perlu (*Administrative Tools*, *Uninstall*, *Help*), menampilkan ikon asli Windows (`SHGetFileInfoW`) di Notch Launcher & Launchpad, plus sub-tab **Atur Launcher** di Pengaturan untuk memilih dan menyematkan aplikasi favorit.
- **Bottom Dock Pro ala macOS:** Ikon aplikasi Windows asli, **Live Window Hover Preview (`DwmRegisterThumbnail`)**, **Menu Klik-Kanan Native** (*Fokus / Sematkan / Minimalkan / Tutup*), **Popup Stack Interaktif** untuk **Downloads Terbaru** & **Recycle Bin** (`SHQueryRecycleBinW` + *Kosongkan*), **3 Material Dock** (*Liquid Glass* / *Apple OLED* / *Datar*), deteksi **Lencana Profil Browser** (hanya membaca nama profil), pemulihan `TaskbarCreated`, dan sembunyikan/pulihkan Taskbar Windows aman.
- **Desktop Top Menu Bar + Control Center Flyout:** Menampilkan menu bar asli aplikasi aktif (`GetMenu`), Z-order bersih tanpa menabrak Notch, serta **Control Center Flyout** dengan slider interaktif **Volume (WASAPI)** & **Kecerahan (WMI)**, **Wi-Fi / Bluetooth / Night Light / Mode Senyap**, **Proyeksi Multi-Layar (`DisplaySwitch`: PC Saja / Duplikat / Perluas / Layar 2)**, dan **Menu Daya** (*Kunci / Tidur / Restart / Launchpad*).
- **Multi-Widget Desktop Suite (10 Jenis, Hingga 6 Widget Sekaligus):** *Jam & Cuaca*, *Jadwal Salat*, *Pemutar Musik*, *Target Air*, *Daftar Tugas*, *Streak & Guard*, *Sistem & AI*, *Agenda & Libur*, *Catatan Cepat*, dan *Galeri Foto* (WinRT `BitmapDecoder`) — tiap widget bisa ditarik bebas (snap 16 DIP) dan diubah ukuran **S / M / L**, lengkap dengan **Ekspor / Impor Tata Letak Pro (`.json`)**.
- **Studio Wallpaper Prosedural** (4 preset, opsi *Film Grain*, & rotasi otomatis), **Caps Lock HUD**, **Fullscreen Launchpad**, **Standby Mode OLED**, **Teleprompter Kamera**, dan **Autostart Windows (`HKCU\Run`)**.

---

## Arsitektur Workspace

| Crate / Biner | Tanggung Jawab |
|---|---|
| `crates/notch_core` | Domain murni (100% unit-testable, 0 Win32 GUI): physics, layout, Focus Guard, Screen Time, Streak, Prayer Kemenag, Notes, Finance, `.ics`, QR ISO 18004, Prompter, Dock, Settings, i18n |
| `crates/notch_sensors` | Sensor & worker Windows native (`windows 0.62`): GSMTC + artwork, WASAPI, Privacy, AI Tokens, Focus Guard UIA watcher, WinHTTP opt-in, LAN Transfer, WinRT OCR, Voice Memo WAV, `HICON` extractor, Banner Suppressor, Autostart |
| `crates/notch_render` | Engine D3D11 + Direct2D 1 + DirectWrite + DirectComposition + `DwmFlush` VSync + Headless WARP Visual QA (78 PNG di DPI 100% & 150%) |
| `crates/notch_app` | Aplikasi multi-window Win32 (`macbook-notch.exe`) + helper hosts (`macbook-notch-guard.exe`) + `build.rs` ikon `.ico` & `VERSIONINFO` |

---

## Build, Test & Packaging

Jalankan dari *x64 Native Tools Command Prompt for VS 2022* (atau setelah memanggil `vcvars64.bat`):

```powershell
# Unit test penuh (core, sensors, 78-PNG WARP QA, Win32 click-through)
cargo test --workspace

# Audit clippy ketat (0 warnings)
cargo clippy --workspace --all-targets -- -D warnings

# Render 78 snapshot visual QA (100% & 150% DPI)
cargo run --bin macbook-notch -- --render-snapshots qa/snapshots

# Build rilis ramping + paket portable ZIP & SHA-256
cargo build --release --workspace
powershell -ExecutionPolicy Bypass -File tools/package_release.ps1
```

## Privasi & Keamanan
- **Offline-first:** Cuaca (Open-Meteo), Lirik (LRCLIB), Kurs (Frankfurter), LAN Transfer, dan AI BYOK (Gemini) semuanya **opt-in** — aplikasi membuka **0 soket jaringan saat idle**.
- **0 Telemetri:** Crash log & konfigurasi hanya ditulis lokal di `%LOCALAPPDATA%\MacBookNotch`.
- **Kunci API Terenkripsi:** API Key Gemini disimpan terenkripsi menggunakan **Windows DPAPI (`CryptProtectData`)**.

## Lisensi
[MIT License](LICENSE)
