import type { Language } from "./i18n";
// Glass Island — kontrak data backend <-> UI (v4, 2026-11-29, [Claude]).
// Sumber kebenaran: CONTRACT.md. Jangan diubah selain oleh Claude.

export type SourceKind = "spotify" | "youtube_music" | "youtube" | "media_player" | "browser" | "other";
export interface MediaBeat { level: number; beat: boolean }
export type PlaybackStatus = "playing" | "paused" | "stopped";

export interface MediaState {
  sourceAppId: string;
  sourceKind: SourceKind;
  sourceName: string;
  title: string;
  artist: string;
  album: string;
  thumbnail: string | null;
  status: PlaybackStatus;
  positionMs: number | null;
  durationMs: number | null;
  updatedAt: number;
  canPrev: boolean;
  canNext: boolean;
  canPlayPause: boolean;
  accentColor: string | null;
  // v2
  shuffle: boolean | null;              // null = sumber tidak melaporkan
  repeat: RepeatMode | null;
  canSeek: boolean;
  canShuffle: boolean;
  canRepeat: boolean;
}

export type RepeatMode = "none" | "track" | "list";

export interface AudioSession {
  pid: number;
  processName: string;
  displayName: string;
  peak: number;
  active: boolean;
  isMediaSource: boolean;
  icon: string | null;
  // v2
  volume: number;   // 0..1, ISimpleAudioVolume sesi aplikasi
  muted: boolean;
}

export interface SystemStats {
  cpuPct: number;
  ramUsedGb: number;
  ramTotalGb: number;
  ramPct: number;
  gpuPct: number | null;
  gpuName: string | null;
  batteryPct: number | null;
  charging: boolean | null;
  batteryMinutesLeft: number | null;
  now: number;
}

export interface WeatherHour { t: number; tempC: number; code: number }

export interface Weather {
  tempC: number;
  apparentC: number | null;
  humidity: number | null;
  windKmh: number | null;
  code: number;
  description: string;
  isDay: boolean;
  lat: number;
  lon: number;
  locationName: string | null;
  sunrise: number | null;
  sunset: number | null;
  hourly: WeatherHour[];
  fetchedAt: number;
}

export interface MixerSession { id: string; displayName: string; icon: string | null; volume: number; muted: boolean }

export interface ModelUsage { model: string; total: number; estCostUsd: number }

export interface ClaudeUsage {
  input: number; output: number; cacheRead: number; cacheWrite: number; total: number;
  estCostUsd: number; requests: number; byModel: ModelUsage[];
}

export interface CodexLimits {
  primaryPct: number | null; primaryWindowMin: number | null; primaryResetsAt: number | null;
  secondaryPct: number | null; secondaryWindowMin: number | null; secondaryResetsAt: number | null;
}

export interface CodexUsage {
  input: number; cachedInput: number; output: number; reasoning: number; total: number;
  estCostUsd: number; sessions: number; limits: CodexLimits | null;
}

export interface TokenReport {
  date: string;
  claude: ClaudeUsage;
  codex: CodexUsage;
  burnPerHour: number;
  projectedEndOfDay: number;
  updatedAt: number;
}

export interface Price { input: number; output: number; cacheRead: number; cacheWrite: number }

export type BowlStyle = "liquid-glass" | "apple-notch" | "titanium";
export type BowlDensity = "clean" | "dense";
export type LayoutMode = "bowl" | "macbook-notch";
// [Diubah oleh Gemini - 2026-12-02] Indikator tengah notch idle yang dapat diatur pengguna (pengganti titik kamera palsu).
export type NotchIdleIndicator = "clock" | "clock-weather" | "weather" | "system" | "notifications" | "none";
export type BloomState = "idle" | "music" | "notif" | "focus" | "task" | "reminder" | "violation" | "low-battery";

export interface Settings {
  voice?: import("./voice").VoicePreferences;
  tokens: { enabled: boolean; claudeDir: string | null; codexDirs: string[]; pricing: Record<string, Price> };
  weather: { mode: "auto" | "manual"; lat: number | null; lon: number | null; city: string | null; units: "metric" | "imperial" };
  appearance: {
    language: Language;
    acrylic: boolean; theme: "auto" | "light" | "dark";
    idleStyle: "glowline" | "droplet";   // v2: bawaan "glowline" (garis bloom reaktif + equalizer musik)
    glowColor: string | null;            // v2: null = otomatis ikut situasi, atau "#RRGGBB"
    scale: number; showSeconds: boolean;
    surface: "glass" | "clear";          // v3: bawaan "glass"; "clear" = transparan
    surfaceOpacity: number;              // v3: 0.1..1, bawaan 0.85 (opasitas latar pulau)
    palette?: "solid" | "mono" | "classic" | "glass"; // v11: Pekat (solid) menjadi bawaan
    // [Diubah oleh Gemini - 2026-12-01] Gaya material mangkok v18 (Notch Liquid Glass bawaan, Apple Notch, Notch Titanium) & kepadatan isi mangkok (Bersih/Padat).
    bowlStyle?: BowlStyle;
    bowlDensity?: BowlDensity;
    layoutMode?: LayoutMode;
    notchStyle?: BowlStyle;
    notchIdleIndicator?: NotchIdleIndicator;
    position?: IslandPosition;
  };
  behavior: {
    autostart: boolean; hideOnFullscreen: boolean; expandOnHover: boolean;
    openMode: "hover" | "drag" | "both"; // v3: bawaan "both" (hover dan/atau tarik garis ke bawah)
  };
  media: { specialSkins: boolean; showGenericAudio: boolean; beatGlow: boolean; lyrics?: boolean; musicMode?: "auto" | "off" }; // v7 musicMode
  // v4 (opsional di tipe agar settings lama tetap valid; backend selalu mengisi bawaan)
  network?: { enabled: boolean; showSsid: boolean };
  notifications?: {
    enabled: boolean; showBody: boolean; mutedApps: string[]; durationSec: number;
    hideWindowsBanners: boolean;
    // v5 (opsional; backend mengisi bawaan)
    bloom?: boolean; bloomColor?: "app" | string; bloomIntensity?: number; appColors?: Record<string, string>;
  };
  timer?: { workMin: number; shortBreakMin: number; longBreakMin: number; cyclesBeforeLong: number; autoStartNext: boolean; sound: boolean };
  reminders?: {
    eyeEnabled: boolean; eyeEveryMin: number; waterEnabled: boolean; waterEveryMin: number;
    prayerEnabled: boolean; prayerMethod: "kemenag"; prayerAlertMin: number;
  };
  shelf?: { maxItems: number };
  notes?: { enabled: boolean; reminderSound: boolean; snoozeMin: number }; // v5
  launcher?: { enabled: boolean; apps: string[]; maxApps: number; showTasks: boolean }; // v6
  guard?: { enabled: boolean; screenTime: boolean; alerts: boolean; quoteKinds: QuoteKind[]; nudgeWhilePending: boolean }; // v7
  // v7.1: isi menu yang dipilih user. tabs = tab detail yang tampil, urutannya = urutan tab ("settings" selalu ada,
  // tidak disimpan di sini). hover = elemen yang tampil di mangkuk hover (jam selalu tampil).
  // Backend hanya menyimpan string [a-z-] unik (maks 32); kunci tak dikenal diabaikan UI.
  clipboard?: { enabled: boolean; maxItems: number };
  menu?: { tabs: MenuTab[]; hover: HoverItem[]; version?: number };
}

export type MenuTab = "clipboard" | "music" | "device" | "control" | "weather" | "tokens" | "focus" | "file" | "convert" | "compress" | "notes" | "streak";
export type HoverItem = "weather" | "device" | "network" | "focus" | "battery" | "launcher" | "tasks" | "note" | "streak";
export const DEFAULT_MENU: NonNullable<Settings["menu"]> = {
  version: 2,
  tabs: ["music", "device", "control", "weather", "tokens", "focus", "file", "convert", "compress", "notes", "streak", "clipboard"],
  hover: ["weather", "device", "network", "focus", "battery", "launcher", "tasks", "note", "streak"],
};

// ---- v7 Anti-PMO ("Streak") ----
export type QuoteKind = "ayat" | "tokoh";
export interface Quote { id: string; kind: QuoteKind; text: string; original: string | null; source: string; author: string | null }
export const ACHIEVEMENTS = [
  "d1", "d3", "d7", "d14", "d21", "d30", "d60", "d90", "d180", "d365",
  "r1", "r10", "r50", "r100", "best",
] as const;
export type AchievementId = (typeof ACHIEVEMENTS)[number];
export interface GuardState {
  streak: { startAt: number; days: number; bestDays: number; resets: number; lastResetAt: number | null };
  achievements: { id: AchievementId; unlockedAt: number | null }[];
  resistedToday: number; resistedTotal: number;
}
// [Diubah oleh Gemini - 2026-12-01] Tambahan aturan ketat 3 tingkat Guard: StrictMode ("warn" | "force_close" | "lock"), PendingOp "lower_strictness", BlockerStatus/BlockerSetArgs.strictMode, GuardAlert.autoClosed & lockUntil.
export type StrictMode = "warn" | "force_close" | "lock";
export type PendingOp = "disable" | "remove_domain" | "remove_keyword" | "default_off" | "auto_close_off" | "lower_strictness" | "uninstall";
export interface PendingChange { id: string; op: PendingOp; value: string | null; requestedAt: number; effectiveAt: number }
export interface BlockerStatus {
  helperInstalled: boolean; enabled: boolean; applied: boolean;
  defaultList: boolean; defaultCount: number;
  autoCloseTab?: boolean;
  strictMode?: StrictMode;
  domains: string[]; keywords: string[];
  pending: PendingChange[];
  dohWarning: string[];
}
export interface GuardAlert { kind: "site" | "keyword"; app: string; match: string; at: number; autoClosed?: boolean; lockUntil?: number }
export interface ScreenTimeDay {
  date: string; totalSec: number; idleExcluded: boolean;
  apps: { exe: string; name: string; icon: string | null; sec: number }[];
  sites: { domain: string; sec: number; blocked: boolean }[];
  hours: number[]; // 24
}
export interface BlockerSetArgs {
  enabled?: boolean; defaultList?: boolean; autoCloseTab?: boolean; strictMode?: StrictMode;
  addDomains?: string[]; removeDomains?: string[]; addKeywords?: string[]; removeKeywords?: string[];
}

// ---- v6 ----
export interface AppEntry { id: string; name: string; kind: "lnk" | "uwp" | "exe"; target: string; icon: string | null }
export interface MasterAudio { deviceId: string; deviceName: string; volume: number; muted: boolean }
export interface AudioDevice { id: string; name: string; isDefault: boolean; kind: "render" }
export interface Brightness { supported: boolean; value: number }

// ---- v5 ----
export interface NoteTask { id: string; text: string; done: boolean; remindAt: number | null; reminded: boolean }
export interface Note {
  id: string; title: string; body: string; pinned: boolean; color: string | null;
  createdAt: number; updatedAt: number; tasks: NoteTask[]; images: string[];
  remindAt: number | null; reminded: boolean;
}
export interface NotesDoc { version: 1; updatedAt: number; notes: Note[] }
export interface ClipboardContent { text: string | null; imagePng: string | null }

// ---- v4 ----
export interface NetworkStats {
  downBps: number; upBps: number; online: boolean;
  kind: "wifi" | "ethernet" | "cellular" | "other" | null;
  ssid: string | null; signalPct: number | null; now: number;
}
export interface NotificationItem { id: string; appName: string; appId?: string | null; appIcon: string | null; title: string; body: string; time: number }
export interface ShelfItem {
  id: string; path: string; name: string; isDir: boolean; sizeBytes: number | null;
  icon: string | null; addedAt: number; exists: boolean;
}
export type NotifyAccess = "allowed" | "denied" | "unspecified" | "unsupported";

export interface IslandVisibility { visible: boolean; reason: "fullscreen" | "user" | "normal" }

export interface PrivacyStatus {
  cameraActive: boolean;
  micActive: boolean;
  cameraApp?: string;
  micApp?: string;
}

export interface DownloadItem {
  name: string;
  path: string;
  bytes: number;
  rateBps: number;
  finished: boolean;
}

export interface DownloadState { active: DownloadItem[] }

export interface SystemHud {
  kind: "volume" | "brightness" | "mute" | "capslock";
  value?: number;
  active?: boolean;
  label?: string;
}

export interface DeviceConnection {
  name: string;
  kind: "bluetooth" | "audio" | "usb";
  batteryPct?: number;
  connected: boolean;
}

export interface StatusRect { x: number; y: number; w: number; h: number }

export interface StatusRegions {
  live?: StatusRect;
  hud?: StatusRect;
  device?: StatusRect;
}

export interface Snapshot {
  media: MediaState | null;
  audio: AudioSession[];
  system: SystemStats | null;
  weather: Weather | null;
  tokens: TokenReport | null;
  settings: Settings;
  privacy: PrivacyStatus;
  downloads: DownloadState;
}

export type IslandPosition = "top-left" | "top-center" | "top-right" | "left-center" | "right-center"
  | "corner-top-left" | "corner-top-right" | "corner-bottom-left" | "corner-bottom-right";
export type IslandAnchor = "top" | "left" | "right" | "top-left" | "top-right" | "bottom-left" | "bottom-right";

// pad (v7.1, opsional): padding region dalam px CSS; tidak diisi = 16 (bayangan panel). Garis idle mengirim 0.
// bowl (v7.1, opsional): true = mangkuk hover yang diam; region backend berbentuk elips yang dipotong pada tepi jendela.
export interface IslandShape {
  x: number; y: number; w: number; h: number; radius: number;
  pad?: number; bowl?: boolean; anchor?: IslandAnchor; ring?: number;
  status?: StatusRegions;
  notchShoulder?: number;
}

export interface BeatVisual {
  shape: IslandShape;
  color: [number, number, number];
  droplet: boolean;
}

export type MediaAction = "play_pause" | "next" | "prev" | "shuffle_toggle" | "repeat_cycle";

export const EVENTS = {
  media: "media://update",
  beat: "media://beat",
  audio: "audio://sessions",
  system: "system://stats",
  weather: "weather://update",
  tokens: "tokens://update",
  settings: "settings://changed",
  visibility: "island://visibility",
  openSettings: "island://open-settings",
  network: "network://stats",   // v4
  notify: "notify://new",       // v4
  audioMaster: "audio://master",  // v6 MasterAudio
  audioDevices: "audio://devices", // v6 AudioDevice[]
  guardState: "guard://state",       // v7 GuardState
  guardAchievement: "guard://achievement", // v7 { id, unlockedAt }
  guardAlert: "guard://alert",       // v7 GuardAlert
  guardBlocker: "guard://blocker",   // v7 BlockerStatus
  clipboardChange: "clipboard://changed",
  hud: "system://hud",
  deviceConnection: "device://connected",
  privacy: "privacy://status",
  downloads: "downloads://state",
  shelf: "shelf://changed",     // v4 // payload null; dari menu tray "Pengaturan" (v1.1)
} as const;

export const COMMANDS = {
  snapshot: "get_snapshot",
  mediaControl: "media_control",
  mediaSeek: "media_seek",          // v2 { positionMs }
  setAppVolume: "set_app_volume",
  notifyAccess: "notify_access",      // v4 -> NotifyAccess
  shelfList: "shelf_list",            // v4 -> ShelfItem[]
  shelfAdd: "shelf_add",              // v4 { paths } -> ShelfItem[]
  shelfRemove: "shelf_remove",        // v4 { ids } -> ShelfItem[]
  shelfClear: "shelf_clear",          // v4 -> ShelfItem[]
  shelfStartDrag: "shelf_start_drag", // v4 { ids }
  downloadsOpen: "downloads_open",
  downloadsStartDrag: "downloads_start_drag",
  notesLoad: "notes_load",            // v5 -> NotesDoc
  notesSave: "notes_save",            // v5 { doc } -> number
  notesImagePut: "notes_image_put",   // v5 { pngBase64 } -> id
  notesImageGet: "notes_image_get",   // v5 { id } -> data URL
  notesImageDelete: "notes_image_delete", // v5 { ids }
  clipboardRead: "clipboard_read",
  clipboardHistoryList: "clipboard_history_list",
  clipboardHistoryAction: "clipboard_history_action",
  lyricsGet: "lyrics_get",
  mixerList: "mixer_list",
  mixerSet: "mixer_set",
  positionDrag: "position_drag",
  beatVisual: "beat_visual",
  appsList: "apps_list",              // v6 { refresh? } -> AppEntry[]
  appLaunch: "app_launch",            // v6 { id }
  audioMasterGet: "audio_master_get", // v6 -> MasterAudio
  audioMasterSet: "audio_master_set", // v6 { volume?, muted? } -> MasterAudio
  audioDevices: "audio_devices",      // v6 -> AudioDevice[]
  audioSetDefault: "audio_set_default", // v6 { id } -> AudioDevice[]
  brightnessGet: "brightness_get",    // v6 -> Brightness
  brightnessSet: "brightness_set",    // v6 { value } -> Brightness    // v5 -> ClipboardContent
  guardState: "guard_state",          // v7 -> GuardState
  guardSetStart: "guard_set_start",   // v7 { startAt } -> GuardState
  guardReset: "guard_reset",          // v7 {} -> GuardState
  guardResisted: "guard_resisted",    // v7 -> GuardState
  blockerStatus: "guard_blocker_status",       // v7 -> BlockerStatus
  blockerInstall: "guard_blocker_install",     // v7 -> BlockerStatus (UAC sekali; error "uac_denied")
  blockerUninstall: "guard_blocker_uninstall", // v7 -> BlockerStatus
  blockerSet: "guard_blocker_set",             // v7 BlockerSetArgs -> BlockerStatus
  pendingCancel: "guard_pending_cancel",       // v7 { id } -> BlockerStatus
  screentimeGet: "screentime_get",             // v7 { date?, days? } -> ScreenTimeDay[]
  guardCloseTab: "guard_close_tab",            // v7 -> boolean
  shelfReveal: "shelf_reveal",        // v4 { id }   // v2 { pid, volume (0..1), muted }
  islandShape: "island_shape",
  getSettings: "get_settings",
  setSettings: "set_settings",
  openExternal: "open_external",
  quit: "quit_app",
} as const;

export const WINDOW = { width: 760, height: 460 } as const;
