// [Diubah oleh Gemini - 2026-12-01] Re-ekspor defaultSettings dari default-settings.ts agar mock.ts tidak terbawa di produksi Tauri.
import { hexGlow, normalizeAppearance } from "./appearance";
import { defaultSettings } from "./default-settings";
export { defaultSettings };
import { clamp } from "./format";
import type { FileOperation, FileOptions, FileResult } from "./file-tools";
import type { Backend, FileDrop, Feed, Receive, Unsubscribe } from "./backend";
import type { AppEntry, AudioDevice, MasterAudio, ClipboardContent, Note, NotesDoc, NotificationItem, AudioSession, IslandShape, MediaAction, MediaState, NetworkStats, NotifyAccess, RepeatMode, Settings, ShelfItem, Snapshot, SystemStats, TokenReport, Weather } from "./contract";

import { preferences } from "./preferences";
import { emptyNotes, maxImageBytes, maxNotes, noteId } from "./notes-store";

export const scenarios = [
  "idle", "idle-droplet", "hover", "hover-night", "hover-music", "detail-music", "detail-ytmusic",
  "detail-youtube", "detail-mediaplayer", "detail-device", "detail-token", "settings", "idle-media",
  "charging", "notif", "notif-queue", "focus-running", "pomodoro-break", "shelf", "shelf-dragover", "reminder-eye", "prayer", "detail-network",
  "notes", "notes-editor", "notes-image", "note-reminder", "notif-bloom-whatsapp", "notif-bloom-custom",
] as const;
export const mockKeys = "1234567890-=m".split("");
export type Scenario = typeof scenarios[number];
const labels: Record<Scenario, string> = {
  idle: "Garis glow", "idle-droplet": "Tetesan", hover: "Mangkuk siang", "hover-night": "Mangkuk malam",
  "hover-music": "Mangkuk Spotify", "detail-music": "Spotify", "detail-ytmusic": "YouTube Music",
  "detail-youtube": "YouTube", "detail-mediaplayer": "Media Player", "detail-device": "Perangkat",
  "detail-token": "Token AI", settings: "Pengaturan", "idle-media": "Garis glow Spotify",
  charging: "Mengisi daya", notif: "Notifikasi", "notif-queue": "Antrean notifikasi", "focus-running": "Progres timer",
  "pomodoro-break": "Istirahat Pomodoro", shelf: "Tempat file", "shelf-dragover": "Zona lepas file",
  "reminder-eye": "Pengingat mata", prayer: "Jadwal sholat", "detail-network": "Jaringan",
  notes: "Daftar catatan", "notes-editor": "Editor catatan", "notes-image": "Gambar catatan",
  "note-reminder": "Pengingat catatan", "notif-bloom-whatsapp": "Bloom WhatsApp", "notif-bloom-custom": "Bloom warna pilihan",
};
const shelfExamples: ShelfItem[] = [
  { id: "file-brief", path: "C:\\Contoh\\Rencana studio.pdf", name: "Rencana studio.pdf", isDir: false,
    sizeBytes: 2457600, icon: null, addedAt: 1795926000000, exists: true },
  { id: "file-assets", path: "C:\\Contoh\\Aset visual", name: "Aset visual", isDir: true,
    sizeBytes: null, icon: null, addedAt: 1795925940000, exists: true },
  { id: "file-notes", path: "C:\\Contoh\\Catatan rapat.txt", name: "Catatan rapat.txt", isDir: false,
    sizeBytes: 4096, icon: null, addedAt: 1795925880000, exists: false },
];
const storageKey = "glass-island:mock-settings";
const noteImageKey = "glass-island:mock-note-image:";
const sampleImageId = "a3b8fa17f1c74f229f039c159a943aca";
export const dayStart = Date.parse("2026-11-29T00:00:00+07:00");
export const hour = 3_600_000;

function savedSettings(): Settings {
  const defaults = defaultSettings();
  const fixtureLayout = (globalThis as { __GI_QA_LAYOUT__?: "bowl" }).__GI_QA_LAYOUT__;
  if (fixtureLayout) defaults.appearance.layoutMode = fixtureLayout;
  try {
    const saved = JSON.parse(localStorage.getItem(storageKey) ?? "null") as Partial<Settings> | null;
    if (!saved) return defaults;
    return {
      ...preferences(saved),
      menu: saved.menu,
      clipboard: saved.clipboard ?? defaults.clipboard,
      voice: saved.voice,
      guard: saved.guard,
      tokens: { ...defaults.tokens, ...saved.tokens },
      weather: { ...defaults.weather, ...saved.weather },
      appearance: normalizeAppearance({ ...defaults.appearance, layoutMode: "bowl", ...saved.appearance }),
      behavior: { ...defaults.behavior, ...saved.behavior },
      media: { ...defaults.media, ...saved.media },
    };
  } catch {
    return defaults;
  }
}

const tracks = {
  spotify: ["spotify", "Spotify", "Spotify.exe", "#4ce598", ["Langit di Balik Jendela", "Di Antara Kota"], "Ruang Selatan", "Pulang Sebentar"],
  ytmusic: ["youtube_music", "YouTube Music", "YouTubeMusic", "#ff6b71", ["Kota Setelah Hujan", "Hari Terakhir di Utara"], "Kertas Suara", "Sisi B"],
  youtube: ["youtube", "YouTube", "msedge.exe", "#ff6b71", ["Mengapa langit malam tidak benar-benar gelap?", "Bagaimana bulan mewarnai malam?"], "Observatorium Kecil", ""],
  mediaplayer: ["media_player", "Media Player", "Microsoft.ZuneMusic", "#a8a0ff", ["Jalan Menuju Fajar", "Garis Cahaya"], "Arunika", "Antara Laut dan Pagi"],
} as const;

function readScenario(value: string | null): Scenario | null {
  return scenarios.find(scenario => scenario === value) ?? null;
}

function sampleImage(): string {
  const canvas = document.createElement("canvas");
  canvas.width = 640;
  canvas.height = 320;
  const ctx = canvas.getContext("2d")!;
  ctx.fillStyle = "#172D3A";
  ctx.fillRect(0, 0, 640, 320);
  ctx.strokeStyle = "#ffffff15";
  for (let x = 12; x < 640; x += 24) { ctx.beginPath(); ctx.moveTo(x, 0); ctx.lineTo(x, 320); ctx.stroke(); }
  for (let y = 12; y < 320; y += 24) { ctx.beginPath(); ctx.moveTo(0, y); ctx.lineTo(640, y); ctx.stroke(); }
  ctx.fillStyle = "#E8F6F2";
  ctx.font = "600 28px Segoe UI";
  ctx.fillText("Rute pagi", 36, 54);
  ctx.font = "16px Segoe UI";
  ctx.fillText("Stasiun", 35, 235);
  ctx.fillText("Taman", 302, 175);
  ctx.fillText("Studio", 540, 83);
  ctx.strokeStyle = "#75C8A2";
  ctx.lineWidth = 6;
  ctx.lineJoin = "round";
  ctx.beginPath();
  ctx.moveTo(70, 205); ctx.lineTo(192, 205); ctx.lineTo(260, 145); ctx.lineTo(396, 145);
  ctx.lineTo(457, 105); ctx.lineTo(568, 105);
  ctx.stroke();
  for (const [x, y] of [[70, 205], [340, 145], [568, 105]]) {
    ctx.beginPath(); ctx.arc(x, y, 8, 0, 2 * Math.PI); ctx.fill();
  }
  return canvas.toDataURL("image/png");
}

function sampleNotes(scenario: Scenario, now: number): NotesDoc {
  if (!scenario.startsWith("notes") && scenario !== "note-reminder") return emptyNotes();
  const note = (id: string, title: string, body: string, time: number, fields: Partial<Note>): Note => ({
    id, title, body, createdAt: time, updatedAt: time, pinned: false, color: null, tasks: [], images: [],
    remindAt: null, reminded: false, ...fields,
  });
  const feature = note("a01", "Persiapan studio", "Bawa perlengkapan ke studio.\nSimpan referensi rute di sini.", now - 1_800_000, {
    pinned: true, color: "#75C8A2", remindAt: now + 25 * 60_000,
    tasks: [
      { id: "b01", text: "Isi baterai kamera", done: true, remindAt: null, reminded: false },
      { id: "b02", text: "Bawa kartu memori", done: false, remindAt: now + 45 * 60_000, reminded: false },
    ],
    images: scenario === "notes-image" ? [sampleImageId] : [],
  });
  const notes = [
    feature,
    note("a02", "Ide akhir pekan", "Kopi pagi dan jalan kaki di taman.", now - 3_600_000, { color: "#E8B879" }),
    note("a03", "Belanja", "Oat, susu, dan jeruk.", now - 5_400_000, { color: "#E497AE" }),
  ];
  if (scenario === "note-reminder") notes.unshift(note("a04", "Kirim draf", "Lampirkan hasil revisi sebelum rapat.", now - 3_600_000,
    { remindAt: now - 60_000, color: "#E8B879" }));
  return { version: 1, updatedAt: now, notes };
}

function mockIcon(name: string, index: number): string {
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 32;
  const ctx = canvas.getContext("2d")!;
  const hue = [232, 214, 194, 39, 150, 181, 267, 324][index % 8];
  ctx.fillStyle = `hsl(${hue} 56% 44%)`;
  ctx.beginPath(); ctx.roundRect(0, 0, 32, 32, 8); ctx.fill();
  ctx.fillStyle = "#fff";
  ctx.font = "600 15px Segoe UI";
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  ctx.fillText(name.split(" ").slice(0, 2).map(word => word[0]).join(""), 16, 16);
  return canvas.toDataURL("image/png");
}

function mockCover(): string {
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 160;
  const ctx = canvas.getContext("2d")!;
  const sky = ctx.createLinearGradient(0, 0, 0, 160);
  sky.addColorStop(0, "#112b35");
  sky.addColorStop(1, "#6dd2bf");
  ctx.fillStyle = sky;
  ctx.fillRect(0, 0, 160, 160);
  ctx.fillStyle = "#d8f5e9";
  ctx.beginPath(); ctx.arc(106, 53, 22, 0, 2 * Math.PI); ctx.fill();
  ctx.fillStyle = "#142530";
  ctx.beginPath(); ctx.moveTo(0, 116); ctx.lineTo(44, 82); ctx.lineTo(85, 120);
  ctx.lineTo(127, 95); ctx.lineTo(160, 114); ctx.lineTo(160, 160); ctx.lineTo(0, 160); ctx.fill();
  return canvas.toDataURL("image/png");
}

import type { ClipboardAction, ClipboardItem } from "./clipboard-history";
import type { LyricLine } from "./lyrics";
import type { MixerSession } from "./contract";

export class MockBackend implements Backend {
  #clipboard: ClipboardItem[] = [];
  #restoredClipboard: ClipboardContent | null = null;
  #receive: Receive | null = null;
  #scenario: Scenario;
  #settings = savedSettings();
  #media: MediaState | null = null;
  #startTime: number;
  #createdAt = performance.now();
  #track = 0;
  #volume = .68;
  #muted = false;
  #shuffle: boolean | null = null;
  #repeat: RepeatMode | null = null;
  #files: ShelfItem[] = [];
  #fileId = 0;
  #drop?: (event: FileDrop) => void;
  #exampleTimer = 0;
  #charging = false;
  #batteryPct = 83;
  #access: NotifyAccess;
  #diagnostics: boolean;
  #noteImages = new Map<string, string>();
  #variants: URLSearchParams;
  #master = { volume: .62, muted: false };
  #output = 0;
  #brightness = .7;
  #appLevels = new Map<number, { volume: number; muted: boolean }>();
  #apps: AppEntry[] | undefined;
  #art: string | null = null;

  readonly labels = labels;
  readonly glowOverride: string | null;

  constructor(search: string) {
    const params = new URLSearchParams(search);
    this.#variants = params;
    if (params.get("v10") === "filled") this.#clipboard = [
      { id: "teks", pinned: false, text: "Catatan rapat desain", imagePng: null },
      { id: "gambar", pinned: true, text: null, imagePng: sampleImage().split(",")[1] },
      { id: "tautan", pinned: false, text: "https://example.com/desain", imagePng: null },
    ];
    if (params.has("scale")) this.#settings.appearance.scale = Number(params.get("scale"));
    const openMode = params.get("openMode");
    if (openMode === "hover" || openMode === "drag" || openMode === "both") this.#settings.behavior.openMode = openMode;
    if (params.has("apps")) this.#settings.launcher = { ...preferences(this.#settings).launcher,
      apps: Array.from({ length: clamp(Number(params.get("apps")) || 0, 0, 8) }, (_, i) => "mock-app-" + i) };
    this.#scenario = readScenario(params.get("scenario")) ?? (this.#settings.appearance.idleStyle === "droplet" ? "idle-droplet" : "idle");
    this.#startTime = dayStart + 14.6 * hour;
    const access = params.get("notifyAccess");
    this.#access = access === "denied" || access === "unspecified" || access === "unsupported" ? access : "allowed";
    this.#diagnostics = params.has("diagnostics");
    this.glowOverride = hexGlow(params.get("glow") || (params.has("glow") ? location.hash : null));
    document.documentElement.dataset.wallpaper = params.get("wallpaper") === "light" ? "light"
      : params.get("wallpaper") === "dark" ? "dark" : "";
    this.#media = this.#makeTrack();
  }

  get scenario(): Scenario { return this.#scenario; }

  now(): number { return this.#startTime + performance.now() - this.#createdAt; }

  select(scenario: Scenario): void {
    this.#scenario = scenario;
    this.#startTime = dayStart + (scenario === "hover-night" ? 21.3 : 14.6) * hour;
    if (this.#diagnostics && this.#variants.has("v11Now")) {
      const time = Date.parse(this.#variants.get("v11Now") ?? "");
      if (Number.isFinite(time)) this.#startTime = time;
    }
    this.#createdAt = performance.now();
    this.#track = 0;
    this.#charging = false;
    this.#batteryPct = 83;
    if (scenario === "shelf" || scenario === "shelf-dragover") this.#files = [...shelfExamples];
    this.#volume = .68;
    this.#muted = false;
    this.#shuffle = scenario === "detail-music";
    this.#repeat = scenario === "detail-music" ? "list" : "none";
    if (scenario === "idle" || scenario === "idle-droplet" || scenario === "idle-media") {
      this.#settings = { ...this.#settings, appearance: { ...this.#settings.appearance,
        idleStyle: scenario === "idle-droplet" ? "droplet" : "glowline" } };
    }
    this.#media = this.#makeTrack();
    if (this.#receive) {
      this.#snapshot(this.#receive);
      this.#examples();
    }
  }

  openSettings(): void { this.#receive?.("openSettings", null); }

  #examples(): void {
    clearTimeout(this.#exampleTimer);
    this.#exampleTimer = window.setTimeout(() => {
      const receive = this.#receive;
      if (!receive) return;
      if (this.#scenario === "charging") {
        this.#charging = true;
        receive("system", this.#system());
      }
      if (this.#scenario === "notif" || this.#scenario === "notif-queue") {
        const items = [
          { appName: "Kalender", title: "Rapat desain", body: "Rapat dimulai dalam 10 menit." },
          { appName: "Teams", title: "Nadia mengirim pesan", body: "Draf sudah siap ditinjau." },
          { appName: "Outlook", title: "Ringkasan mingguan", body: "Laporan minggu ini sudah tersedia." },
        ];
        items.slice(0, this.#scenario === "notif" ? 1 : 3).forEach((item, i) =>
          receive("notify", { ...item, id: String(i), time: this.now(), appIcon: null }));
      }
      if (this.#scenario.startsWith("notif-bloom-")) {
        receive("notify", { id: "bloom:" + this.#createdAt, appName: "WhatsApp", appIcon: null,
          title: "Nadia mengirim pesan", body: "Aku sudah sampai di studio.", time: this.now() });
      }
      if (this.#scenario === "shelf-dragover") {
        this.#drop?.({ type: "enter", paths: ["C:\\Contoh\\Daftar referensi.pdf"],
          position: { x: innerWidth / 2 * devicePixelRatio, y: 6 * devicePixelRatio } });
      }
    }, 300);
  }

  #network(): NetworkStats {
    if (this.#variants.has("offline")) return { downBps: 0, upBps: 0, online: false, kind: null, ssid: null, signalPct: null, now: this.now() };
    return { downBps: 2_480_000, upBps: 186000, online: true, kind: "wifi",
      ssid: "Studio Rumah", signalPct: 82, now: this.now() };
  }

  #snapshot(receive: Receive): void {
    const snapshot: Snapshot = {
      media: this.#media, audio: this.#audio(), system: this.#system(), weather: this.#weather(),
      privacy: { cameraActive: false, micActive: false }, downloads: { active: [] },
      tokens: this.#settings.tokens.enabled ? this.#tokens() : null, settings: this.#scenario === "notif-bloom-custom"
        ? { ...this.#settings, notifications: { ...preferences(this.#settings).notifications, bloomColor: "#C892FA" } }
        : this.#settings,
    };
    for (let seconds = 59; seconds >= 1; seconds--) receive("system", this.#system(snapshot.system!.now - seconds * 1000));
    for (const key of Object.keys(snapshot) as (keyof Snapshot)[]) receive(key, snapshot[key]);
    if (preferences(this.#settings).network.enabled) receive("network", this.#network());
    receive("shelf", this.#files);
  }

  async connect(receive: Receive): Promise<Unsubscribe> {
    this.#receive = receive;
    receive("visibility", { visible: true, reason: "normal" });
    this.#snapshot(receive);
    this.#examples();
    const simulateCharge = (event: Event) => {
      const value = (event as CustomEvent<boolean | { charging: boolean; batteryPct: number }>).detail;
      this.#charging = typeof value === "boolean" ? value : value.charging;
      if (typeof value === "object") this.#batteryPct = value.batteryPct;
      receive("system", this.#system());
    };
    const simulateMixer = (event: Event) => {
      const { id, volume, muted } = (event as CustomEvent<{ id: string; volume: number; muted: boolean }>).detail;
      void this.mixerSet(id, { volume, muted });
    };
    const simulateBeat = (event: Event) => receive("beat", (event as CustomEvent<Feed["beat"]>).detail);
    const simulateNotify = (event: Event) => receive("notify", (event as CustomEvent<NotificationItem>).detail);
    if (this.#diagnostics) {
      window.addEventListener("glass-island:mock-charge", simulateCharge);
      window.addEventListener("glass-island:mock-notify", simulateNotify);
      window.addEventListener("glass-island:mock-beat", simulateBeat);
      window.addEventListener("glass-island:mock-mixer", simulateMixer);
    }
    const system = window.setInterval(() => {
      receive("system", this.#system());
      if (preferences(this.#settings).network.enabled) receive("network", this.#network());
      if (this.#media?.status === "playing") {
        this.#media = this.#sampleMedia();
        receive("media", this.#media);
      }
    }, 1000);
    let audioTimer: number;
    const updateAudio = () => {
      const audio = this.#audio();
      receive("audio", audio);
      audioTimer = window.setTimeout(updateAudio, audio.length ? 250 : 2000);
    };
    updateAudio();
    const tokens = window.setInterval(() => {
      if (this.#settings.tokens.enabled) receive("tokens", this.#tokens());
    }, 60000);
    const weather = window.setInterval(() => receive("weather", this.#weather()), 900000);
    return () => {
      this.#receive = null;
      window.removeEventListener("glass-island:mock-charge", simulateCharge);
      window.removeEventListener("glass-island:mock-notify", simulateNotify);
      window.removeEventListener("glass-island:mock-beat", simulateBeat);
      window.removeEventListener("glass-island:mock-mixer", simulateMixer);
      clearInterval(system);
      clearTimeout(this.#exampleTimer);
      clearTimeout(audioTimer);
      clearInterval(tokens);
      clearInterval(weather);
    };
  }

  async lyricsGet() {
    return this.#variants.get("v10") === "filled" ? [
      { atMs: 0, text: "Cahaya mulai terbit" },
      { atMs: 30_000, text: "Kota perlahan bangun" },
      { atMs: 90_000, text: "Kita pulang sebelum malam" },
    ] : [];
  }

  async clipboardHistoryList(): Promise<ClipboardItem[]> {
    return this.#clipboard.slice(0, this.#settings.clipboard?.maxItems ?? 50);
  }

  async clipboardHistoryAction(action: ClipboardAction, id?: string): Promise<void> {
    const row = this.#clipboard.find(row => row.id === id);
    if (action === "pin" && row) row.pinned = !row.pinned;
    if (action === "remove") this.#clipboard = this.#clipboard.filter(row => row.id !== id);
    if (action === "clear") this.#clipboard = [];
    if (action === "copy") {
      if (!row) throw Error("Entri tidak tersedia");
      this.#restoredClipboard = { text: row.text, imagePng: row.imagePng };
    }
    this.#receive?.("clipboardChange", null);
  }

  async mixerList(): Promise<MixerSession[]> {
    if (this.#diagnostics) console.debug("mixer_list");
    if (this.#variants.get("v10") === "empty") return [];
    return this.#audio().filter(row => row.active).map(row => ({
      id: String(row.pid), displayName: row.displayName, icon: row.icon, volume: row.volume, muted: row.muted,
    }));
  }

  async mixerSet(id: string, change: Partial<Pick<MixerSession, "volume" | "muted">>): Promise<void> {
    const row = this.#audio().find(row => String(row.pid) === id);
    if (row) await this.setAppVolume(row.pid, change.volume ?? row.volume, change.muted ?? row.muted);
  }

  async positionDrag(active: boolean): Promise<void> {
    if (this.#diagnostics) window.dispatchEvent(new CustomEvent("glass-island:mock-position-drag", { detail: active }));
  }

  async mediaControl(action: MediaAction): Promise<void> {
    if (!this.#media) throw new Error("Sesi media tidak tersedia.");
    if (action === "play_pause") {
      this.#media = { ...this.#sampleMedia(), status: this.#media.status === "playing" ? "paused" : "playing" };
    } else if (action === "shuffle_toggle" && this.#media.canShuffle) {
      this.#shuffle = !this.#shuffle;
      this.#media = { ...this.#sampleMedia(), shuffle: this.#shuffle };
    } else if (action === "repeat_cycle" && this.#media.canRepeat) {
      this.#repeat = this.#repeat === "none" ? "list" : this.#repeat === "list" ? "track" : "none";
      this.#media = { ...this.#sampleMedia(), repeat: this.#repeat };
    } else if ((action === "next" && this.#media.canNext) || (action === "prev" && this.#media.canPrev)) {
      this.#track += action === "next" ? 1 : -1;
      this.#media = { ...this.#makeTrack()!, positionMs: 0, status: this.#media.status };
    }
    this.#receive?.("media", this.#media);
    this.#receive?.("audio", this.#audio());
  }

  async mediaSeek(positionMs: number): Promise<void> {
    if (!this.#media?.canSeek) throw new Error("Posisi media tidak bisa digeser.");
    this.#media = { ...this.#sampleMedia(), positionMs: clamp(positionMs, 0, this.#media.durationMs ?? 0) };
    this.#receive?.("media", this.#media);
  }

  async setAppVolume(pid: number, volume: number, muted: boolean): Promise<void> {
    if (!this.#audio().some(session => session.pid === pid)) throw new Error("Sesi audio tidak tersedia.");
    if (pid === 1056) { this.#volume = clamp(volume, 0, 1); this.#muted = muted; }
    else this.#appLevels.set(pid, { volume: clamp(volume, 0, 1), muted });
    this.#receive?.("audio", this.#audio());
  }

  async appsList(): Promise<AppEntry[]> {
    const names = ["Discord", "Orca", "Telegram", "File Explorer", "Spotify", "Notepad", "Kalkulator", "Photos",
      "Edge", "Terminal", "WhatsApp", "Calendar", "Paint", "Clock", "Kamera", "Maps", "OneDrive", "Store",
      "Mail", "OBS Studio", "Firefox", "Visual Studio Code", "PowerShell", "Media Player", "Snipping Tool"];
    this.#apps ??= names.map((name, i) => ({
      id: "mock-app-" + i, name, kind: "lnk" as const, target: "mock:" + name, icon: mockIcon(name, i),
    })).sort((a, b) => a.name.localeCompare(b.name));
    return this.#apps;
  }

  async appLaunch(id: string) {
    if (!(await this.appsList()).some(app => app.id === id)) throw Error("Aplikasi tidak tersedia.");
    if (this.#diagnostics) console.debug("app_launch", { id });
  }

  async audioDevices(): Promise<AudioDevice[]> {
    return ["Speaker (Realtek)", "Headphone Bluetooth", "Monitor HDMI"].slice(0, this.#variants.get("outputs") === "1" ? 1 : 3)
      .map((name, i) => ({ id: "output-" + i, name, isDefault: i === this.#output, kind: "render" }));
  }

  async audioMasterGet(): Promise<MasterAudio> {
    const device = (await this.audioDevices())[this.#output];
    return { deviceId: device.id, deviceName: device.name, ...this.#master };
  }

  async audioMasterSet(change: Partial<Pick<MasterAudio, "volume" | "muted">>) {
    this.#master = { ...this.#master, ...change };
    const state = await this.audioMasterGet();
    this.#receive?.("audioMaster", state);
    return state;
  }

  async audioSetDefault(id: string) {
    const index = (await this.audioDevices()).findIndex(device => device.id === id);
    if (index < 0) throw Error("Output tidak tersedia.");
    this.#output = index;
    const devices = await this.audioDevices();
    this.#receive?.("audioDevices", devices);
    this.#receive?.("audioMaster", await this.audioMasterGet());
    return devices;
  }

  async brightnessGet() { return { supported: !this.#variants.has("noBrightness"), value: this.#brightness }; }
  async brightnessSet(value: number) { this.#brightness = clamp(value, 0, 1); return this.brightnessGet(); }

  async setSettings(settings: Settings): Promise<Settings> {
    localStorage.setItem(storageKey, JSON.stringify(settings));
    this.#settings = settings;
    this.#receive?.("settings", settings);
    this.#receive?.("weather", this.#weather());
    this.#receive?.("tokens", settings.tokens.enabled ? this.#tokens() : null);
    return settings;
  }

  #cancelledFiles = new Set<string>();
  async filePick(_folder: boolean, filters: string[]): Promise<string[]> {
    return ["C:\\Fixture\\example." + (filters[0] ?? "txt")];
  }
  async fileRun(id: string, op: FileOperation, paths: string[], _options: FileOptions, progress: (value: number) => void): Promise<FileResult> {
    for (const value of [15, 55, 95]) {
      await new Promise(resolve => setTimeout(resolve, paths[0].includes("slow-cancel") ? 500 : 110));
      if (this.#cancelledFiles.delete(id)) throw "cancelled";
      progress(value);
    }
    if (paths[0].includes("office-missing")) throw "officeMissing";
    if (paths[0].includes("damaged")) throw "badInput";
    return { path: paths[0] + (op === "compress" ? ".zip" : ".pdf"), before: 10500, after: 6400, kept: false };
  }
  async fileCancel(id: string): Promise<void> { this.#cancelledFiles.add(id); }
  async fileOpen(_path: string, _reveal: boolean): Promise<void> {}
  async fileDiscard(paths: string[]): Promise<number> {
    const log = ((window as unknown as { __giDiscarded?: string[] }).__giDiscarded ??= []);
    log.push(...paths);
    return paths.length;
  }

  async onFileDrop(receive: (event: FileDrop) => void): Promise<Unsubscribe> {
    this.#drop = receive;
    const simulate = (event: Event) => receive((event as CustomEvent<FileDrop>).detail);
    if (this.#diagnostics) window.addEventListener("glass-island:mock-drop", simulate);
    return () => {
      this.#drop = undefined;
      window.removeEventListener("glass-island:mock-drop", simulate);
    };
  }

  #notesKey(): string {
    const key = this.#scenario.startsWith("notes") || this.#scenario === "note-reminder" ? ":" + this.#scenario : "";
    return "glass-island:mock-notes" + key;
  }

  async notesLoad(): Promise<NotesDoc> {
    if (this.#diagnostics && this.#variants.has("hoverNote")) return sampleNotes("notes", this.now());
    const saved = localStorage.getItem(this.#notesKey());
    if (saved) return JSON.parse(saved) as NotesDoc;
    if (this.#diagnostics && this.#variants.get("v11") === "filled") {
      const data = sampleNotes("notes", this.now());
      const note = data.notes[0];
      note.title = "Rencana studio";
      note.remindAt = this.now() + 45 * 60_000;
      note.tasks = [
        { id: "studio-1", text: "Kirim draf desain panel", done: false, remindAt: this.now() + 24 * 60_000, reminded: false },
        { id: "studio-2", text: "Tinjau catatan rapat", done: true, remindAt: this.now() - 2 * 60 * 60_000, reminded: true },
        { id: "studio-3", text: "Susun daftar pengujian", done: false, remindAt: this.now() + 24 * 60 * 60_000, reminded: false },
      ];
      return data;
    }
    if (!this.#variants.has("tasks") && !this.#variants.has("noteCount")) return sampleNotes(this.#scenario, this.now());
    const count = clamp(Number(this.#variants.get("noteCount") ?? this.#variants.get("tasks")) || 0, 0, 50);
    const tasks = clamp(Number(this.#variants.get("tasks")) || 0, 0, 50);
    const timestamp = this.now();
    return { version: 1, updatedAt: timestamp, notes: Array.from({ length: Math.max(count, Number(tasks > 0)) }, (_, i) => ({
      id: "mock-note-" + i, title: "Catatan " + (i + 1), body: "Catatan studio", pinned: false, color: null,
      createdAt: timestamp, updatedAt: timestamp, images: [], remindAt: null, reminded: false,
      tasks: i !== 0 ? [] : Array.from({ length: tasks }, (_, j) => ({ id: "mock-task-" + j, text: "Tugas " + (j + 1), done: false, remindAt: null, reminded: false })),
    })) };
  }

  async notesSave(doc: NotesDoc): Promise<number> {
    const updatedAt = this.now();
    const json = JSON.stringify({ ...doc, updatedAt });
    if (doc.notes.length > maxNotes || new TextEncoder().encode(json).length > 2 * 1024 * 1024) throw Error("Catatan terlalu besar");
    localStorage.setItem(this.#notesKey(), json);
    return updatedAt;
  }

  async notesImagePut(pngBase64: string): Promise<string> {
    if (atob(pngBase64).length > maxImageBytes) throw Error("Ukuran gambar melebihi 5 MB.");
    const id = noteId();
    const url = "data:image/png;base64," + pngBase64;
    this.#noteImages.set(id, url);
    try { localStorage.setItem(noteImageKey + id, url); } catch { /* Keep large fixtures in this session. */ }
    return id;
  }

  async notesImageGet(id: string): Promise<string> {
    if (id === sampleImageId) return sampleImage();
    const url = this.#noteImages.get(id) ?? localStorage.getItem(noteImageKey + id);
    if (!url) throw Error("Gambar tidak ditemukan.");
    return url;
  }

  async notesImageDelete(ids: string[]): Promise<void> {
    for (const id of ids) {
      this.#noteImages.delete(id);
      localStorage.removeItem(noteImageKey + id);
    }
  }

  async clipboardRead(): Promise<ClipboardContent> {
    return this.#restoredClipboard ?? { text: "Referensi rute ke studio.", imagePng: sampleImage().split(",")[1] };
  }

  async notifyAccess(): Promise<NotifyAccess> { return this.#access; }
  async shelfList(): Promise<ShelfItem[]> { return this.#files; }

  async shelfAdd(paths: string[]): Promise<ShelfItem[]> {
    const max = preferences(this.#settings).shelf.maxItems;
    const known = new Set(this.#files.map(item => item.path.toLowerCase()));
    const files: ShelfItem[] = [];
    for (const path of paths) {
      if (known.has(path.toLowerCase())) continue;
      known.add(path.toLowerCase());
      files.push({ id: "mock-file-" + ++this.#fileId, path, name: path.split(/[\\/]/).at(-1) || path, sizeBytes: null,
        isDir: false, icon: null, addedAt: this.now(), exists: true });
    }
    return this.#publishShelf([...files, ...this.#files].slice(0, max));
  }

  async shelfRemove(ids: string[]): Promise<ShelfItem[]> { return this.#publishShelf(this.#files.filter(item => !ids.includes(item.id))); }
  async shelfClear(): Promise<ShelfItem[]> { return this.#publishShelf([]); }

  async shelfStartDrag(ids: string[]): Promise<void> {
    if (!ids.every(id => this.#files.some(item => item.id === id && item.exists))) throw new Error("File tidak ditemukan.");
    if (this.#diagnostics) console.debug("shelf_start_drag", { ids });
  }

  async downloadsOpen(path: string): Promise<void> {
    if (this.#diagnostics) window.dispatchEvent(new CustomEvent("glass-island:mock-download-action", { detail: { action: "open", path } }));
  }

  async downloadsStartDrag(path: string): Promise<void> {
    if (this.#diagnostics) window.dispatchEvent(new CustomEvent("glass-island:mock-download-action", { detail: { action: "drag", path } }));
  }

  async shelfReveal(id: string): Promise<void> {
    if (!this.#files.some(item => item.id === id && item.exists)) throw new Error("File tidak ditemukan.");
    if (this.#diagnostics) console.debug("shelf_reveal", { id });
  }

  #publishShelf(items: ShelfItem[]): ShelfItem[] {
    this.#files = items;
    this.#receive?.("shelf", items);
    return items;
  }

  islandShape(shape: IslandShape): void {
    if (this.#diagnostics) console.debug("island_shape", shape);
  }

  #makeTrack(): MediaState | null {
    const key = this.#scenario.endsWith("-music") || this.#scenario === "idle-media" ? "spotify" : this.#scenario.slice(7);
    if (!(key in tracks)) return null;
    const [sourceKind, sourceName, sourceAppId, accentColor, titles, artist, album] = tracks[key as keyof typeof tracks];
    return {
      sourceKind, sourceName, sourceAppId, accentColor, title: this.#variants.has("longTitle")
        ? titles[Math.abs(this.#track % titles.length)] + " — Rekaman siaran studio dan dokumentasi lengkap dari sesi tengah malam".repeat(8)
        : titles[Math.abs(this.#track % titles.length)],
      artist, album, thumbnail: this.#variants.has("noCover") ? null
        : this.#scenario === "hover-music" || this.#variants.get("v11") === "filled" ? (this.#art ??= mockCover()) : null,
      status: this.#variants.has("paused") ? "paused" : "playing", positionMs: 71000,
      durationMs: sourceKind === "youtube" ? 785000 : 238000, updatedAt: this.now(),
      canPrev: sourceKind !== "youtube", canNext: true, canPlayPause: true,
      shuffle: sourceKind === "youtube" ? null : this.#shuffle, repeat: sourceKind === "youtube" ? null : this.#repeat,
      canSeek: true, canShuffle: sourceKind !== "youtube", canRepeat: sourceKind !== "youtube",
    };
  }

  #sampleMedia(): MediaState {
    const media = this.#media!;
    const positionMs = (media.positionMs ?? 0) + (media.status === "playing" ? this.now() - media.updatedAt : 0);
    return { ...media, positionMs: Math.min(positionMs, media.durationMs ?? Infinity), updatedAt: this.now() };
  }

  #audio(): AudioSession[] {
    if (this.#scenario === "detail-network") {
      return ["System Audio", "Ruang Rapat Daring", "Pemutar Lokal"].map((displayName, index) => ({
        pid: 2000 + index, processName: displayName, displayName, isMediaSource: false,
        peak: .35, active: true, icon: null, volume: .72, muted: false, ...this.#appLevels.get(2000 + index),
      }));
    }
    const step = performance.now() / 360;
    const peak = (offset: number) => 0.22 + Math.abs(Math.sin(step + offset) * Math.cos(step * 0.37 + offset)) * 0.72;
    const media = this.#media;
    if (!media) return [];
    const active = media.status === "playing";
    return [{ pid: 1056, processName: media.sourceAppId, displayName: media.sourceName, isMediaSource: true,
      peak: active && !this.#muted ? peak(1056) * this.#volume : 0, active, icon: null, volume: this.#volume, muted: this.#muted }];
  }

  #system(now = this.now()): SystemStats {
    const step = now / 1700;
    const ramUsedGb = 9.1 + Math.sin(step / 9) * 0.22;
    return {
      now, cpuPct: 16 + Math.sin(step) * 5 + Math.sin(step * 0.36) * 4,
      gpuPct: 8 + Math.sin(step * 0.17) * 2.5, gpuName: "NVIDIA GeForce RTX 4050",
      ramUsedGb, ramTotalGb: 15.7, ramPct: ramUsedGb / 15.7 * 100,
      batteryPct: this.#variants.has("noBattery") ? null : this.#batteryPct, charging: this.#variants.has("noBattery") ? null : this.#charging,
      batteryMinutesLeft: this.#charging || this.#variants.has("noBattery") ? null : 214,
    };
  }

  #weather(): Weather | null {
    if (this.#variants.has("noWeather")) return null;
    const now = this.now();
    const isDay = now < dayStart + 18 * hour;
    const manual = this.#settings.weather.mode === "manual";
    const start = Math.floor(now / hour) * hour;
    return {
      tempC: isDay ? 29.4 : 25.4, apparentC: isDay ? 32.1 : 27.2,
      humidity: isDay ? 76 : 83, windKmh: 9, code: isDay ? 2 : 1,
      description: isDay ? "Cerah berawan" : "Sebagian berawan", isDay,
      lat: (manual ? this.#settings.weather.lat : null) ?? -6.2,
      lon: (manual ? this.#settings.weather.lon : null) ?? 106.8,
      locationName: (manual ? this.#settings.weather.city : null) ?? "Jakarta",
      sunrise: dayStart + 5.46 * hour, sunset: dayStart + 17.86 * hour, fetchedAt: now,
      hourly: Array.from({ length: 12 }, (_, i) => ({
        t: start + (i + 1) * hour,
        tempC: (isDay ? 30 : 25) - Math.round(Math.sin(i / 4) * 4) + (isDay ? 0 : Math.max(0, i - 7)),
        code: i % 7 === 4 ? 61 : i % 3 === 0 ? 1 : 2,
      })),
    };
  }

  #tokens(): TokenReport {
    const now = this.now();
    return {
      date: "2026-11-29", updatedAt: now, burnPerHour: 47820, projectedEndOfDay: Math.round(347400 + 47820 * Math.max(0, (dayStart + 24 * hour - now) / hour)),
      claude: {
        input: 218400, output: 30600, cacheRead: 346200, cacheWrite: 29200, total: 278200,
        estCostUsd: 4.82, requests: 42, byModel: [{ model: "claude-opus-5-5", total: 278200, estCostUsd: 4.82 }],
      },
      codex: {
        input: 266200, cachedInput: 241800, output: 44800, reasoning: 26800, total: 69200,
        estCostUsd: 1.26, sessions: 7,
        limits: {
          primaryPct: 93, primaryWindowMin: 300, primaryResetsAt: now + 2.2 * hour,
          secondaryPct: 72, secondaryWindowMin: 10080, secondaryResetsAt: now + 54 * hour,
        },
      },
    };
  }
}
