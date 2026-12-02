# Glass Island — CONTRACT (v1, 2026-11-28, [Claude])

Satu-satunya sumber kebenaran untuk data antara backend Rust dan UI. Tipe TypeScript-nya: `src/contract.ts`.
Tipe Rust (`serde`, `#[serde(rename_all = "camelCase")]`) harus menghasilkan JSON persis seperti di bawah.
Semua waktu = epoch **milidetik** (number) kecuali disebut lain. Nilai tak tersedia = `null` (bukan 0).

## Event backend → UI (`app.emit(name, payload)`)

| Event | Kapan | Payload |
|---|---|---|
| `media://update` | saat berubah + tiap 1 dtk saat `playing` | `MediaState \| null` (null = tidak ada sesi media) |
| `audio://sessions` | tiap 250 ms bila ada sesi aktif, tiap 2 dtk bila sepi | `AudioSession[]` |
| `system://stats` | tiap 1 dtk | `SystemStats` |
| `weather://update` | saat mulai + tiap 15 menit + saat lokasi diubah | `Weather \| null` |
| `tokens://update` | saat mulai + tiap 60 dtk (hanya bila `settings.tokens.enabled`) | `TokenReport \| null` |
| `settings://changed` | setelah `set_settings` berhasil | `Settings` |
| `island://open-settings` | tray → Pengaturan (v1.1; backend tampilkan pulau dulu bila disembunyikan) | `null` — UI buka panel expanded langsung di tampilan Settings |
| `island://visibility` | fullscreen app terdeteksi / berakhir, atau tray Sembunyikan | `{ "visible": boolean, "reason": "fullscreen" \| "user" \| "normal" }` |

### MediaState
```json
{
  "sourceAppId": "Spotify.exe",          // AUMID GSMTC mentah
  "sourceKind": "spotify",               // "spotify" | "youtube_music" | "youtube" | "media_player" | "browser" | "other"
  "sourceName": "Spotify",               // nama tampilan aplikasi
  "title": "…", "artist": "…", "album": "…",   // string, boleh ""
  "thumbnail": "data:image/png;base64,…",      // atau null
  "status": "playing",                   // "playing" | "paused" | "stopped"
  "positionMs": 61000, "durationMs": 215000,   // null bila tidak diketahui
  "updatedAt": 1795726018000,            // waktu positionMs diukur (UI menginterpolasi)
  "canPrev": true, "canNext": true, "canPlayPause": true,
  "accentColor": "#1DB954"               // warna dominan sampul (hex) atau null
}
```

### AudioSession
```json
{ "pid": 1234, "processName": "Discord.exe", "displayName": "Discord",
  "peak": 0.42,            // 0..1, IAudioMeterInformation
  "active": true,          // AudioSessionStateActive
  "isMediaSource": false,  // true bila proses ini = sumber MediaState saat ini
  "icon": "data:image/png;base64,…" }  // ikon exe 32px, atau null; boleh di-cache per pid
```

### SystemStats
```json
{ "cpuPct": 12.5, "ramUsedGb": 9.1, "ramTotalGb": 15.7, "ramPct": 58.0,
  "gpuPct": 7.0, "gpuName": "NVIDIA GeForce RTX 4050",   // null bila tak terbaca
  "batteryPct": 83, "charging": false, "batteryMinutesLeft": 214,   // null bila tak ada baterai / tak diketahui
  "now": 1795726018000 }
```

### Weather
```json
{ "tempC": 27.4, "apparentC": 30.1, "humidity": 78, "windKmh": 9.0,
  "code": 3,                  // WMO weather code (Open-Meteo)
  "description": "Berawan",   // bahasa Indonesia
  "isDay": true,
  "lat": -6.2, "lon": 106.8, "locationName": "Jakarta",
  "sunrise": 1795700000000, "sunset": 1795744000000,
  "hourly": [ { "t": 1795726800000, "tempC": 28.0, "code": 2 } ],   // 12 jam ke depan
  "fetchedAt": 1795726018000 }
```

### TokenReport
```json
{ "date": "2026-11-28",
  "claude": { "input": 0, "output": 0, "cacheRead": 0, "cacheWrite": 0, "total": 0,
              "estCostUsd": 0.0, "requests": 0,
              "byModel": [ { "model": "claude-opus-5-5", "total": 0, "estCostUsd": 0.0 } ] },
  "codex":  { "input": 0, "cachedInput": 0, "output": 0, "reasoning": 0, "total": 0,
              "estCostUsd": 0.0, "sessions": 0,
              "limits": { "primaryPct": 80.0, "primaryWindowMin": 300, "primaryResetsAt": 1795721042000,
                          "secondaryPct": 28.0, "secondaryWindowMin": 10080, "secondaryResetsAt": 1795900000000 } },
                          // limits = null bila tidak ada data; ambil event token_count terbaru dgn primary != null
  "burnPerHour": 0,             // token/jam, rata-rata 60 menit terakhir (claude+codex)
  "projectedEndOfDay": 0,       // total hari ini + burnPerHour * jam tersisa
  "updatedAt": 1795726018000 }
```

## Command UI → backend (`invoke(name, args)`)

| Command | Args | Hasil |
|---|---|---|
| `get_snapshot` | – | `{ media, audio, system, weather, tokens, settings }` (nilai terakhir; untuk load awal) |
| `media_control` | `{ action: "play_pause" \| "next" \| "prev" }` | `null` / error string |
| `island_shape` | `{ x, y, w, h, radius }` (px CSS relatif jendela) | `null` — backend set `SetWindowRgn` (rect + padding 16px, × scale factor) |
| `get_settings` | – | `Settings` |
| `set_settings` | `{ settings: Settings }` | `Settings` (tersimpan) |
| `open_external` | `{ url }` | `null` (hanya `https://`) |
| `quit_app` | – | – |

### Settings (disimpan JSON di `app_config_dir()/settings.json`)
```json
{ "tokens": { "enabled": true,
              "claudeDir": null, "codexDirs": [],        // null/[] = lokasi bawaan + akun Orca
              "pricing": { "claude-opus-5-5": { "input": 15, "output": 75, "cacheRead": 1.5, "cacheWrite": 18.75 },
                           "default-claude": { "input": 3, "output": 15, "cacheRead": 0.3, "cacheWrite": 3.75 },
                           "default-codex": { "input": 1.25, "output": 10, "cacheRead": 0.125, "cacheWrite": 0 } } },
                           // USD per 1 juta token; bisa diedit user
  "weather": { "mode": "auto", "lat": null, "lon": null, "city": null, "units": "metric" },
             // "auto" = geolokasi IP (ip-api/ipapi, tanpa key) sekali sehari; "manual" = lat/lon/city
  "appearance": { "acrylic": false, "theme": "auto", "idleStyle": "droplet", "scale": 1.0, "showSeconds": false },
  "behavior": { "autostart": false, "hideOnFullscreen": true, "expandOnHover": true },
  "media": { "specialSkins": true, "showGenericAudio": true } }
```

## Layout jendela

- Ukuran jendela tetap: **760 × 460 px CSS** (logical), posisi (tengahX − 380, 0) di monitor utama.
- Pulau selalu menempel di `y = 0`, center horizontal. Ukuran bentuk per state (acuan, UI boleh ±10%):
  `idle` tetesan 64×34 · `compact` 220×38 · `media` 360×64 · `expanded` 720×420.
- UI memanggil `island_shape` setiap state/ukuran berubah (dan tiap frame selama transisi, di-throttle 60 Hz).

---

# CONTRACT v2 (2026-11-29, [Claude]) — revisi desain dari user. Menambah, tidak menghapus v1.

## Tambahan field
- `MediaState`: `shuffle: boolean|null`, `repeat: "none"|"track"|"list"|null` (GSMTC `PlaybackInfo.IsShuffleActive`,
  `AutoRepeatMode`), `canSeek`, `canShuffle`, `canRepeat` (dari `PlaybackInfo.Controls`).
- `AudioSession`: `volume: number` (0..1) dan `muted: boolean` dari `ISimpleAudioVolume` sesi itu.
- `Settings.appearance.idleStyle`: `"glowline" | "droplet"` (bawaan **`"glowline"`**; nilai lama `"pill"` → baca sebagai `"glowline"`).
- `Settings.appearance.glowColor`: `null` (bawaan = otomatis ikut situasi) atau `"#RRGGBB"`.

## Tambahan command
| Command | Args | Hasil |
|---|---|---|
| `media_control` | action tambahan: `"shuffle_toggle"`, `"repeat_cycle"` (none→list→track→none) | `null` / error |
| `media_seek` | `{ positionMs }` | `null` / error (`TryChangePlaybackPositionAsync`, satuan 100 ns) |
| `set_app_volume` | `{ pid, volume, muted }` | `null` / error — set `ISimpleAudioVolume` semua sesi milik pid tsb. UI memakai pid sesi dengan `isMediaSource=true` |

Setelah perintah media/volume, backend segera emit `media://update` / `audio://sessions` terbaru (jangan tunggu interval).

## Layout v2 (menggantikan ukuran state v1)
- `idle` = **garis glow tipis** (bawaan) di tepi atas tengah: ±180×3 px garis terlihat + halo glow; area hover 220×16.
  `droplet` tetap ada sebagai pilihan.
- `hover` = **mangkuk** setengah elips menggantung dari tepi atas, ±460×150. Tanpa media: busur matahari/bulan
  (posisi sesuai jam) di tengah atas, cuaca+suhu kiri, RAM+CPU kanan, jam+baterai bawah tengah. Dengan media: busur
  diganti area musik ringkas.
- `detail` (klik) ≤ **560×340** — tanpa orbit/busur matahari.
- Ukuran jendela tetap 760×460 (region yang membatasi klik).

## Token v2
- `claude.total` = input + output + cacheWrite (**tanpa cacheRead**); `codex.total` = (input − cachedInput) + output.
  Cache tetap dilaporkan di field masing-masing. `burnPerHour` dan `projectedEndOfDay` memakai total ini.
- `projectedEndOfDay` = total + burnPerHour × jam tersisa, dengan burnPerHour = rata-rata token per jam selama jam aktif
  hari ini (jam yang punya aktivitas), bukan hanya 60 menit terakhir — supaya tidak melonjak.

---

# CONTRACT v3 (2026-11-29, [Claude]) — revisi user ke-3

- `Settings.appearance.surface`: `"glass" | "clear"` (bawaan `"glass"`; `"clear"` = gaya transparan).
- `Settings.appearance.surfaceOpacity`: number 0.1–1 (bawaan 0.85), opasitas latar pulau, diatur user (slider).
- `Settings.behavior.openMode`: `"hover" | "drag" | "both"` (bawaan `"both"`). `drag` = tarik garis glow ke bawah untuk membuka
  mangkuk/detail tanpa hover. `expandOnHover` lama dipertahankan demi kompatibilitas (UI memakai `openMode`).
- Backend: nilai bawaan + validasi (clamp opacity 0.1–1, nilai enum tak dikenal → bawaan); settings lama tanpa field ini tetap terbaca.

---

# CONTRACT v4 (2026-11-29, [Claude]) — fitur tambahan pilihan user

Fitur: (1) jaringan + animasi charging, (2) notifikasi masuk, (3) timer & Pomodoro, (4) tempat file sementara (shelf),
(5) pengingat istirahat (mata 20-20-20, minum) + jadwal sholat. Tipe TS ditambahkan ke `src/contract.ts` setelah UI v3 selesai.

## Event baru
| Event | Kapan | Payload |
|---|---|---|
| `network://stats` | tiap 1 dtk (bila `network.enabled`) | `NetworkStats` |
| `notify://new` | saat ada notifikasi Windows baru (bila `notifications.enabled` & app tidak di-mute) | `NotificationItem` |
| `shelf://changed` | setelah isi shelf berubah | `ShelfItem[]` |

```json
NetworkStats = { "downBps": 125000, "upBps": 8000, "online": true,
                 "kind": "wifi" | "ethernet" | "cellular" | "other" | null,
                 "ssid": "Rumah" | null, "signalPct": 78 | null, "now": 1795726018000 }
NotificationItem = { "id": "123", "appName": "WhatsApp", "appIcon": "data:image/png;base64,…" | null,
                     "title": "Budi", "body": "Halo…" | "", "time": 1795726018000 }
ShelfItem = { "id": "uuid", "path": "C:\…\file.pdf", "name": "file.pdf", "isDir": false, "sizeBytes": 12345 | null,
              "icon": "data:image/png;base64,…" | null, "addedAt": 1795726018000, "exists": true }
```
Animasi charging tidak butuh event baru: UI mendeteksi transisi `SystemStats.charging` false→true / true→false.

## Command baru
| Command | Args | Hasil |
|---|---|---|
| `notify_access` | – | `"allowed" \| "denied" \| "unspecified" \| "unsupported"` (meminta izin bila belum) |
| `shelf_list` | – | `ShelfItem[]` |
| `shelf_add` | `{ paths: string[] }` | `ShelfItem[]` (referensi path, BUKAN menyalin file; dedupe; maks `shelf.maxItems`) |
| `shelf_remove` | `{ ids: string[] }` | `ShelfItem[]` |
| `shelf_clear` | – | `ShelfItem[]` |
| `shelf_start_drag` | `{ ids: string[] }` | `null` — mulai drag OS file asli dari pulau ke Explorer/aplikasi lain |
| `shelf_reveal` | `{ id }` | `null` — buka Explorer dengan file terpilih |
File yang di-drop ke jendela: UI menerima path lewat event drag-drop bawaan Tauri lalu memanggil `shelf_add`.
Saat drag file dari luar mendekati garis, UI membesarkan area drop (dan `island_shape`).

## Settings baru (bawaan)
```json
"network": { "enabled": true, "showSsid": true },
"notifications": { "enabled": true, "showBody": true, "mutedApps": [], "durationSec": 6 },
"timer": { "workMin": 25, "shortBreakMin": 5, "longBreakMin": 15, "cyclesBeforeLong": 4, "autoStartNext": false, "sound": true },
"reminders": { "eyeEnabled": true, "eyeEveryMin": 20, "waterEnabled": false, "waterEveryMin": 60,
               "prayerEnabled": true, "prayerMethod": "kemenag", "prayerAlertMin": 5 },
"shelf": { "maxItems": 20 }
```
Timer, Pomodoro, pengingat, dan hitungan jadwal sholat (metode Kemenag: Subuh −20°, Isya −18°, Asar Syafi'i,
ihtiyat +2 menit, dari `weather.lat/lon`) berjalan di UI; status timer disimpan di UI (localStorage) agar selamat saat reload.

---

# CONTRACT v5 (2026-11-29, [Claude]) — Catatan mini, task list, pengingat waktu, bloom notifikasi

Permintaan user: catatan mini untuk teks & hasil copy-paste (termasuk gambar), task list, pengingat waktu, dan efek
**bloom** berwarna khusus saat notifikasi masuk.

## Data (disimpan backend, bukan localStorage)
`app_data_dir()/notes.json` (tulis atomik: file sementara → rename; simpan salinan `notes.bak.json` sebelum menimpa).
Gambar tempelan disimpan terpisah di `app_data_dir()/notes-media/<id>.png`.
```json
NotesDoc = { "version": 1, "updatedAt": 1795726018000, "notes": [Note] }
Note = { "id": "uuid", "title": "Belanja", "body": "teks bebas (plain text, baris baru dipertahankan)",
         "pinned": false, "color": null | "#RRGGBB", "createdAt": 0, "updatedAt": 0,
         "tasks": [Task], "images": ["imgId"], "remindAt": null | 1795726018000, "reminded": false }
Task = { "id": "uuid", "text": "Beli susu", "done": false, "remindAt": null | 1795726018000, "reminded": false }
ClipboardContent = { "text": "…" | null, "imagePng": "<base64 PNG>" | null }
```
Batas: `notes.json` ≤ 2 MB (lebih → error "Catatan terlalu besar"), gambar ≤ 5 MB per buah, maks 200 catatan.

## Command baru
| Command | Args | Hasil |
|---|---|---|
| `notes_load` | – | `NotesDoc` (bawaan kosong bila belum ada; bila rusak → pakai `notes.bak.json`) |
| `notes_save` | `{ doc: NotesDoc }` | `number` (updatedAt tersimpan) |
| `notes_image_put` | `{ pngBase64 }` | `string` id gambar |
| `notes_image_get` | `{ id }` | `string` data URL `data:image/png;base64,…` |
| `notes_image_delete` | `{ ids: string[] }` | `null` |
| `clipboard_read` | – | `ClipboardContent` (teks dan/atau gambar dari clipboard Windows) |
Validasi id = uuid/hex saja (cegah path traversal).

## Pengingat (di UI)
UI memeriksa `remindAt` catatan & task tiap 15–30 dtk (tanpa menyentuh DOM saat panel tertutup). Saat jatuh tempo:
live activity pengingat + bloom warna catatan/aksen + bunyi lembut (bila `notes.reminderSound`), tombol
"Selesai" / "Tunda N mnt" (`notes.snoozeMin`). Pengingat yang terlewat saat app mati dimunculkan sekali saat start
("terlewat"). Setelah muncul → `reminded = true` lalu `notes_save`.

## Bloom notifikasi
Saat `notify://new` (dan pengingat), garis/pulau memancarkan bloom cahaya singkat (≤ 1,5 dtk; hanya transform/opacity
pada layer yang sudah dirender; kembali ke nol frame setelah selesai) berwarna:
`notifications.bloomColor` = `"app"` → warna khas app (peta bawaan: WhatsApp #25D366, Telegram #2AABEE, Discord
#5865F2, Gmail/Outlook, Slack, LINE, Instagram, dll.; selain itu warna dominan ikon app; gagal → aksen), atau `"#RRGGBB"`
tetap. `notifications.appColors` menimpa warna per app (kunci = `appName`). Intensitas `bloomIntensity` 0..1.

## Settings baru (bawaan)
```json
"notes": { "enabled": true, "reminderSound": true, "snoozeMin": 10 },
"notifications": { …v4…, "bloom": true, "bloomColor": "app", "bloomIntensity": 0.7, "appColors": {} }
```

## Layout
Tab baru **Catatan** di panel detail. Untuk tab Catatan panel boleh sampai 560×420 (jendela tetap 760×460).

---

# CONTRACT v6 (2026-11-29, [Claude]) — Launcher aplikasi, kontrol volume/kecerahan/output, vinyl musik, monokrom

Permintaan user: shortcut aplikasi pilihan di menu (layout menyesuaikan jumlah), tugas catatan tampil sebagai shortcut
ber-badge, kontrol volume master + kecerahan layar + mixer + pilih output device di detail, vinyl berputar saat musik,
angka transfer jaringan di hover, desain monokrom, tanpa menu yang bisa di-scroll.

## Tipe
```json
AppEntry = { "id": "sha1-hex dari target", "name": "Discord", "kind": "lnk" | "uwp" | "exe",
             "target": "C:\…\Discord.lnk" | "AUMID!App", "icon": "data:image/png;base64,…" | null }
MasterAudio = { "deviceId": "…", "deviceName": "Speaker (Realtek)", "volume": 0.62, "muted": false }
AudioDevice = { "id": "…", "name": "Headphone (Studio Buds)", "isDefault": true, "kind": "render" }
Brightness = { "supported": true, "value": 0.7 }      // 0..1; supported=false bila tidak ada panel internal/DDC
```

## Event baru
| Event | Kapan | Payload |
|---|---|---|
| `audio://master` | saat volume/mute/device default berubah (callback endpoint, bukan polling ketat) | `MasterAudio` |
| `audio://devices` | saat daftar device output berubah | `AudioDevice[]` |

## Command baru
| Command | Args | Hasil |
|---|---|---|
| `apps_list` | `{ refresh?: boolean }` | `AppEntry[]` — Start Menu (.lnk di ProgramData & AppData) + app UWP/Store (shell:AppsFolder), urut nama, ikon 32 px, di-cache |
| `app_launch` | `{ id }` | `null` — jalankan app (id harus ada di `apps_list`; tanpa argumen bebas) |
| `audio_master_get` | – | `MasterAudio` |
| `audio_master_set` | `{ volume?: number, muted?: boolean }` | `MasterAudio` |
| `audio_devices` | – | `AudioDevice[]` |
| `audio_set_default` | `{ id }` | `AudioDevice[]` — set default output (console+multimedia+communications) |
| `brightness_get` | – | `Brightness` |
| `brightness_set` | `{ value }` | `Brightness` (WMI `WmiMonitorBrightnessMethods` untuk panel internal; DDC/CI opsional) |

## Settings baru (bawaan)
```json
"launcher": { "enabled": true, "apps": [], "maxApps": 8, "showTasks": true },
"appearance": { …, "palette": "mono" }     // "mono" (bawaan baru) | "classic"
```
`launcher.apps` = daftar `AppEntry.id` terurut. Badge tugas = jumlah task belum selesai di semua catatan
(1 → titik, >1 → angka).

---

# CONTRACT v7 (2026-11-29, [Claude]) — Tutup mode musik + modul Anti-PMO ("Streak")

Permintaan user:
1. Mode musik bisa ditutup atau dikembalikan ke tampilan awal (tombol X).
2. Anti-PMO:
   - penghitung hari dan pencapaian;
   - kutipan harian (tokoh sejarah atau ayat) di detail;
   - pemblokir situs adiktif;
   - screen time untuk aplikasi dan situs;
   - peringatan dan penyemangat saat situs atau kata kunci terlarang dibuka atau dicari.

Keputusan user:
- **Blokir tingkat sistem (file hosts, UAC satu kali) + peringatan.**
- **Mematikan blokir atau menghapus situs baru berlaku 10 menit setelah diminta**, dengan pengingat streak selama menunggu.

## 1. Tutup mode musik (UI saja)
- Tombol X kecil (ikon, `aria-label="Tutup mode musik"`) di hover musik/vinyl dan di tab Musik detail.
- Menekan X menyembunyikan mode musik untuk **lagu itu** (kunci = `source|title|artist`); pulau kembali ke tampilan awal
  (garis/jam, tile lain).
- Mode musik muncul lagi otomatis saat lagu berganti. Bisa juga dibuka lagi dengan mengetuk chip/ikon musik kecil yang tetap
  tampil di tampilan awal selama media masih aktif.
- Kunci disimpan di `localStorage` (`gi.media.dismissed`).
- Settings baru `media.musicMode`: `"auto"` (bawaan, perilaku di atas) atau `"off"` (musik tidak pernah mengambil alih
  pulau, hanya tampil di tab Musik detail).

## 2. Penyimpanan & privasi
Semua data disimpan lokal di `%APPDATA%\com.glassisland.app\guard\` dan tidak pernah dikirim ke jaringan:
- `guard.json`: streak, pencapaian, daftar blokir, permintaan tertunda.
- `screentime\YYYY-MM-DD.json`.

Screen time hanya menyimpan **nama app (exe) dan domain**. Judul jendela, URL lengkap, dan kata pencarian tidak disimpan.
Peringatan hanya disimpan sebagai jumlah per hari, bukan isinya.

## Tipe
```json
GuardState = {
  "streak": { "startAt": 1764400000000, "days": 12, "bestDays": 40, "resets": 3, "lastResetAt": 1763400000000 | null },
  "achievements": [ { "id": "d7", "unlockedAt": 1764000000000 | null } ],   // semua id di ACHIEVEMENTS, urut
  "resistedToday": 2, "resistedTotal": 17
}
ACHIEVEMENTS (tetap, sama di backend dan UI):
  hari:     d1, d3, d7, d14, d21, d30, d60, d90, d180, d365
  bertahan: r1, r10, r50, r100 (peringatan ditutup dengan "Saya kembali fokus")
  best:     rekor streak terbaik dipecahkan (sekali per rekor baru)

BlockerStatus = {
  "helperInstalled": true,        // helper elevated + scheduled task sudah dipasang (UAC sekali)
  "enabled": true,                // blokir aktif (bagian hosts terpasang)
  "applied": true,                // isi bagian hosts == daftar saat ini (diverifikasi dengan membaca hosts)
  "defaultList": true, "defaultCount": 412,
  "domains": ["example.com"],     // tambahan user
  "keywords": ["contoh"],         // kata kunci peringatan (judul tab/pencarian)
  "pending": [ { "id": "p1", "op": "disable" | "remove_domain" | "remove_keyword" | "default_off" | "uninstall",
                 "value": "example.com" | null, "requestedAt": 0, "effectiveAt": 0 } ],
  "dohWarning": ["firefox"] | []  // browser terdeteksi memakai DNS-over-HTTPS yang bisa melewati hosts
}

GuardAlert = { "kind": "site" | "keyword", "app": "chrome.exe", "match": "dom***.com" (disamarkan), "at": 0 }

ScreenTimeDay = {
  "date": "2026-11-29", "totalSec": 21600, "idleExcluded": true,
  "apps":  [ { "exe": "chrome.exe", "name": "Google Chrome", "icon": "data:…" | null, "sec": 7200 } ],   // urut desc
  "sites": [ { "domain": "youtube.com", "sec": 3600, "blocked": false } ],                             // urut desc
  "hours": [ 24 angka: detik aktif per jam ]
}

Quote = { "id": "q012", "kind": "ayat" | "tokoh", "text": "Teks/terjemahan Indonesia", "original": "teks Arab/asli" | null,
          "source": "QS. Al-'Ankabut [29]: 45" | "Marcus Aurelius, Meditations 5.16", "author": "…" | null }
```

Kutipan harian:
- Sumber data: `src/data/quotes.json` (`Quote[]`, hasil riset dan cek fakta Antigravity).
- Indeks hari = `(hari sejak 2026-01-01) mod n`, setelah disaring dengan `guard.quoteKinds`.
- Tombol "kutipan lain" boleh menggeser indeks sementara.

## Aturan pemblokir

### Bagian hosts
- Hanya bagian bertanda ini yang pernah disentuh: `# >>> Glass Island Guard >>>` … `# <<< Glass Island Guard <<<`.
- Isinya baris `0.0.0.0 domain` dan `:: domain`, ditambah varian `www.`.

### Helper elevated terpisah
- **Pemasangan:** `guard_blocker_install` adalah **satu-satunya prompt UAC**. Langkahnya:
  - menyalin `glass-island-guard.exe` (bin target kecil) ke `C:\Program Files\Glass Island Guard\`, yang tidak bisa ditulis
    user biasa;
  - membuat Scheduled Task `GlassIslandGuard` (RunLevel Highest, on-demand).
- **Pemakaian:** setelah terpasang, app memicu task lewat `schtasks /run` tanpa UAC.
- **Validasi:** helper membaca daftar dari `guard.json` dan memvalidasinya dengan ketat:
  - hanya nama domain `[a-z0-9.-]`;
  - maksimal 5000 entri;
  - IP, spasi, atau komentar dari input ditolak.
- **Penulisan:** hosts ditulis secara atomik, backup `hosts.glassisland.bak` dibuat sekali, lalu `ipconfig /flushdns`.
- **Uninstall:** `guard_blocker_uninstall` menghapus bagian hosts dan task.

### Jeda 10 menit
- **Langsung berlaku:** menambah domain atau kata kunci, dan menyalakan blokir.
- **Masuk `pending`:** mematikan blokir, menghapus domain atau kata kunci, mematikan daftar bawaan, dan uninstall. Semuanya
  masuk `pending` dengan `effectiveAt = now + 10 menit` dan bisa dibatalkan.
- Backend mengeksekusi pending saat jatuh tempo, termasuk setelah app di-restart.
- Selama ada pending, pulau sesekali (tiap 2–3 menit, tanpa mengganggu) menampilkan pengingat streak, kutipan, dan hitung
  mundur.

### Daftar bawaan
Daftar domain dewasa terkurasi (beberapa ratus domain teratas) dibundel di backend. Daftar ini tidak ditampilkan sebagai
teks di UI, hanya jumlahnya.

## Deteksi & peringatan
- Backend memantau jendela **foreground** dengan `SetWinEventHook` (`EVENT_SYSTEM_FOREGROUND` + `EVENT_OBJECT_NAMECHANGE`
  pada jendela itu), bukan polling ketat.
- Untuk browser (chrome, msedge, firefox, brave, opera, vivaldi), domain dibaca dari address bar lewat UI Automation. Ini
  hanya dilakukan saat fokus atau judul berubah, di-throttle minimal 500 ms, dengan judul sebagai fallback.
- Kecocokan terjadi bila:
  - domain ada di daftar (bawaan + user, termasuk subdomain); atau
  - judul/URL mengandung kata kunci (daftar bawaan kecil + user, dinormalisasi ke huruf kecil tanpa aksen).
- Kecocokan memicu event `guard://alert`, dengan debounce 30 detik per kecocokan.
- UI membuka kartu peringatan di pulau. Tab tidak ditutup otomatis. Isi kartu:
  - jumlah hari streak;
  - kalimat penyemangat;
  - kutipan;
  - latihan napas singkat;
  - tombol **"Saya kembali fokus"** (memanggil `guard_resisted`);
  - tombol **"Tutup tab"** (opsional, hanya saat user menekannya): backend mengirim Ctrl+W ke jendela browser itu bila
    masih foreground.

## Event baru
| Event | Kapan | Payload |
|---|---|---|
| `guard://state` | streak/pencapaian/resisted berubah, dan saat ganti hari | `GuardState` |
| `guard://achievement` | pencapaian baru terbuka | `{ id, unlockedAt }` |
| `guard://alert` | situs/kata kunci terlarang terdeteksi | `GuardAlert` |
| `guard://blocker` | status/pending pemblokir berubah | `BlockerStatus` |

## Command baru
| Command | Args | Hasil |
|---|---|---|
| `guard_state` | – | `GuardState` |
| `guard_set_start` | `{ startAt }` (≤ sekarang; untuk streak yang sudah berjalan) | `GuardState` |
| `guard_reset` | `{}` | `GuardState` — relapse: catat reset, streak mulai dari sekarang, rekor terbaik tetap |
| `guard_resisted` | – | `GuardState` |
| `guard_blocker_status` | – | `BlockerStatus` |
| `guard_blocker_install` | – | `BlockerStatus` (prompt UAC sekali; ditolak → error `"uac_denied"`) |
| `guard_blocker_uninstall` | – | `BlockerStatus` (bila blokir aktif → pending 10 menit, lalu dijalankan helper) |
| `guard_blocker_set` | `{ enabled?, defaultList?, strictMode?, autoCloseTab?, addDomains?, removeDomains?, addKeywords?, removeKeywords? }` | `BlockerStatus` (op yang melemahkan → pending) |
| `guard_pending_cancel` | `{ id }` | `BlockerStatus` |
| `screentime_get` | `{ date?: "YYYY-MM-DD", days?: 1..7 }` | `ScreenTimeDay[]` |
| `guard_close_tab` | – | `boolean` — tutup tab browser yang memicu peringatan terakhir |

> **[Diubah oleh Gemini - 2026-12-01] Tambahan aturan ketat 3 tingkat (permintaan user):** `BlockerStatus.strictMode`: `"warn"` (Peringatan saja) | `"force_close"` (Tutup paksa tab otomatis + notif, bawaan) | `"lock"` (Kunci akses: tutup tab + minimalkan browser selama jeda 45 dtk + kartu peringatan terkunci selama 45 dtk). Menaikkan level langsung berlaku dan membatalkan pending penurunan; menurunkan level masuk `pending` 10 menit sebagai `PendingOp::lower_strictness`. `GuardAlert` ditambah `autoClosed?: boolean` & `lockUntil?: number`. Deteksi mencakup domain terlarang baik saat dibuka langsung maupun dicari di query/judul mesin pencari.

## Settings baru (bawaan)
```json
"media": { …, "musicMode": "auto" },
"guard": { "enabled": true, "screenTime": true, "alerts": true, "quoteKinds": ["ayat", "tokoh"], "nudgeWhilePending": true }
```
Daftar blokir, kata kunci, dan status pemblokir **tidak** disimpan di settings, supaya jeda 10 menit tidak bisa dilewati
lewat `set_settings`.

## Layout

### Tab baru **Streak** di panel detail
- angka hari besar dan progres ke pencapaian berikutnya;
- kisi pencapaian;
- kutipan hari ini;
- ringkasan screen time hari ini (top app, top situs, bar per jam);
- tombol "Saya sedang tergoda", yang membuka kartu napas dan penyemangat;
- tombol "Saya relapse", dengan konfirmasi di dalam panel dan nada suportif, bukan menghakimi.

### Settings → bagian **Streak & Blokir**
- tombol pasang pemblokir (UAC);
- daftar domain dan kata kunci;
- daftar pending dengan hitung mundur dan tombol batalkan.

Tanpa scroll (aturan v6): daftar panjang dipaginasi.


## CONTRACT v7.1 (2026-11-30, Claude): palet kaca, opasitas nyata, menu pilihan user, posisi

Aturan v6 "tanpa scroll" tidak berlaku lagi (keputusan user 2026-11-30). Tab detail, isi panel, dan launcher hover boleh di-scroll.

- `appearance.palette`: `"mono" | "classic" | "glass"`.
  - Backend: `Palette::Glass`. Nilai yang tidak dikenal menjadi `mono`.
  - `glass` = kaca asap berwarna gaya v4/v5 (`docs/shots/v4`, `v4.1`, `v5`).
  - Opasitas latar mengikuti `appearance.surfaceOpacity` (0,1..1) di hover, detail, dan settings. Opasitas detail tidak lagi dipaksa ≥0,94.
- `appearance.position`: `"top-left" | "top-center" | "top-right"`. Sudah ada di backend; jendela ikut berpindah.
- `menu`: `{ tabs: MenuTab[]; hover: HoverItem[] }` (lihat `src/contract.ts` dan `DEFAULT_MENU`).
  - Backend menyimpan kunci `[a-z-]`, unik, maksimal 32. Backend tidak memvalidasi arti kunci. Kalau field tidak ada, pakai `DEFAULT_MENU`.
  - `tabs` = tab detail yang tampil. Urutan list = urutan tab. Tab Pengaturan selalu ada.
  - `hover` = elemen yang tampil di mangkuk hover. Jam selalu tampil. Pusat langit/vinyl mengikuti mode musik.
  - Menyembunyikan tab tidak mematikan fiturnya. Contoh: guard/pemblokir tetap berjalan.

---

# CONTRACT v8 (2026-11-30) — tepi tegak dan sudut

- `Settings.appearance.position` menerima `top-left`, `top-center`, `top-right`, `left-center`, `right-center`,
  `corner-top-left`, `corner-top-right`, `corner-bottom-left`, dan `corner-bottom-right`.
  Posisi yang tidak dikenal atau tidak diisi jatuh ke `top-center`.
- Jendela berukuran tetap **760 × 460 px logis**. X mengikuti tepi atau tengah monitor utama. Y mengikuti tepi atas
  monitor, tengah area kerja untuk tepi tegak, dan batas bawah area kerja untuk sudut bawah.
- `island_shape` menerima field opsional `anchor` (`top` sebagai bawaan, `left`, `right`, `top-left`, `top-right`,
  `bottom-left`, `bottom-right`) dan `ring` (tebal cincin dalam px logis). Koordinat dikali faktor DPI setelah
  geometri logis dihitung.
- Untuk `bowl: true`, pusat dan jari-jari elips mengikuti tabel. Bagian di luar jendela terpotong. Posisi atas
  mempertahankan padding v7.1. Tepi tegak dan sudut memakai `pad: 0`.

| Anchor | Pusat elips | Jari-jari |
| --- | --- | --- |
| `top` | `(x + w/2, 0)` | `(w/2, h)` |
| `left` | `(0, y + h/2)` | `(w, h/2)` |
| `right` | `(lebar jendela, y + h/2)` | `(w, h/2)` |
| Empat sudut | Pojok jendela sesuai anchor | `(w, h)` |

- Idle tepi tegak memakai region persegi panjang 8 × 220 dengan `pad: 0`. Idle sudut memakai elips luar berjari-jari
  84 dikurangi elips dalam berjari-jari 76 (`ring: 8`, `pad: 0`), sehingga radius 64 dari pojok tetap klik-tembus.
- Zona awal drop file berukuran 224 × 44 di tepi atas, 44 × 224 di tepi tegak, atau 120 × 120 di sudut. Zona
  mengikuti posisi idle dan tetap dalam batas jendela.

---

# CONTRACT v9 (2026-11-30) — banner, beat, dan riwayat notifikasi

- `Settings.notifications.hideWindowsBanners` dan `Settings.media.beatGlow` bertipe boolean dan memiliki nilai bawaan `true`. JSON lama memakai nilai bawaan jika field belum ada.
- Drop Panels menerapkan `ShowBanner=0` per AUMID Windows saat pemantau notifikasi berhasil membaca pusat notifikasi dan pengaturan banner aktif. Nilai `Enabled` tetap dikelola Windows. Cadangan `app_data_dir()/windows-notification-banners.json` dipulihkan saat pengaturan dimatikan, saat keluar, atau pada startup setelah proses berhenti mendadak.
- `notify://new` dapat menyertakan `NotificationItem.appId` (AUMID Windows asli). Field dapat absen. UI menyimpan maksimal 50 notifikasi di localStorage. Jumlah belum dibaca dari item yang keluar dari riwayat disimpan per aplikasi. Badge menampilkan 99+ mulai 100 notifikasi belum dibaca.
- `beat_visual({ visual })` menerima `null` atau `{ shape: IslandShape, color: [r, g, b], droplet: boolean }`. UI mengirim perubahan geometri/warna saat idle atau drag tanpa bending, dan `null` saat kondisi itu tidak terpenuhi atau gerak dibatasi. Rust memeriksa `beatGlow`, status `playing`, visibilitas, fullscreen, serta desktop aktif sebelum capture dan tampilan. Jendela Win32 berlapis memakai bitmap premultiplied dan alfa global yang diperbarui maksimal 30 kali/detik.
- `media://beat` membawa `{ level: number, beat: boolean }` di mock browser. `level` berada di rentang 0–1 dan `beat` menandai onset bass. Tauri tidak memancarkan atau berlangganan event ini.

## v10 — Alat pulau

- `media.lyrics` bawaan `true`. `lyrics_get { title, artist, album, durationMs }` menerima metadata yang masih cocok dengan lagu aktif dan mengembalikan `[{ atMs, text }]`. Balasan kosong menyembunyikan lirik. Pencarian LRCLIB hanya dimulai saat lagu aktif diputar dan dibatasi tiga permintaan. Sumber browser memakai kandidat judul dan artis yang dibersihkan. Kecocokan memakai selisih durasi maksimal 10 detik bila durasi diketahui. Cache lokal menyimpan paling banyak 200 hasil, termasuk pencarian tanpa kecocokan.
- `clipboard.enabled` bawaan `true`. `clipboard.maxItems` dibatasi 1–50, bawaan 50. `clipboard_history_list` mengembalikan `[{ id, pinned, text, imagePng }]` dari terbaru. `clipboard_history_action { action, id? }` menerima `copy`, `pin`, `remove`, atau `clear`. Event `clipboard://changed` kosong memberi sinyal agar tab memuat ulang. Penyimpanan lokal menghormati format pengecualian Windows, dan gambar disimpan serta disalin kembali sebagai thumbnail paling besar 256 × 256 piksel.
- `mixer_list` mengambil sesi aktif perangkat render bawaan berupa `[{ id, displayName, icon, volume, muted }]`. `mixer_set { id, volume?, muted? }` mengubah atribut yang dikirim saja. Volume IPC 0–1 ditampilkan sebagai 0–100% di Kontrol. UI meminta data sesi paling banyak sekali per detik ketika tab Kontrol terbuka.
- `position_drag { active }` memasang satu region sebesar amplop ke sembilan titik di monitor utama saat drag dimulai dan memulihkan region biasa saat selesai. UI menyimpan posisi melalui `set_settings`.
- Suara latar Fokus memakai Web Audio dengan preferensi lokal, lima jenis suara, volume, timer, dan pilihan mulai bersama sesi fokus. Konteks ditutup saat suara berhenti.

---

# CONTRACT v18 (2026-12-01, [Gemini]) — Material mangkok 3 pilihan & kepadatan mangkok

- `Settings.appearance.bowlStyle`: `"liquid-glass" | "apple-notch" | "titanium"` (bawaan **`"liquid-glass"`** = Notch Liquid Glass; nilai tak dikenal / settings lama jatuh ke `"liquid-glass"`). Pengguna dapat mengganti ketiga material di Pengaturan → Tampilan.
- `Settings.appearance.bowlDensity`: `"clean" | "dense"` (bawaan **`"clean"`** = 2 baris ceper; `"dense"` = 3 baris dengan baris agenda/pintasan berjarak aman 12 px). Nilai tak dikenal jatuh ke `"clean"`.
- Keadaan idle tetap memakai **garis bloom** (`idleStyle: "glowline"`, `220 × 8 px`, `pad: 0`) yang warnanya beradaptasi otomatis terhadap kondisi nyata (`violation`, `notif`, `reminder`, `music`, `focus`, `task`, `low-battery`, `idle`) serta **efek equalizer langsung pada garis bloom** saat musik diputar (`media.beatGlow: true`, overlay Win32 `DropPanelsBeat` + indikator equalizer WebView).

---

# CONTRACT v19 (2026-12-02) — Status langsung dan HUD Drop Panels

| Event | Payload | Pemicu |
| --- | --- | --- |
| `system://hud` | `{ kind: "volume" \| "brightness" \| "mute" \| "capslock", value?: number, active?: boolean, label?: string }` | Master WASAPI, peristiwa kecerahan panel internal WMI, atau perubahan Caps Lock. `value` berupa persen 0–100. `active` menyatakan mute atau Caps Lock aktif. |
| `privacy://status` | `{ cameraActive: boolean, micActive: boolean, cameraApp?: string, micApp?: string }` | Status atau aplikasi aktif terbaru berubah di Windows ConsentStore. |
| `device://connected` | `{ name: string, kind: "bluetooth" \| "audio" \| "usb", batteryPct?: number, connected: boolean }` | Endpoint audio input/output atau koneksi Bluetooth berubah. Baterai disertakan bila dilaporkan oleh Windows. |
| `downloads://state` | `{ active: [{ name, path, bytes, rateBps, finished }] }` | Ukuran, laju, atau daftar unduhan berubah. `bytes` dan `rateBps` adalah byte dan byte/detik. Entri selesai menunjuk berkas final. |

`get_snapshot` menyertakan `privacy` dan `downloads`. `system://hud` dan `device://connected` bersifat sementara. `island_shape` menerima `status?: { live?: StatusRect, hud?: StatusRect, device?: StatusRect }`. Setiap `StatusRect` memuat `{ x, y, w, h }` dalam CSS px relatif ke jendela untuk region tambahan yang terlihat.

### Mode tampilan V19

- `Settings.appearance.layoutMode` menerima `"bowl" | "macbook-notch"`. Profil baru mengikuti `edition.json`. Setelan lama tanpa field ini dan nilai tak dikenal memakai `"bowl"`. Pilihan tersimpan selalu mengalahkan preset build.
- `Settings.appearance.notchStyle` memakai nilai material yang sama dengan `bowlStyle`, dengan bawaan `"apple-notch"` untuk OLED hitam. Kedua material disimpan independen. `bowlDensity` mengatur kepadatan hover kedua mode. Notch mengikuti sisi kiri, tengah, atau kanan di tepi atas. Posisi tegak dan sudut dipetakan ke sisi atas yang sesuai tanpa menulis ulang posisi tersimpan.
- `Settings.appearance.notchIdleIndicator` (`[Diubah oleh Gemini - 2026-12-02]`): `"clock" | "clock-weather" | "weather" | "system" | "notifications" | "none"` (bawaan `"clock"`). Menggantikan titik lensa kamera palsu di tengah pil MacBook Notch dengan indikator hidup yang dapat dipilih pengguna di Pengaturan → Tampilan (otomatis diringkas saat *Live Wings* melebar agar bebas tumpang tindih; nilai tak dikenal jatuh ke `"clock"`).
- `island_shape` menerima `notchShoulder?: number` dalam CSS px. Bila diisi, `radius` adalah radius sudut bawah dan `notchShoulder` adalah radius bahu atas cekung. Empat busur bersinggungan dengan satu pasang dinding vertikal dan dasar datar. Backend meraster bentuk yang sama pada DPI monitor dan menyimpan kunci region fisik untuk meniadakan penulisan ulang saat geometri tetap. Pada mode notch, persegi `status` menandai area HUD, koneksi, dan daya yang pasif di dalam kontur.
- `VITE_EDITION=drop-panels|macbook-notch` menimpa preset Vite. `GI_DEFAULT_LAYOUT=bowl|macbook-notch` menimpa preset Rust saat kompilasi. Kedua edisi memuat pengaturan dan fitur yang sama.

Jendela utama dapat memanggil `downloads_open({ path })` dan `downloads_start_drag({ path })` untuk entri unduhan selesai yang masih menunjuk berkas biasa. Aksi tambah ke Rak File menggunakan `shelf_add({ paths })`. Data unduhan aktif mencakup `.crdownload`, `.part`, `.tmp`, dan `.opdownload` di folder Downloads, serta maksimal delapan entri selesai terbaru selama proses berjalan.

Mode Mangkok memakai `resolveLiveStatus` dan tipe `LiveIndicator` di `src/live-status.ts`. Fungsi tersebut menggabungkan media, timer Fokus, dikte, pengingat, Downloads, dan privasi, termasuk kamera aktif dari Cermin Cepat. Mode MacBook Notch dapat memakai selector dan tipe yang sama. Pil daya memakai persentase dan sambungan daya dari `system://stats` untuk status mengisi, penuh, dan lepas daya.
