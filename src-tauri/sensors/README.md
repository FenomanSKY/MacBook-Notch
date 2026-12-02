<!-- [Diubah oleh Gemini - 2026-11-29] Dokumentasi crate glass_sensors (kontrak v1 + v2 + v4: network & notify). -->
# `glass_sensors`

Crate sensor Windows native untuk **Glass Island** (`../../CONTRACT.md` v1 + v2 + Token v2 + v4).
Sensor dapat dipanggil dari thread worker. Inisialisasi COM dikelola per thread lewat `src/com.rs`. Permintaan izin notifikasi pertama dapat memerlukan thread UI. Tidak pernah membaca `auth.json` atau berkas kredensial apa pun.

## API Publik

Re-export di root crate (`glass_sensors::*`):
- `pub type Result<T> = std::result::Result<T, String>;`
- `AudioSession`, `MediaAction`, `MediaState`, `SourceKind`, `NetworkMonitor`, `NetworkStats`, `NotificationItem`, `NotificationWatcher`, `Price`, `TokenConfig`, `TokenReport`, `TokenTracker`

### 1. `glass_sensors::media` (Windows GSMTC)

- `pub fn current() -> Result<Option<MediaState>>`
  Membaca sesi media terbaik saat ini (prioritas sesi `playing`, lalu current session GSMTC), lengkap dengan cache thumbnail + warna aksen dominan (`#RRGGBB`) per `(sourceAppId, title)`.
- `pub fn control(action: MediaAction) -> Result<()>`
  Mengirim perintah kontrol ke sesi aktif:
  - `MediaAction::PlayPause` (`"play_pause"`)
  - `MediaAction::Next` (`"next"`)
  - `MediaAction::Prev` (`"prev"`)
  - `MediaAction::ShuffleToggle` (`"shuffle_toggle"`) — toggle `IsShuffleActive` via `TryChangeShuffleActiveAsync` (v2)
  - `MediaAction::RepeatCycle` (`"repeat_cycle"`) — siklus `none → list → track → none` via `TryChangeAutoRepeatModeAsync` (v2)
- `pub fn seek(position_ms: u64) -> Result<()>` *(v2)*
  Menggeser posisi pemutaran via `TryChangePlaybackPositionAsync` (konversi ms → satuan 100 ns, offset relatif terhadap `TimelineProperties.StartTime`).
- `pub fn classify(source_app_id: &str, window_titles: &[String], title: &str) -> SourceKind`
  Klasifikasi sumber (`spotify`, `youtube_music`, `youtube`, `media_player`, `browser`, `other`).
- `MediaState` (`#[serde(rename_all = "camelCase")]`):
  - v1: `source_app_id`, `source_kind`, `source_name`, `title`, `artist`, `album`, `thumbnail`, `status`, `position_ms`, `duration_ms`, `updated_at`, `can_prev`, `can_next`, `can_play_pause`, `accent_color`
  - v2: `shuffle: Option<bool>`, `repeat: Option<String>` (`"none" | "track" | "list"`), `can_seek: bool`, `can_shuffle: bool`, `can_repeat: bool`

### 2. `glass_sensors::audio` (Windows WASAPI)

- `pub fn sessions() -> Result<Vec<AudioSession>>`
  Mengembalikan semua sesi audio di perangkat render default (`eRender`/`eMultimedia`), digabung per PID (mengutamakan sesi aktif / puncak tertinggi), melewati PID 0 yang diam, diurutkan dari `peak` tertinggi.
- `pub fn set_volume(pid: u32, volume: f32, muted: bool) -> Result<()>` *(v2)*
  Mengatur `ISimpleAudioVolume::SetMasterVolume` (di-clamp aman ke `0.0..=1.0`, termasuk guard `NaN`) dan `SetMute` pada seluruh sesi audio milik `pid`.
- `AudioSession` (`#[serde(rename_all = "camelCase")]`):
  - v1: `pid`, `process_name`, `display_name`, `peak`, `active`, `is_media_source`, `icon` (PNG 32px base64, di-cache per path exe)
  - v2: `volume: f32` (`0.0..=1.0`), `muted: bool`

### 3. `glass_sensors::tokens` (Log Lokal Claude Code & Codex — Token v2)

- `TokenTracker::new() -> Self`
- `TokenTracker::refresh(&mut self, cfg: &TokenConfig) -> Result<TokenReport>`
  Pemindaian inkremental (menyimpan offset per berkas `.jsonl`, reset otomatis saat ganti tanggal lokal, deduplikasi streaming Claude per `message.id`/`requestId`, deduplikasi event berurutan Codex + kanonikalisasi path untuk junction Orca).
- Formula **Token v2**:
  - `claude.total = input + output + cache_write` (**tanpa** `cache_read`; `cache_read` tetap dilaporkan dan tetap dihitung dalam `est_cost_usd`). `by_model[i].total` memakai formula yang sama.
  - `codex.total = (input - cached_input) + output` (saturasi aman bila `cached_input > input`; `cached_input` tetap dilaporkan dan tetap dihitung dalam `est_cost_usd`).
  - `burn_per_hour = round((claude.total + codex.total) / jumlah_jam_aktif_lokal_hari_ini)` — rata-rata per jam lokal (`0..23`) yang memiliki aktivitas token hari ini.
  - `projected_end_of_day = total_today + round(burn_per_hour * jam_tersisa_hari_ini)`.
- Struct publik (`#[serde(rename_all = "camelCase")]`): `Price`, `TokenConfig`, `ModelUsage`, `ClaudeUsage`, `CodexLimits`, `CodexUsage`, `TokenReport`.

### 4. `glass_sensors::network` (IP Helper + WLAN API — v4)

- `NetworkMonitor::new() -> Self` (`Send`)
- `NetworkMonitor::sample(&mut self) -> Result<NetworkStats>`
  - Konstruktor mengambil sampel awal. Satu thread per monitor memperbarui counter setelah jeda 500 ms dan berhenti saat monitor dilepas. Thread menemukan antarmuka fisik lewat `GetIfTable2Ex(MibIfTableNormalWithoutStatistics)` (cache 30 detik, 3 detik jika kosong) dan membaca `InOctets` serta `OutOctets` lewat `GetIfEntry2`.
  - Menyaring hanya antarmuka fisik aktif (`IfOperStatusUp`, `MediaConnectStateConnected`, `HardwareInterface`, `ConnectorPresent`, bukan `FilterInterface`, bukan loopback/tunnel, dan mengabaikan adapter virtual seperti Hyper-V, WSL `vEthernet`, Tailscale, WireGuard, OpenVPN, VirtualBox, VMware, Wintun, dll.).
  - Panggilan pertama mengembalikan laju nol. Untuk sampel baru, `sample()` menjumlahkan delta counter per LUID lalu membaginya dengan selang waktu monoton antarpengukuran. Adapter baru menyumbang nol pada interval pertama. Penurunan counter menyumbang nol untuk arah itu. Dua panggilan yang membaca pengukuran yang sama mengembalikan angka dan timestamp yang sama.
  - Jika antarmuka utama berjenis `"wifi"`, membaca `ssid` dan `signal_pct` (`0..=100`) melalui `WlanOpenHandle` + `WlanQueryInterface(wlan_intf_opcode_current_connection)` untuk GUID antarmuka tersebut, di-cache 10 dtk per GUID adapter (langsung diperbarui bila GUID berubah atau sempat offline).
  - **Catatan izin lokasi Windows 11:** Bila pengaturan privasi *Settings → Privacy & security → Location* dimatikan, Windows dapat menolak `WlanQueryInterface(wlan_intf_opcode_current_connection)` dengan `ERROR_ACCESS_DENIED`. Dalam kondisi itu `sample()` **tetap berhasil** (`Ok`), mencoba fallback `wlan_intf_opcode_rssi` untuk `signal_pct`, dan mengembalikan `ssid: None` (serta `signal_pct: None` bila RSSI juga ditolak).
- `NetworkStats` (`#[serde(rename_all = "camelCase")]`):
  `down_bps: u64`, `up_bps: u64`, `online: bool`, `kind: Option<String>` (`"wifi" | "ethernet" | "cellular" | "other"`), `ssid: Option<String>`, `signal_pct: Option<u8>`, `now: u64`.

### 5. `glass_sensors::notify` (WinRT `UserNotificationListener` — v4)

- `pub fn access() -> Result<String>`
  Memeriksa ketersediaan `Windows.UI.Notifications.Management.UserNotificationListener` dan status aksesnya. Bila masih `"unspecified"`, memanggil `RequestAccessAsync`. Mengembalikan `"allowed" | "denied" | "unspecified" | "unsupported"`.
- `NotificationWatcher::new() -> Self` (`Send`)
- `NotificationWatcher::poll(&mut self) -> Result<Vec<NotificationItem>>`
  - Panggilan pertama hanya mencatat seluruh ID notifikasi Toast yang sudah ada (backlog) dan mengembalikan `Ok(vec![])`.
  - Panggilan berikutnya mengembalikan hanya notifikasi Toast baru sejak panggilan terakhir (diurutkan kronologis menurut `(time, id)`), dengan ekstraksi `title` + `body` dari binding `KnownNotificationBindings::ToastGeneric`, nama aplikasi dari `AppInfo.DisplayInfo.DisplayName`, serta ikon aplikasi PNG kecil (≤ 32×32 px, data URL base64, di-cache per aplikasi) dari `AppInfo.DisplayInfo.GetLogo`.
- `NotificationItem` (`#[serde(rename_all = "camelCase")]`):
  `id: String`, `app_name: String`, `app_icon: Option<String>`, `title: String`, `body: String`, `time: u64`.
- **Bukti pada Windows build 26300.** Pengujian Gemini sebelumnya mencatat `allowed` dan penerimaan toast Windows PowerShell (ID 21499 dan 21503). Verifikasi lanjutan pada sesi sandbox memeriksa identitas dari dalam `dump.exe` sendiri. `GetCurrentPackageFullName` mengembalikan 15700 (`APPMODEL_ERROR_NO_PACKAGE`). Tipe WinRT tersedia dan `Current()` berhasil, tetapi `GetAccessStatus()` mengembalikan `E_INVALIDARG` (0x80070057). Windows juga menolak pengiriman toast lokal dengan `E_ACCESSDENIED` (0x80070005). Sesi ini hanya memverifikasi jalur `unsupported`.
- Pada kegagalan `E_INVALIDARG` dari pemeriksaan status, crate memeriksa identitas proses. Jika Windows memastikan proses unpackaged, `access()` mengembalikan `Ok("unsupported")`. Watcher menyimpan hasil tersebut dan panggilan berikutnya langsung mengembalikan daftar kosong. Penolakan izin oleh listener sendiri menghasilkan `denied`. Jika status masih `unspecified`, panggil `access()` dari thread UI untuk meminta izin. Pada STA, baca lagi status setelah pengguna menjawab dialog.
- Untuk distribusi yang memerlukan akses lintas mesin, jalur terdokumentasi memakai identitas paket dan kapabilitas `userNotificationListener` di manifest. Untuk host Win32 yang dipasang terpisah, opsi integrasinya adalah paket identitas MSIX dengan lokasi eksternal. [Dokumentasi listener Microsoft](https://learn.microsoft.com/en-us/windows/apps/develop/notifications/app-notifications/notification-listener)

## Versi `windows-rs` & Fitur

- **`windows = "0.62"`** (terkunci di `Cargo.lock`: `0.62.2`, hanya pada target `cfg(windows)`).
- Fitur yang diaktifkan di `Cargo.toml`:
  - `ApplicationModel` — `AppInfo`, `AppDisplayInfo::GetLogo` (v4)
  - `Foundation`, `Foundation_Collections`, `Foundation_Metadata` — `IReference<T>`, `Size`, koleksi WinRT, `ApiInformation`
  - `Media`, `Media_Control` — GSMTC (`GlobalSystemMediaTransportControlsSession*`, `MediaPlaybackAutoRepeatMode`)
  - `Storage_Streams` — `IRandomAccessStreamReference`, `RandomAccessStreamReference`, `DataReader` (sampul album & logo notifikasi)
  - `UI_Notifications`, `UI_Notifications_Management` — `UserNotificationListener`, `UserNotification`, `KnownNotificationBindings`, `NotificationKinds` (v4)
  - `Win32_Foundation` — `CloseHandle`, `HANDLE`, `HWND`, `LPARAM`, error/HRESULT
  - `Win32_Graphics_Gdi` — konversi `HICON` ke bitmap RGBA 32×32
  - `Win32_Media_Audio`, `Win32_Media_Audio_Endpoints` — WASAPI (`IMMDeviceEnumerator`, `IAudioSessionManager2`, `IAudioSessionControl2`, `ISimpleAudioVolume`, `IAudioMeterInformation`)
  - `Win32_NetworkManagement_IpHelper`, `Win32_NetworkManagement_Ndis` — `GetIfTable2Ex`, `GetIfEntry2`, `FreeMibTable`, `GetBestInterface`, `MIB_IF_ROW2` (v4)
  - `Win32_NetworkManagement_WiFi` — `WlanOpenHandle`, `WlanCloseHandle`, `WlanQueryInterface`, `WlanFreeMemory` (v4)
  - `Win32_Storage_FileSystem` — `GetFileVersionInfoW`/`VerQueryValueW` (`FileDescription`)
  - `Win32_Storage_Packaging_Appx` — pemeriksaan identitas proses melalui `GetCurrentPackageFullName` (v4)
  - `Win32_System_Com`, `Win32_System_Com_StructuredStorage` — `CoInitializeEx`, `CoCreateInstance`, `CoTaskMemFree`
  - `Win32_System_Threading` — `OpenProcess`, `QueryFullProcessImageNameW`
  - `Win32_System_Variant` — dukungan tipe COM
  - `Win32_UI_Shell`, `Win32_UI_WindowsAndMessaging` — `SHGetFileInfoW`/`ExtractIconExW`, `EnumWindows`
- Dependensi non-Windows utama: `serde 1`, `serde_json 1`, `chrono 0.4`, `base64 0.22`, `memchr 2`, `image 0.25` (`png`, `jpeg`).

## Perintah Verifikasi & Contoh `dump`

```powershell
# Di dalam src-tauri/sensors
cargo build
cargo test
cargo clippy --all-targets -- -D warnings

# Dump data nyata Windows (JSON lengkap + pantau notifikasi baru 10 detik + timing ke stderr)
cargo run --example dump

# Dump ringkas tanpa payload base64 thumbnail/ikon
cargo run --example dump -- --no-base64

# Opsi CLI tambahan:
# cargo run --example dump -- --no-base64 --watch-secs 5
# cargo run --example dump -- --no-base64 --action shuffle_toggle
# cargo run --example dump -- --no-base64 --action repeat_cycle
# cargo run --example dump -- --no-base64 --seek 30000
# cargo run --example dump -- --no-base64 --set-volume <pid> 0.75 false
```

## Hasil Uji & Waktu Eksekusi (2026-11-29)

Toolchain: `rustc 1.100.1` / `cargo 1.100.1` (Windows 11 build 26300, MSVC Build Tools).

| Pemeriksaan | Hasil |
|---|---|
| `cargo build` | Lulus |
| `cargo test` | **39 passed, 0 failed** (4 audio, 17 media, 7 network, 8 notify, 3 tokens) |
| `cargo clippy --all-targets -- -D warnings` | Lulus (0 warning) |
| Contoh `dump --no-base64`, jendela 10 detik | Wi-Fi aktif, 946363 B/s unduh dan 36943 B/s unggah. SSID dan sinyal bernilai `null` di sesi ini. Identitas proses `unpackaged` (15700), akses `unsupported`, nol notifikasi baru. |

### Waktu eksekusi

Setelah perbaikan v4, pengujian debug mencatat `sample()` pertama 0,05 ms dan rata-rata 0,12 ms untuk sembilan panggilan berikutnya. Angka ini mengukur pembacaan snapshot. Inisialisasi perangkat terjadi di konstruktor dan pembaruan berikutnya di worker. Pada jalur `unsupported`, poll pertama 2,45 ms dan poll kedua 0,00 ms pada presisi dump.

Pengukuran historis Gemini untuk sensor lain dan jalur notifikasi dengan akses tersedia

| Sensor | Debug — panggilan 1 | Debug — panggilan 2 (warm) | Release — panggilan 1 | Release — panggilan 2 (warm) |
|---|---:|---:|---:|---:|
| `media::current()` | 85 – 278 ms | 10 – 30 ms | 66 – 132 ms | 13 – 16 ms |
| `audio::sessions()` | 134 – 352 ms | 7 – 34 ms | 134 – 313 ms | 9 – 21 ms |
| `TokenTracker::refresh()` | 2377 – 3998 ms | 19 – 87 ms | 526 – 1552 ms | 24 – 38 ms |
| `notify::access()` *(v4)* | 26 – 135 ms | — | 28 – 43 ms | — |
| `NotificationWatcher::poll()` *(v4)* | 185 – 825 ms (seed) | 106 – 787 ms | 622 – 737 ms (seed) | 136 – 149 ms |

*(Catatan: `NotificationWatcher::poll()` memakai WinRT `GetNotificationsAsync` lintas-proses yang wajar memakan ~100–150 ms; jalankan di thread worker terpisah atau interval polling 1–2 dtk agar tidak menghambat UI.)*
