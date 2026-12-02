// [Diubah oleh Gemini - 2026-12-01] Muat malas modul panel berat (settings, notes, clipboard, focus-sound, file-tools, streak quotes) & katalog i18n non-aktif untuk diet RAM v16.
import { t, th, currentLanguage, ensureLanguage, hasLanguage, normalizeLanguage, setLanguage, type Language } from "./i18n";
import "./styles.css";
import "./v6.css";
import "./v7.css";
import "./v7.1.css";
import "./v8.css";
import "./v9.css";
import "./v10.css";
import "./v11.css";
import "./v13a.css";
import "./v13b.css";
import "./v17.css";
import "./v18.css";
import "./v19.css";
import "./voice.css";
import "./notch.css";
import { latestVoice, paintHomeVoice, syncMockVoice, voiceError, voicePreferences, watchMainVoice } from "./voice";
import { invoke } from "@tauri-apps/api/core";
import { Planner } from "./planner";
import { dayStamp, localDay } from "./calendar-date";
import type { AgendaEntry, NoteLink } from "./schedule";
import { prayerTimes } from "./prayer";
import type { mountClipboard as MountClipboard } from "./clipboard-history";
import type { FocusSound } from "./focus-sound";
import { LyricsView } from "./lyrics";
import { PositionDrag } from "./position-drag";
import { BeatGlow } from "./beat-glow";
import { Notifications, notificationStack, paintNotificationTimes } from "./notifications";
import { MusicMode } from "./music-mode";
import { StreakUi } from "./streak";
import { mockGuardFor, nativeGuard } from "./guard-transport";
import type { GuardReceive } from "./guard-api";
import { achievementNames, defaultGuard } from "./guard-meta";
import { DeviceControls } from "./controls";
import { chargeStatus, resolveLiveStatus } from "./live-status";
import { EdgeStatusView } from "./status-ui";
import { QuickMirror } from "./quick-mirror";
import { paintDownloads } from "./downloads-ui";
import { launcherMarkup, pendingTaskCount } from "./launcher";
import { pageOf } from "./paging";
import { Activities, activityMarkup, type Activity } from "./activity";
import { Bloom, notificationColor } from "./bloom";
import { Chime } from "./chime";
import { finishNoteReminder, pendingNoteReminders, reminderId, reminderStatus, reminderTarget } from "./note-reminders";
import type { mountNotes as MountNotes } from "./notes";
import { NotesStore } from "./notes-store";
import { NoteOverlays } from "./note-overlays";
import { renderNetwork } from "./device-network";
import { Focus } from "./focus";
import { appKey, preferences } from "./preferences";
import { Reminders } from "./reminders";
import type { FileTools } from "./file-tools";
import { dropMarkup, paintDropTargets } from "./file-drop-ui";
import { routeDrop } from "./file-drop";
import { renderShelf } from "./shelf";
import { clamp, clock, escape, percent, position, temperature } from "./format";
import { glowColor, layoutPosition, normalizeAppearance, normalizeBowlDensity, normalizeBowlStyle, normalizeLayoutMode, normalizeNotchIdleIndicator, normalizeNotchStyle, resolveBloomSignal, sourcePeak, sourceSession, type SurfaceAppearance } from "./appearance";
import { backend, mock, mockMeta, publishBeatVisual, type Feed, type FileDrop, type Receive } from "./backend";
import type { AppEntry, AudioDevice, BeatVisual, DeviceConnection, HoverItem, IslandShape, MasterAudio, MediaAction, MediaState, NetworkStats, NotificationItem, ShelfItem, Snapshot, SystemHud, SystemStats, Settings } from "./contract";
import { hoverMarkup, updateHoverDevice, updateHoverNetwork, updateHoverTime, updateHoverWeather } from "./hover";
import { adjustMarquee, renderMedia, updateMedia, updateRange } from "./media";
import { defaultSettings } from "./default-settings";
import type { Scenario } from "./mock";
import { batteryIcon, icon } from "./icons";
import { islandMenu } from "./menu";
import { pillarFor, pillarTabs, renderCurrent, renderDevice, renderDeviceAudio, renderForecast, renderPanel, renderPillars, renderTabs, renderTokens, tabs as tabMetadata, type Pillar, type Sample, type Tab } from "./panel";
import type { SettingsCategory } from "./settings";
import { anchorFor, bowlArcOverlay, dropZone, edgeGap, frameInterval, glass, hoverWidth, inwardDistance, IslandMorph, mockBeatArc, onIdleLine, pullThresholds, type View } from "./shape";
import { bindSpotlight } from "./spotlight";
import { motionDuration, motionEasing } from "./interaction-motion";
import { insideNotch, notchHover, notchOverlay, notchToastRow, notchWingsWidth, renderNotchIndicator } from "./notch";

const initialDefaults = defaultSettings();
setLanguage(initialDefaults.appearance.language);
// [Diubah oleh Gemini - 2026-12-01] Inisialisasi sinkron tanpa top-level await; bila bahasa awal id belum termuat, muat malas lalu segarkan UI.
const mockGuard = mockGuardFor(mock?.now.bind(mock));

type SettingsBundle = typeof import("./settings-bundle");
let settingsBundle: SettingsBundle | undefined;
let settingsBundleLoading: Promise<SettingsBundle> | undefined;
function loadSettingsBundle(): Promise<SettingsBundle> {
  if (settingsBundle) return Promise.resolve(settingsBundle);
  settingsBundleLoading ??= import("./settings-bundle").then(mod => (settingsBundle = mod));
  return settingsBundleLoading;
}

let notesMod: typeof import("./notes") | undefined;
let notesModLoading: Promise<typeof import("./notes")> | undefined;
function loadNotesMod(): Promise<typeof import("./notes")> {
  if (notesMod) return Promise.resolve(notesMod);
  notesModLoading ??= import("./notes").then(mod => (notesMod = mod));
  return notesModLoading;
}

let clipboardMod: typeof import("./clipboard-history") | undefined;
let clipboardModLoading: Promise<typeof import("./clipboard-history")> | undefined;
function loadClipboardMod(): Promise<typeof import("./clipboard-history")> {
  if (clipboardMod) return Promise.resolve(clipboardMod);
  clipboardModLoading ??= import("./clipboard-history").then(mod => (clipboardMod = mod));
  return clipboardModLoading;
}

let focusSound: FocusSound | undefined;
let focusSoundLoading: Promise<FocusSound> | undefined;
function loadFocusSound(): Promise<FocusSound> {
  if (focusSound) return Promise.resolve(focusSound);
  focusSoundLoading ??= import("./focus-sound").then(mod => (focusSound = new mod.FocusSound()));
  return focusSoundLoading;
}

let fileTools: FileTools | undefined;
let fileToolsLoading: Promise<FileTools> | undefined;
function loadFileTools(): Promise<FileTools> {
  if (fileTools) return Promise.resolve(fileTools);
  fileToolsLoading ??= import("./file-tools").then(mod => {
    fileTools = new mod.FileTools(backend, () => {
      if (view === "detail" && (tab === "convert" || tab === "compress")) syncView();
    });
    return fileTools;
  });
  return fileToolsLoading;
}

const root = document.querySelector<HTMLDivElement>("#app")!;
// [Diubah oleh Gemini - 2026-12-01] Garis bloom idle bersih tanpa spektrum equalizer vertikal (memanjang otomatis mengikuti beat musik + warna sampul lagu).
root.innerHTML = `<main id="island" aria-label="${th("drop_panels")}"><div class="notch-backdrop" aria-hidden="true"></div>${glass}${mock ? mockBeatArc : ""}<span class="idle-glow" aria-hidden="true"></span>${mock ? '<span class="beat-line" aria-hidden="true"></span>' : ""}<span class="notification-dot" aria-hidden="true" hidden></span><span class="bloom-layer" aria-hidden="true"></span><span class="focus-line" aria-hidden="true"><i></i></span><span class="shelf-dot" aria-hidden="true"></span><div class="island-surface"></div>${bowlArcOverlay}${notchOverlay}<div class="live-layer" hidden></div><div class="charge-layer" hidden></div></main>
  <div id="announcement" role="status" aria-live="polite" class="sr-only"></div>`;
const host = root.querySelector<HTMLElement>("#island")!;
const surface = host.querySelector<HTMLElement>(".island-surface")!;
const liveLayer = host.querySelector<HTMLElement>(".live-layer")!;
const chargeLayer = host.querySelector<HTMLElement>(".charge-layer")!;
const focusLine = host.querySelector<HTMLElement>(".focus-line > i")!;
const shelfDot = host.querySelector<HTMLElement>(".shelf-dot")!;
const announcement = root.querySelector<HTMLElement>("#announcement")!;
const isNotch = () => host.dataset.layoutMode === "macbook-notch";
const hoverPanel = ".bowl, .notch-overview";
// [Claude 2026-11-30] Kembali ke IslandMorph: hover = mangkuk setengah lingkaran v6 (lebih kecil), detail = ukuran isi.
let beatShape: IslandShape | undefined;
let beatVisualKey: string | undefined;
let islandRegionKey = "";
const edgeStatus = new EdgeStatusView(host, () => {
  if (isNotch()) queueMicrotask(() => sizeNotch(true));
  else if (beatShape) publishIslandRegion(beatShape);
});

function publishIslandRegion(shape: IslandShape): void {
  let status = edgeStatus.regions(shape);
  const toastTop = shape.h - Number(host.dataset.notchToasts || 0);
  const liveSpace = Number(host.dataset.notchLiveSpace || 0);
  if (shape.notchShoulder && liveSpace && !liveLayer.hidden) {
    liveLayer.style.setProperty("--notch-live-top", `${toastTop}px`);
  }
  if (shape.notchShoulder && charging && (view === "charge" || view === "hover" || view === "detail")) {
    const y = view === "charge" ? 8 : toastTop + liveSpace;
    chargeLayer.style.setProperty("--notch-charge-top", `${y}px`);
    status = { ...status, live: { x: shape.x + (shape.w - 224) / 2, y, w: 224, h: 36 } };
  }
  const region = status ? { ...shape, status } : shape;
  const key = JSON.stringify(region);
  if (islandRegionKey === key) return;
  islandRegionKey = key;
  backend.islandShape(region);
}

const morph = new IslandMorph(host, surface, shape => {
  beatShape = shape;
  publishIslandRegion(shape);
  if (!mock) queueMicrotask(syncBeatVisual);
});
const musicMode = new MusicMode({ getItem: key => localStorage.getItem(key), setItem: (key, value) => localStorage.setItem(key, value), removeItem: key => localStorage.removeItem(key) });
const guardOptions = () => ({ ...defaultGuard, ...data.settings.guard });
const guard = new StreakUi(mockGuard ?? nativeGuard, mockGuard?.now ?? Date.now, guardOptions, () => {
  if (view === "detail" || view === "hover") syncView();
});
let paintBlocker: (() => void) | undefined;
const refreshSpotlight = bindSpotlight(host);
const theme = matchMedia("(prefers-color-scheme: light)");
const reducedMotion = matchMedia("(prefers-reduced-motion: reduce)");
const bloom = new Bloom(host.querySelector(".bloom-layer")!, reducedMotion);
const noteChime = new Chime();
const beatGlow = mock ? new BeatGlow() : null;
const beatLine = host.querySelector<HTMLElement>(".beat-line")!;
const beatArc = host.querySelector<SVGElement>(".beat-arc")!;
const notifications = new Notifications();
const notificationDot = host.querySelector<HTMLElement>(".notification-dot")!;

const data: Snapshot = {
  media: null, audio: [], system: null, weather: null, tokens: null, settings: initialDefaults,
  privacy: { cameraActive: false, micActive: false }, downloads: { active: [] },
};
const controls = new DeviceControls(backend);
const quickMirror = new QuickMirror(paintLiveStatus);
let clipboardPanel: ReturnType<typeof MountClipboard> | undefined;
let contentWidth = 432;
let contentHeight = 116;
let hoverHeight = 136;
let appEntries: AppEntry[] = [];
let appsLoaded = false;
let appsLoading: Promise<AppEntry[]> | undefined;
let launcherRevision = 0;
let taskCount = 0;
let taskFilter = false;
// [Diubah oleh Gemini - 2026-11-29] Kategori Settings tujuan saat dibuka dari CTA "Tambah shortcut".
let languageWrites = Promise.resolve();
let settingsCategory: SettingsCategory = "behavior";
let shelfPage = 0;
let downloadsPage = 0;
let showEmptyDownloads = false;
let tipShown = false;
try { tipShown = localStorage.getItem("glass-island:opening-tip") === "seen"; } catch { /* Session fallback. */ }
const panelSize = new ResizeObserver(entries => {
  for (const { target } of entries) {
    if (!surface.contains(target)) continue;
    if (target instanceof HTMLElement && target.matches(".detail-tabs")) {
      const current = target.querySelector<HTMLElement>("[aria-current=true]");
      if (current) revealStripItem(target, current);
      updateTabOverflow(target);
    } else if (view === "detail" || view === "hover") sizeOpenSurface();
  }
});
const now = () => mock?.now() ?? Date.now();
const lyrics = new LyricsView(backend, now);
const positionDrag = new PositionDrag(root, host, backend, async position => {
  const saved = await backend.setSettings({ ...data.settings, appearance: { ...data.settings.appearance, position } });
  receive("settings", saved);
}, () => close(), () => { announcement.textContent = t("could_not_move_drop_panels"); });
let prefs = preferences(data.settings);
let network: NetworkStats | null = null;
let shelf: ShelfItem[] = [];
let shelfRevision = 0;
let shelfError = "";
let shelfQueue = Promise.resolve();
let dragOver = false;
let draggedPaths: string[] = [];
let dropPoint: { x: number; y: number } | undefined;
let shelfDrag: ({ id: string } | { path: string }) & { pointer: number; x: number; y: number } | undefined;
let charging = false;
let chargeTimer = 0;
let notifyPending = false;
let liveItem: Activity | undefined;
let liveBody = true;
let livePending = 0;
let liveSnooze = 0;
let noteStartedAt = now();
let notesPanel: ReturnType<typeof MountNotes> | undefined;
const notes = new NotesStore(backend, notesChanged, now);
const overlays = mock ? undefined : new NoteOverlays(notes, () => host.dataset.theme === "light" ? "light" : "dark", now);
let celebrationTimer = 0;
function celebrate(name: string): void {
  const existing = host.querySelector(".guard-celebration");
  existing?.remove();
  clearTimeout(celebrationTimer);
  if (view !== "detail" && view !== "hover") {
    activities.add({ id: "guard-achievement:" + name, glyph: "spark", title: name, body: "", accent: "#C39161" });
    return;
  }
  const badge = document.createElement("div");
  badge.className = "guard-celebration";
  badge.setAttribute("role", "status");
  badge.textContent = existing ? existing.textContent + " · " + name : name;
  host.append(badge);
  celebrationTimer = window.setTimeout(() => badge.remove(), 1700);
}
let focusDirty = false;
let focusDate = "";
let prayerMarkup = "";
let deviceAudio = "";
let deviceNetwork = "";
const activities = new Activities(item => item.notification ? Math.max(1, prefs.notifications.durationSec) * 1000
  : item.id.startsWith("guard-achievement:") ? 1700 : item.reminder || item.noteReminder ? 20000 : 7000, () => queueMicrotask(syncView));
const focus = new Focus(() => prefs.timer, (title, body) =>
  activities.add({ id: "focus:" + now(), glyph: "timer", title, body }), mock ? "Asia/Jakarta" : undefined);
const reminders = new Reminders(!!mock, item => activities.add(item));
const focusNow = () => Date.now();
const zone = mock ? "Asia/Jakarta" : undefined;
const pauseWindow = 5 * 60 * 1000;
let pausedAt: number | null = null;
let view: View | "drag" | undefined;
let tab: Tab = "home";
let linkedTab: Tab | undefined;
let fullLyrics = false;
let upcomingAt: number | undefined;
let prayerAgendaKey = "";
let prayerAgenda: AgendaEntry[] = [];
let autoHidePending = false;
const planner = new Planner({
  notes, now, jakarta: !!mock,
  notesEnabled: () => prefs.notes.enabled,
  autoHide: () => data.settings.behavior.hideOnFullscreen,
  clipboardAvailable: () => availableTabs().includes("clipboard"),
  shortcutTabs: () => availableTabs(visibleMedia(), false),
  pinNote: id => { void openNoteOverlay(id).catch(error => {
    console.error(error);
    announcement.textContent = t("could_not_connect_to_sticky_note");
  }); },
  openNote: openAgendaNote,
  supplemental: supplementalAgenda,
  moveReminder: (kind, at) => reminders.reschedule(kind, at, now()),
});
let drawnTab: Tab | undefined;
let bowlAvailability = "";
let detail = false;
let mouseInside = false;
let visible = true;
let hovered = false;
let hoverLatched = false;
let hoverBlocked = false;
let entering = 0;
let leaving = 0;
let preview: SurfaceAppearance | undefined;
let pull: { id: number; x: number; y: number; distance: number; kind: "line" | "bowl" | "detail" } | undefined;
let pullFrame = 0;
let lastPullFrame = -Infinity;
let focusNext = false;
let pendingGuardAlertFocus = false;
let history: Sample[] = [];
let mediaFields: unknown[] = [];
let mediaBusy = false;
let volumeQueue = Promise.resolve();
let seekQueue = Promise.resolve();
let panelAvailability = "";
let lastNotifAccent: string | null = null;
const lastPillarTab = new Map<Pillar, Tab>();
let lastActivePillar: Pillar = "now";
let lastDrawnPillar: Pillar | null = null;
const updates = new Set<keyof Feed | "charging">();
const pendingRanges = new Map<HTMLInputElement, number>();

function visibleMedia(): MediaState | null {
  const media = data.media;
  return media?.status === "playing"
    || (media?.status === "paused" && pausedAt !== null && now() - pausedAt < pauseWindow) ? media : null;
}

function automaticMedia(): MediaState | null {
  const media = visibleMedia();
  return media && musicMode.shows(media, data.settings.media.musicMode) ? media : null;
}

// [Claude 2026-11-30] Titik tengah pulau mengikuti posisi (kiri/tengah/kanan), bukan selalu tengah jendela.
function islandCenterX(): number {
  const position = host.dataset.position;
  if (isNotch()) return host.offsetLeft + host.offsetWidth / 2;
  const half = 110; // setengah garis idle 220 px
  return position === "top-left" ? edgeGap + half : position === "top-right" ? innerWidth - edgeGap - half : innerWidth / 2;
}

// [Claude 2026-11-30] Roda mouse menggeser baris tab dan baris shortcut ke samping.
host.addEventListener("wheel", event => {
  const strip = (event.target as Element).closest<HTMLElement>(".detail-tabs, .settings-nav, .bowl-launcher .launcher-grid");
  if (!strip || Math.abs(event.deltaY) <= Math.abs(event.deltaX) || strip.scrollWidth <= strip.clientWidth) return;
  event.preventDefault();
  strip.scrollLeft += event.deltaY;
}, { passive: false });

function availableTabs(media = visibleMedia(), includeLinked = true): Tab[] {
  const tabs = islandMenu(data.settings.menu).tabs.filter(key => {
    if (key === "music") return !!media;
    if (key === "tokens") return data.settings.tokens.enabled;
    if (key === "notes") return prefs.notes.enabled;
    if (key === "clipboard") return data.settings.clipboard?.enabled !== false;
    if (key === "streak") return guardOptions().enabled;
    return true;
  });
  const result: Tab[] = ["home", ...tabs];
  result.splice(Math.max(1, result.indexOf("music") + 1), 0,
    ...(prefs.notes.enabled ? ["todo" as const] : []), "calendar",
    ...(guardOptions().enabled && guardOptions().screenTime ? ["screentime" as const] : []));
  if (includeLinked && linkedTab && !result.includes(linkedTab)) result.push(linkedTab);
  return [...result, "settings"];
}

function availableHover(): HoverItem[] {
  return islandMenu(data.settings.menu).hover.filter(item => {
    if (item === "network") return prefs.network.enabled;
    if (item === "launcher") return prefs.launcher.enabled;
    if (item === "tasks") return prefs.launcher.showTasks && prefs.notes.enabled;
    if (item === "note") return prefs.notes.enabled;
    if (item === "streak") return guardOptions().enabled;
    return true;
  });
}

function firstTab(): Tab { return availableTabs()[0]; }

function sizeOpenSurface(settle = false): void {
  const scale = data.settings.appearance.scale;
  if (view === "hover") {
    const bowl = surface.querySelector<HTMLElement>(hoverPanel);
    if (!bowl) return;
    if (isNotch()) {
      bowl.style.width = `${Math.min(notchHover.w, innerWidth - edgeGap * 2)}px`;
      hoverHeight = host.dataset.bowlDensity === "dense" ? notchHover.dense : notchHover.clean;
    } else if (host.dataset.anchor === "top") {
      bowl.style.width = `${Math.min(hoverWidth(scale), innerWidth - edgeGap * 2)}px`;
      hoverHeight = Math.ceil(bowl.offsetHeight) + 1;
    } else {
      bowl.style.removeProperty("width");
    }
    morph.move("hover", scale, false, contentHeight, hoverHeight, contentWidth, settle);
    return;
  }
  const layout = surface.querySelector<HTMLElement>(".panel");
  if (!layout || view !== "detail") return;
  const width = Math.ceil(layout.offsetWidth);
  const height = Math.ceil(layout.offsetHeight) + 1;
  if (!width || !height) return;
  contentWidth = width;
  contentHeight = height;
  morph.move("detail", scale, false, contentHeight, hoverHeight, contentWidth, settle);
}

function sizeNotch(settle = false): void {
  if (!isNotch() || !view || positionDrag.active || view === "drag") return;
  const expanded = view === "detail" || view === "hover";
  const liveSpace = expanded && !liveLayer.hidden ? 62 : 0;
  const withCharge = charging && expanded;
  const toastSpace = String(liveSpace + (edgeStatus.notchToastCount + Number(withCharge)) * notchToastRow);
  if (host.dataset.notchToasts !== toastSpace) {
    host.dataset.notchToasts = toastSpace;
    host.style.setProperty("--notch-toast-space", toastSpace + "px");
    settle = true;
  }
  if (host.dataset.notchLiveSpace !== String(liveSpace)) host.dataset.notchLiveSpace = String(liveSpace);
  if (view === "hover" || view === "detail") sizeOpenSurface(settle);
  else morph.move(view, data.settings.appearance.scale, false, contentHeight, hoverHeight, contentWidth, settle);
  // In charge transitions the contour may already have this size.
  if (beatShape) publishIslandRegion(beatShape);
}

function applyAppearance(): void {
  const { theme: setting, idleStyle } = data.settings.appearance;
  host.dataset.theme = setting === "auto" ? (theme.matches ? "light" : "dark") : setting;
  overlays?.sync();
  host.dataset.acrylic = "false";
  host.dataset.palette = preview?.palette ?? data.settings.appearance.palette ?? "solid";
  host.dataset.layoutMode = normalizeLayoutMode(preview?.layoutMode ?? data.settings.appearance.layoutMode);
  host.dataset.bowlStyle = isNotch()
    ? normalizeNotchStyle(preview?.notchStyle ?? data.settings.appearance.notchStyle)
    : normalizeBowlStyle(preview?.bowlStyle ?? data.settings.appearance.bowlStyle);
  host.dataset.notchIndicator = normalizeNotchIdleIndicator(preview?.notchIdleIndicator ?? data.settings.appearance.notchIdleIndicator);
  host.dataset.bowlDensity = normalizeBowlDensity(preview?.bowlDensity ?? data.settings.appearance.bowlDensity);
  host.dataset.position = layoutPosition(data.settings.appearance.position, normalizeLayoutMode(host.dataset.layoutMode));
  const anchor = anchorFor(host.dataset.position);
  host.dataset.anchor = anchor;
  host.dataset.idleStyle = isNotch() ? "notch" : anchor === "top" ? idleStyle : "glowline";
  host.dataset.openMode = data.settings.behavior.openMode;
  host.style.setProperty("--ui-grow", String((data.settings.appearance.scale - 1) * 2));
  const { surface, surfaceOpacity } = preview ?? data.settings.appearance;
  host.dataset.surface = surface;
  host.style.setProperty("--surface-opacity", String(surfaceOpacity));
}

function currentGlow(media = visibleMedia()): string {
  const custom = mock?.glowOverride ?? data.settings.appearance.glowColor;
  if (!custom && !media && host.dataset.palette === "mono" && (data.system?.batteryPct ?? 100) >= 15) {
    return host.dataset.theme === "light" ? "#6f747a" : "#bbc0c5";
  }
  return glowColor(custom, media, data.system);
}

// [Diubah oleh Gemini - 2026-12-01] Garis bloom reaktif lintas kondisi (warna sampul lagu + garis memanjang beat, tanpa spektrum vertikal) + progres lengkung paralel mangkok.
function paintGlow(media: MediaState | null): void {
  const activeActivity = activities.current;
  const unreadCount = notifications.unreadCount(notificationAllowed);
  const liveNotificationAccent = activeActivity?.notification
    ? (activeActivity.accent ?? lastNotifAccent ?? "#38BDF8") : null;
  const unreadNotificationAccent = unreadCount > 0 ? (lastNotifAccent ?? "#38BDF8") : null;
  const reminderAccent = activeActivity && (activeActivity.reminder || activeActivity.noteReminder || activeActivity.prayer)
    ? (activeActivity.accent ?? "#38BDF8") : null;
  const activeMedia = media ?? (view === "detail" && tab === "music" ? visibleMedia() : null);
  const monochromeNeutral = host.dataset.palette === "mono"
    ? (host.dataset.theme === "light" ? "#6f747a" : "#bbc0c5") : null;
  const custom = mock?.glowOverride ?? data.settings.appearance.glowColor;
  const signal = resolveBloomSignal({
    custom: isNotch() ? null : custom,
    media: activeMedia,
    system: data.system,
    violation: Boolean(guard.alert),
    notificationColor: liveNotificationAccent,
    unreadNotificationColor: isNotch() && activeMedia ? null : unreadNotificationAccent,
    reminderColor: reminderAccent,
    focusActive: focus.running,
    pendingTasks: taskCount,
    monochromeNeutral,
  });
  const beatActive = String(signal.beatReactive && data.settings.media.beatGlow !== false && !reducedMotion.matches);
  const pulse = String(data.settings.appearance.palette === "classic" && view === "hover" && !media && !reducedMotion.matches ? sourcePeak(data.audio) : 0);
  if (host.dataset.glowState !== signal.state) host.dataset.glowState = signal.state;
  if (host.dataset.beatActive !== beatActive) host.dataset.beatActive = beatActive;
  const accent = isNotch() && signal.state === "idle" && custom ? custom : signal.color;
  if (host.style.getPropertyValue("--glow") !== accent) host.style.setProperty("--glow", accent);
  if (host.style.getPropertyValue("--pulse") !== pulse) host.style.setProperty("--pulse", pulse);
  let bowlProgress = 0;
  if (activeMedia?.durationMs) {
    const pos = position(activeMedia, now());
    if (pos !== null) bowlProgress = clamp(pos / activeMedia.durationMs, 0, 1);
  } else if (focus.running) {
    bowlProgress = clamp(focus.display(focusNow()).progress, 0, 1);
  }
  const progressText = bowlProgress.toFixed(3);
  if (host.style.getPropertyValue("--bowl-progress") !== progressText) host.style.setProperty("--bowl-progress", progressText);
  const hasProgress = bowlProgress > 0.002;
  if (host.hasAttribute("data-bowl-progress") !== hasProgress) host.toggleAttribute("data-bowl-progress", hasProgress);
  host.toggleAttribute("data-notch-playing", isNotch() && activeMedia?.status === "playing");
  syncBeatVisual();
}

function coordinates(): { lat: number; lon: number } | null {
  const { lat, lon, mode } = data.settings.weather;
  if (mode === "manual" && lat !== null && lon !== null) return { lat, lon };
  return data.weather;
}

function supplementalAgenda(date: string): AgendaEntry[] {
  const entries: AgendaEntry[] = reminders.upcoming().map(({ kind, at, title }) =>
    ({ kind: "reminder", reminder: kind, at, title }));
  for (const [date, count] of Object.entries(focus.sessions())) {
    entries.push({ kind: "focus", date, title: t("focus_completed", { count }) });
  }
  if (guardOptions().enabled && guard.state) {
    const { streak, achievements } = guard.state;
    for (const item of achievements) {
      if (item.unlockedAt !== null) entries.push({ kind: "streak", at: item.unlockedAt, title: achievementNames[item.id] });
    }
    if (streak.lastResetAt !== null) entries.push({ kind: "streak", at: streak.lastResetAt, title: t("streak_restarted") });
    if (streak.startAt > 0) entries.push({ kind: "streak", date: localDay(now(), zone), title: t("streak_announcement", { count: streak.days }) });
  }
  const coords = prefs.reminders.prayerEnabled ? coordinates() : null;
  if (coords) {
    const key = [currentLanguage(), date, coords.lat, coords.lon].join("/");
    if (prayerAgendaKey !== key) {
      prayerAgendaKey = key;
      prayerAgenda = prayerTimes(dayStamp(date), coords.lat, coords.lon).flatMap(item =>
        item.time === null ? [] : [{ kind: "prayer", at: item.time, title: item.name }]);
    }
    entries.push(...prayerAgenda);
  }
  return entries;
}

function openAgendaNote(target: NoteLink): void {
  if (!prefs.notes.enabled) return;
  taskFilter = false;
  open("notes", false, true);
  notesPanel?.openTarget(target);
}

function notificationAllowed(item: Pick<NotificationItem, "appName">): boolean {
  return prefs.notifications.enabled && !prefs.notifications.mutedApps.some(name => appKey(name) === appKey(item.appName));
}

function canPulse(): boolean {
  return visible && !document.hidden && !reducedMotion.matches && data.settings.media.beatGlow !== false && data.media?.status === "playing";
}

function syncBeatVisual(): void {
  if (mock) return;
  let visual: BeatVisual | null = null;
  if (!isNotch() && canPulse() && (view === "idle" || view === "drag") && !host.hasAttribute("data-bending") && beatShape) {
    // [Diubah oleh Gemini - 2026-12-02] Trim & fallback defensif warna --glow agar beat_visual selalu valid.
    const raw = host.style.getPropertyValue("--glow").trim();
    const parsed = /^#[\da-f]{6}$/i.test(raw) ? Number.parseInt(raw.slice(1), 16) : 0xc5ddfa;
    visual = {
      shape: beatShape,
      color: [(parsed >>> 16) & 255, (parsed >>> 8) & 255, parsed & 255],
      droplet: view === "idle" && host.dataset.idleStyle === "droplet",
    };
  }
  const key = JSON.stringify(visual);
  if (key === beatVisualKey) return;
  beatVisualKey = key;
  publishBeatVisual(visual);
}

function pulseLayer() {
  if (view === "hover" || host.hasAttribute("data-bending")) return beatArc;
  if (view !== "idle" && view !== "drag") return;
  return host.dataset.anchor?.includes("-") || host.dataset.idleStyle === "droplet" ? beatArc : beatLine;
}

function notificationEntries() {
  return notifications.entries.filter(entry => notificationAllowed(entry.item));
}

function paintBadge(badge: HTMLButtonElement | null): void {
  const count = notifications.unreadCount(notificationAllowed);
  if (!count) lastNotifAccent = null;
  if (notificationDot.hidden !== !count) notificationDot.hidden = !count;
  if (view === "idle" && isNotch()) paintIdlePill();
  if (!badge) return;
  if (badge.hidden !== !count) badge.hidden = !count;
  if (!count) return;
  const label = t("unread_notifications", { count });
  if (badge.getAttribute("aria-label") === label) return;
  badge.setAttribute("aria-label", label);
  badge.querySelector("span")!.textContent = count > 99 ? "99+" : String(count);
}

async function openNoteOverlay(id: string): Promise<void> {
  if (!overlays) throw Error(t("sticky_notes_are_available_in_the_desktop_app"));
  await overlays.open(id);
}

function notesChanged(): void {
  overlays?.sync();
  planner.invalidate();
  if (notes.loaded) activities.keep(item => !item.noteReminder || !!reminderTarget(notes.doc, item.noteReminder));
  notesPanel?.refresh();
  const prevTasks = taskCount;
  taskCount = notes.loaded ? pendingTaskCount(notes.doc.notes) : 0;
  if (view === "hover" || view === "detail") queueMicrotask(syncView);
  else if (taskCount !== prevTasks && view !== "hidden") paintGlow(automaticMedia());
}

function pollNoteReminders(): void {
  if (!notes.loaded || !prefs.notes.enabled) return;
  const timestamp = now();
  const pending = pendingNoteReminders(notes.doc);
  for (const item of pending) {
    const state = reminderStatus(item.at, timestamp, noteStartedAt);
    if (state === "upcoming") break;
    activities.add({ id: reminderId(item), glyph: "bell", get title() { return item.title; },
      get body() {
        const context = item.taskId ? item.noteTitle : t("note_reminder");
        return state === "late" ? t("late_reminder", { context }) : context;
      }, noteReminder: item, accent: item.color });
  }
}

function putNotification(item: NotificationItem): void {
  if (!notificationAllowed(item)) return;
  if (!prefs.notifications.showBody) item = { ...item, body: "" };
  if (!notifications.add(item)) return;
  paintBadge(surface.querySelector(".notification-badge"));
  const add = (color: string | null) => {
    if (!notificationAllowed(item)) return;
    const accent = color ?? currentGlow();
    lastNotifAccent = accent;
    activities.add({ id: "notify:" + item.id, glyph: "bell", title: item.title || item.appName,
      body: item.body, notification: item, accent });
    if (visible && prefs.notifications.bloom) bloom.show(accent, prefs.notifications.bloomIntensity);
    paintGlow(automaticMedia());
  };
  const color = notificationColor(item, prefs.notifications);
  if (color instanceof Promise) void color.then(add);
  else add(color);
}

function paintCharging(stats: SystemStats): void {
  const state = chargeStatus(stats);
  if (!state) return;
  chargeLayer.dataset.chargeState = state;
  chargeLayer.dataset.charging = String(state !== "unplugged");
  const label = state === "full" ? "charge_full" : state === "unplugged" ? "charge_unplugged" : "charging";
  const markup = '<div class="charge-chip" role="status">' + batteryIcon(stats.batteryPct, state === "charging") +
    '<span>' + th(label) + '</span><strong>' + percent(stats.batteryPct) + '</strong></div>';
  if (chargeLayer.dataset.markup !== markup) {
    chargeLayer.dataset.markup = markup;
    chargeLayer.innerHTML = markup;
  }
}

function chargingTransition(stats: SystemStats): boolean {
  const previous = chargeStatus(data.system);
  const next = chargeStatus(stats);
  if (!visible || !next) return false;
  if (!previous || previous === next) {
    if (charging) paintCharging(stats);
    return false;
  }
  charging = true;
  activities.available(false);
  chargeLayer.hidden = false;
  paintCharging(stats);
  clearTimeout(chargeTimer);
  chargeTimer = window.setTimeout(() => {
    charging = false;
    chargeLayer.hidden = true;
    activities.available(visible && !dragOver && !charging);
    syncView();
  }, 2100);
  return true;
}

function paintLiveStatus(): void {
  const notch = isNotch();
  if (!visible || view === "hidden" || view === "drop" || view === "drag" || guard.alertLocked) {
    edgeStatus.live([], 0, notch);
    edgeStatus.clearToasts();
    return;
  }
  const expanded = view === "hover" || view === "detail" || view === "charge";
  const voice = latestVoice();
  const activity = activities.current;
  const reminder = activity && (activity.reminder || activity.noteReminder || activity.prayer) ? activity.title : null;
  // [Diubah oleh Gemini - 2026-12-02] Mode Mangkok (Drop Panels): biarkan garis bloom idle bersih tanpa kotak gambar album (sayap album khusus Apple MacBook Notch).
  const indicators = resolveLiveStatus({
    media: notch ? automaticMedia() : null,
    focus: { running: focus.running, time: focus.running ? focus.display(focusNow()).text : "" },
    voiceActive: Boolean(voice?.active && !voice.testing),
    reminder,
    downloads: data.downloads,
    privacy: data.privacy,
    mirrorActive: quickMirror.active,
    keepPausedMedia: notch,
  });
  const finished = expanded ? 0 : data.downloads.active.filter(item => item.finished).length;
  const slot = notch && expanded ? surface.querySelector<HTMLElement>(".notch-privacy-slot") ?? undefined : undefined;
  const shown = expanded ? indicators.filter(item => item.kind === "camera" || item.kind === "microphone") : indicators;
  edgeStatus.live(notch && !slot && view !== "idle" ? [] : shown, notch && view !== "idle" ? 0 : finished, notch, slot);
  if (notch && view === "idle") {
    const count = indicators.length + Number(finished > 0);
    const indicatorMode = normalizeNotchIdleIndicator(preview?.notchIdleIndicator ?? data.settings.appearance.notchIdleIndicator);
    const width = String(notchWingsWidth(count, indicatorMode));
    const wingsChanged = host.dataset.notchWings !== width;
    if (wingsChanged) host.dataset.notchWings = width;
    if (wingsChanged) paintIdlePill();
    sizeNotch();
  }
}

function detachHoverCards(): void {
  for (const card of [liveLayer, chargeLayer]) if (card.parentElement !== host) host.append(card);
}

function paintActivity(): void {
  const activity = dragOver ? undefined : activities.current;
  const body = prefs.notifications.showBody;
  const pending = activities.pending;
  const snooze = activity?.noteReminder ? prefs.notes.snoozeMin : 0;
  if (activity === liveItem && body === liveBody && pending === livePending && snooze === liveSnooze) return;
  const wasFocused = liveLayer.contains(document.activeElement);
  if (activity && activity !== liveItem && !activity.reminder && !activity.noteReminder && !activity.prayer) {
    announcement.textContent = [activity.notification?.appName, activity.title, activity.notification && !body ? "" : activity.body].filter(Boolean).join(". ");
  }
  liveItem = activity;
  liveBody = body;
  livePending = pending;
  liveSnooze = snooze;
  liveLayer.hidden = !activity;
  liveLayer.innerHTML = activity ? activityMarkup(activity, body, pending, snooze) : "";
  if (activity && (activity.reminder || activity.prayer) && prefs.notifications.bloom) {
    bloom.show(activity.accent ?? "#38BDF8", prefs.notifications.bloomIntensity);
  }
  paintGlow(automaticMedia());
  if (activity?.noteReminder) {
    const found = reminderTarget(notes.doc, activity.noteReminder);
    if (found && !found.target.reminded) {
      found.target.reminded = true;
      notes.edit(found.note);
      void notes.flush();
      notesPanel?.updateReminders(found.note.id);
      if (prefs.notifications.bloom) bloom.show(activity.accent ?? currentGlow(), prefs.notifications.bloomIntensity);
      if (prefs.notes.reminderSound) noteChime.play();
    }
  }
  if (wasFocused && activity) liveLayer.querySelector<HTMLButtonElement>("button")?.focus({ preventScroll: true });
}

// [Diubah oleh Gemini - 2026-12-02] Hapus lensa kamera palsu notch; tampilkan indikator tengah yang bisa diatur user (jam/cuaca/CPU-RAM/notifikasi/polos).
function paintIdlePill(): void {
  const button = surface.querySelector<HTMLButtonElement>(".idle-button");
  if (!button) return;
  if (isNotch()) {
    button.removeAttribute("data-idle-pill");
    const mode = normalizeNotchIdleIndicator(preview?.notchIdleIndicator ?? data.settings.appearance.notchIdleIndicator);
    const compact = Boolean(Number(host.dataset.notchWings ?? 0));
    const clockOpts: Intl.DateTimeFormatOptions = data.settings.appearance.showSeconds && !compact
      ? { hour: "2-digit", minute: "2-digit", second: "2-digit", hourCycle: "h23" }
      : { hour: "2-digit", minute: "2-digit", hourCycle: "h23" };
    const timeText = clock(now(), clockOpts, !!mock).replace(/\./g, ":");
    const weather = data.weather
      ? { code: data.weather.code, isDay: data.weather.isDay, tempText: temperature(data.weather.tempC, data.settings.weather.units) }
      : null;
    const system = data.system
      ? { cpuPct: data.system.cpuPct, ramPct: data.system.ramPct }
      : null;
    const markup = renderNotchIndicator({
      mode,
      timeText,
      weather,
      system,
      unreadCount: notifications.unreadCount(notificationAllowed),
      compact,
    });
    if (button.dataset.notchHtml !== markup) {
      button.dataset.notchHtml = markup;
      button.innerHTML = markup;
    }
    return;
  }
  if (button.dataset.notchHtml !== undefined) {
    delete button.dataset.notchHtml;
    button.querySelector(".notch-indicator")?.remove();
  }
  const pill = host.dataset.anchor === "top" && host.dataset.idleStyle === "droplet" && host.dataset.palette === "solid";
  const visible = button.hasAttribute("data-idle-pill");
  if (pill !== visible) {
    button.toggleAttribute("data-idle-pill", pill);
    button.innerHTML = pill ? icon("panels", 16) + '<time></time>' : "";
  }
  if (!pill) return;
  const time = button.querySelector<HTMLTimeElement>("time")!;
  const text = clock(now(), { hour: "2-digit", minute: "2-digit", hourCycle: "h23" }, !!mock).replace(".", ":");
  if (time.textContent !== text) time.textContent = time.dateTime = text;
}

function paintFocus(): void {
  const state = focus.display(focusNow());
  if (host.hasAttribute("data-focus-running") !== state.running) {
    host.toggleAttribute("data-focus-running", state.running);
    paintGlow(automaticMedia());
  }
  const progress = String(state.progress);
  if (focusLine.style.getPropertyValue("--progress") !== progress) focusLine.style.setProperty("--progress", progress);
  const ring = surface.querySelector("[data-focus-ring]");
  const remaining = String(state.ringOffset);
  if (ring && ring.getAttribute("stroke-dashoffset") !== remaining) ring.setAttribute("stroke-dashoffset", remaining);
  const time = surface.querySelector<HTMLElement>("[data-focus-time]");
  if (time) {
    const hidden = view === "hover" && !state.running;
    if (time.hidden !== hidden) time.hidden = hidden;
    if (time.textContent !== state.text) time.textContent = state.text;
  }
}

let exitPanel: HTMLElement | undefined;
let openAnimation: Animation | undefined;
let tabAnimation: Animation | undefined;

function panelOffset(distance: number): string {
  const anchor = host.dataset.anchor ?? "top";
  const x = anchor.endsWith("left") ? -distance : anchor.endsWith("right") ? distance : 0;
  const y = anchor.startsWith("top") ? -distance : anchor.startsWith("bottom") ? distance : 0;
  return `${x}px ${y}px`;
}

function playPanelExit(): void {
  const panel = surface.querySelector<HTMLElement>(".panel");
  if (!panel || reducedMotion.matches) return;
  const bounds = surface.getBoundingClientRect();
  const layer = document.createElement("div");
  const snapshot = panel.cloneNode(true) as HTMLElement;
  snapshot.querySelectorAll("[id]").forEach(node => node.removeAttribute("id"));
  layer.className = "panel-exit";
  layer.inert = true;
  layer.setAttribute("aria-hidden", "true");
  Object.assign(layer.style, {
    left: bounds.left + "px", top: bounds.top + "px", width: bounds.width + "px",
    height: bounds.height + "px", clipPath: surface.style.clipPath,
  });
  layer.append(snapshot);
  host.append(layer);
  snapshot.querySelector("[data-detail-body]")!.scrollTop = panel.querySelector("[data-detail-body]")!.scrollTop;
  const animation = layer.animate([
    { opacity: Number(getComputedStyle(panel).opacity), translate: "0 0" },
    { opacity: 0, translate: panelOffset(4) },
  ], { duration: motionDuration.close, easing: motionEasing });
  exitPanel = layer;
  animation.onfinish = () => {
    layer.remove();
    if (exitPanel === layer) exitPanel = undefined;
  };
}

function syncView(): void {
  if (positionDrag.active) return;
  const media = visibleMedia();
  const available = availableTabs(media);
  if (!(tab === "streak" && guard.alert) && !(tab === "notifications" && prefs.notifications.enabled) && !available.includes(tab)) tab = available[0];
  if (preview && (!visible || !detail || tab !== "settings")) {
    preview = undefined;
    applyAppearance();
  }
  const next = !visible ? "hidden" : dragOver ? "drop" : pull?.kind === "line" ? "drag"
    : detail ? "detail" : hovered || hoverLatched || guard.nudge ? "hover" : activities.current ? "live" : charging ? "charge" : "idle";
  if (next !== "detail" || tab !== "file") showEmptyDownloads = false;
  const activeActivity = activities.current;
  host.toggleAttribute("data-reminder-pill", next === "live" && !!(activeActivity?.prayer || activeActivity?.reminder || activeActivity?.noteReminder));
  if (drawnTab === "control" && (next !== "detail" || tab !== "control")) {
    controls.detach();
    quickMirror.detach();
  }
  if (drawnTab === "clipboard" && (next !== "detail" || tab !== "clipboard")) clipboardPanel = undefined;
  if (drawnTab === "streak" && (next !== "detail" || tab !== "streak")) guard.leave();
  if (notesPanel && (next !== "detail" || tab !== "notes")) {
    notesPanel = undefined;
    void notes.flush();
  }
  const changed = next !== view;
  if (changed) {
    const wasFocused = host.contains(document.activeElement);
    exitPanel?.remove();
    exitPanel = undefined;
    if (view === "detail" && (next === "idle" || next === "hover" || next === "live")) playPanelExit();
    view = next;
    host.dataset.view = next;
    surface.hidden = next === "hidden" || next === "drag";
    surface.inert = surface.hidden;
    host.setAttribute("aria-hidden", String(next === "hidden"));
    detachHoverCards();
    surface.innerHTML = next === "idle"
      ? `<button type="button" class="idle-button" data-action="expand" aria-label="${th("open_drop_panels")}"></button>`
      : next === "detail" ? renderPanel()
      : next === "drop" ? dropMarkup() : "";
    prayerMarkup = "";
    panelSize.disconnect();
    const panel = surface.querySelector<HTMLElement>(".panel");
    if (panel) {
      panelSize.observe(panel);
      const tip = panel.querySelector<HTMLElement>("[data-opening-tip]")!;
      if (!tipShown) {
        tipShown = true;
        try { localStorage.setItem("glass-island:opening-tip", "seen"); } catch { /* Session fallback. */ }
        paintOpeningTip(tip);
        tip.hidden = false;
      }
    }
    bowlAvailability = "";
    drawnTab = undefined;
    paintBlocker = undefined;
    mediaFields = [];
    panelAvailability = "";
    lastDrawnPillar = null;
    focusNext ||= wasFocused;
  }

  const { scale, idleStyle } = data.settings.appearance;
  const auto = automaticMedia();
  if (view === "idle") paintIdlePill();
  if (view === "detail") {
    const switchTab = drawnTab !== undefined && drawnTab !== tab;
    renderDetail(media, available);
    sizeOpenSurface(switchTab);
    if (!reducedMotion.matches) {
      if (changed) {
        const panel = surface.querySelector(".panel")!;
        openAnimation = panel.animate([
          { opacity: 0, translate: panelOffset(6) }, { opacity: 1, translate: "0 0" },
        ], { duration: motionDuration.open, easing: motionEasing });
      } else if (switchTab) {
        tabAnimation?.cancel();
        tabAnimation = surface.querySelector("[data-detail-body]")!.animate(
          [{ opacity: 0 }, { opacity: 1 }], { duration: motionDuration.content, easing: motionEasing });
      }
    }
  }
  else if (next !== "hover" && next !== "drag" && !isNotch()) morph.move(next, scale, idleStyle === "droplet", contentHeight, hoverHeight, contentWidth);
  else if (next === "drag" && changed) paintPull(0);
  if (view === "drop" || (view === "detail" && (tab === "convert" || tab === "compress"))) paintDropTargets(surface, draggedPaths, dropPoint);
  if (changed || updates.has("settings") || updates.has("audio") || updates.has("media") || updates.has("system") || !updates.size) paintGlow(auto);

  if (view === "hover") {
    const items = availableHover();
    const key = currentLanguage() + "/" + host.dataset.anchor + "/" + host.dataset.layoutMode + "/" + items.join("/");
    const fresh = changed || bowlAvailability !== key;
    if (fresh) {
      panelSize.disconnect();
      bowlAvailability = key;
      mediaFields = [];
      detachHoverCards();
      surface.innerHTML = hoverMarkup(items, host.dataset.anchor !== "top", isNotch());
      panelSize.observe(surface.querySelector(hoverPanel)!);
    }
    const bowl = surface.querySelector<HTMLElement>(hoverPanel)!;
    if (fresh || updates.has("notify") || updates.has("settings")) paintBadge(bowl.querySelector(".notification-badge"));
    if (fresh || updates.has("weather") || updates.has("settings")) updateHoverWeather(surface, data.weather, data.settings.weather.units);
    if (fresh || updates.has("system")) updateHoverDevice(surface, data.system);
    const net = bowl.querySelector<HTMLElement>("[data-hover-network]");
    if (net) updateHoverNetwork(net, network, true, now());
    if (bowl.hasAttribute("data-vinyl") !== !!auto) bowl.toggleAttribute("data-vinyl", !!auto);
    const chip = bowl.querySelector<HTMLButtonElement>(".music-open")!;
    const showChip = !!media && !auto && data.settings.media.musicMode !== "off";
    if (chip.hidden === showChip) chip.hidden = !showChip;
    paintLauncher(surface, false, items);
    const streak = bowl.querySelector<HTMLElement>("[data-hover-streak]");
    const days = guard.state?.streak.days;
    if (streak && days !== undefined) {
      const label = t("streak_day", { count: days });
      if (streak.textContent !== label) streak.textContent = label;
      if (streak.hidden) streak.hidden = false;
    }
    // [Diubah oleh Gemini - 2026-11-29] Hindari mutasi DOM berulang saat hover musik (abaikan tick audio 250ms & jaga properti hidden).
    const hideSky = !!auto;
    const sky = surface.querySelector<HTMLElement>("[data-hover-sky]")!;
    if (sky.hidden !== hideSky) sky.hidden = hideSky;
    if (fresh || updates.has("media") || updates.has("settings") || !updates.size) {
      renderCurrentMedia(surface.querySelector("[data-media-player]")!, auto);
    }
    const agenda = planner.bowl();
    upcomingAt = items.includes("note") ? agenda.next?.at : undefined;
    updateHoverTime(surface, data.settings, data.weather, now(), !!mock, agenda.hasAgenda);
    const upcoming = surface.querySelector<HTMLElement>("[data-hover-note]");
    const label = items.includes("note") ? agenda.label : "";
    if (upcoming && upcoming.dataset.label !== label) {
      upcoming.dataset.label = label;
      upcoming.hidden = !label;
      upcoming.title = label;
      upcoming.innerHTML = label ? icon("calendar", 12) + "<span>" + escape(label) + "</span>" : "";
    }
    guard.renderNudge(bowl.querySelector("[data-guard-nudge]")!);
  }
  const hideShelfDot = shelf.length === 0;
  if (shelfDot.hidden !== hideShelfDot) shelfDot.hidden = hideShelfDot;
  paintFocus();
  paintActivity();
  paintLiveStatus();
  if (view === "hover") {
    const bowl = surface.querySelector(hoverPanel)!;
    for (const card of isNotch() ? [] : [liveLayer, chargeLayer]) {
      if (!card.hidden && card.parentElement !== bowl) bowl.append(card);
    }
    sizeOpenSurface();
  }
  if (isNotch() && view !== "idle") sizeNotch();
  const lyricSlot = view === "detail" && tab === "music" ? "[data-lyrics-detail]"
    : view === "hover" && auto ? "[data-lyrics-compact]" : "";
  lyrics.update(data.settings.media.lyrics !== false && lyricSlot ? surface.querySelector(lyricSlot) : null, lyricSlot === "[data-lyrics-detail]" ? media : auto, view === "detail" && fullLyrics);
  refreshSpotlight(view === "detail" || view === "hover");
  if (focusNext) {
    const target = view === "detail" ? surface.querySelector<HTMLElement>(tab === "notifications" ? "[data-detail-body]" : "[aria-current=true]")
      : view === "live" ? liveLayer.querySelector<HTMLElement>("button")
      : surface.querySelector<HTMLElement>(view === "hover" ? ".bowl-clock" : "button");
    target?.focus({ preventScroll: true });
    focusNext = false;
  }
}

async function loadApps(refresh = false): Promise<AppEntry[]> {
  if (appsLoaded && !refresh) return appEntries;
  if (!appsLoading) {
    appsLoading = backend.appsList(refresh).then(entries => {
      appEntries = entries;
      appsLoaded = true;
      launcherRevision++;
      if (view === "hover" || view === "detail") syncView();
      return entries;
    }).finally(() => { appsLoading = undefined; });
  }
  return appsLoading;
}

function paintLauncher(container: HTMLElement, detail: boolean, items: HoverItem[] = []): void {
  const slot = container.querySelector<HTMLElement>("[data-launcher]");
  if (!slot) return;
  const ids = prefs.launcher.enabled && (detail || items.includes("launcher")) ? prefs.launcher.apps : [];
  const count = prefs.launcher.showTasks && prefs.notes.enabled && (detail || items.includes("tasks")) ? taskCount : 0;
  const tasksLink = availableTabs().includes("notes");
  const canAdd = detail && prefs.launcher.enabled;
  const key = JSON.stringify([currentLanguage(), launcherRevision, ids, count, canAdd, tasksLink]);
  if (slot.dataset.key === key) return;
  slot.dataset.key = key;
  slot.innerHTML = launcherMarkup(appEntries, ids, count, detail, canAdd, tasksLink);
}

function renderDetail(media: MediaState | null, available: Tab[]): void {
  const nav = surface.querySelector<HTMLElement>(".detail-tabs")!;
  const historyButton = surface.querySelector<HTMLButtonElement>("[data-notification-history]")!;
  const hideHistory = !notificationEntries().length && tab !== "notifications";
  if (historyButton.hidden !== hideHistory) historyButton.hidden = hideHistory;
  const availability = available.join("/");
  const header = nav.closest(".panel-header")!;
  const title = header.querySelector("[data-tab-title]")!;
  const label = tabMetadata.find(item => item.key === tab)!.label;
  if (title.textContent !== label) {
    title.textContent = label;
    title.setAttribute("title", label);
  }
  const lyricsButton = header.querySelector<HTMLButtonElement>("[data-action=lyrics-toggle]")!;
  lyricsButton.hidden = tab !== "music" || data.settings.media.lyrics === false;
  const pressed = String(tab === "music" && fullLyrics);
  if (lyricsButton.getAttribute("aria-pressed") !== pressed) lyricsButton.setAttribute("aria-pressed", pressed);
  const availableChanged = availability !== panelAvailability;
  const resolvedPillar = pillarFor(tab);
  if (resolvedPillar) {
    lastActivePillar = resolvedPillar;
    lastPillarTab.set(resolvedPillar, tab);
  }
  const pillarNav = header.querySelector<HTMLElement>("[data-pillar-nav]");
  if (pillarNav) {
    if (availableChanged || !pillarNav.childElementCount) {
      pillarNav.innerHTML = renderPillars(available, resolvedPillar);
    } else {
      for (const btn of pillarNav.querySelectorAll<HTMLButtonElement>("[data-pillar]")) {
        const pressedState = String(btn.dataset.pillar === resolvedPillar);
        if (btn.getAttribute("aria-pressed") !== pressedState) btn.setAttribute("aria-pressed", pressedState);
      }
    }
  }
  if (availableChanged) {
    const focused = document.activeElement instanceof HTMLElement && nav.contains(document.activeElement)
      ? document.activeElement.id : "";
    nav.innerHTML = renderTabs(available, tab, lastActivePillar);
    if (focused) (nav.querySelector<HTMLElement>("#" + CSS.escape(focused)) ?? nav.querySelector<HTMLElement>("button"))?.focus({ preventScroll: true });
    panelAvailability = availability;
    lastDrawnPillar = lastActivePillar;
  } else if (lastDrawnPillar !== lastActivePillar) {
    const activeSet = new Set(pillarTabs(lastActivePillar, available));
    for (const btn of nav.querySelectorAll<HTMLButtonElement>("[data-panel-tab]")) {
      const flag = String(activeSet.has(btn.dataset.panelTab as Tab));
      if (btn.dataset.inPillar !== flag) btn.dataset.inPillar = flag;
    }
    nav.scrollLeft = 0;
    lastDrawnPillar = lastActivePillar;
  }
  const content = surface.querySelector<HTMLElement>("[data-detail-body]")!;
  // [Diubah oleh Gemini - 2026-12-01] Muat malas chunk tab berat sebelum menyetel data-active-tab agar nol race condition pada UI maupun QA.
  const ensureReady = (): boolean => {
    const resume = (target: Tab) => () => { if (view === "detail" && tab === target) syncView(); };
    if (tab === "settings" && !settingsBundle) { void loadSettingsBundle().then(resume(tab)); return false; }
    if (tab === "notes" && !notesMod) { void loadNotesMod().then(resume(tab)); return false; }
    if (tab === "clipboard" && !clipboardMod) { void loadClipboardMod().then(resume(tab)); return false; }
    if (tab === "focus" && !focusSound) { void loadFocusSound().then(resume(tab)); return false; }
    if ((tab === "convert" || tab === "compress") && !fileTools) { void loadFileTools().then(resume(tab)); return false; }
    if (tab === "streak" && !guard.assetsReady) { void guard.ensureAssets().then(resume(tab)); return false; }
    return true;
  };
  if (!ensureReady()) {
    const active = header.querySelector<HTMLElement>(`#tab-${tab}`);
    for (const previous of header.querySelectorAll("[aria-current=true]")) {
      if (previous !== active) previous.removeAttribute("aria-current");
    }
    if (active && active.getAttribute("aria-current") !== "true") active.setAttribute("aria-current", "true");
    if (availableChanged && active && nav.contains(active)) revealStripItem(nav, active);
    updateTabOverflow(nav);
    return;
  }
  const fresh = drawnTab !== tab;
  if (fresh) {
    drawnTab = tab;
    content.scrollTop = 0;
    paintBlocker = undefined;
    mediaFields = [];
    content.dataset.activeTab = tab;
    content.setAttribute("aria-labelledby", tab === "notifications" ? "notification-title" : tab === "streak" && !available.includes(tab) ? "guard-support-title" : `tab-${tab}`);
    content.tabIndex = -1;
    if (tab === "settings" && settingsBundle) {
      const { renderSettings, extendSettings, bindBlocker, bindSettings, withV7Settings } = settingsBundle;
      const initialCategory = settingsCategory;
      settingsCategory = "behavior";
      content.innerHTML = renderSettings(data.settings);
      const form = content.querySelector("form")!;
      form.querySelector<HTMLSelectElement>('[name="language"]')!.addEventListener("change", event => {
        saveLanguage(normalizeLanguage((event.currentTarget as HTMLSelectElement).value));
      });
      extendSettings(form, guardOptions(), data.settings.media.musicMode);
      paintBlocker = bindBlocker(form.querySelector("[data-blocker-settings]")!, guard.api, () => guard.blocker,
        status => guard.setBlocker(status), guard.now, pending => { notifyPending = pending; });
      bindSettings(form, async value => {
        await languageWrites;
        const settings = withV7Settings({ ...value, appearance: { ...value.appearance, language: currentLanguage() } }, form);
        const saved = await backend.setSettings(settings);
        mockGuard?.saveOptions(settings.guard);
        preview = undefined;
        receive("settings", saved);
        return saved;
      }, value => { preview = value; applyAppearance(); syncView(); }, async () => {
        notifyPending = true;
        try { return await backend.notifyAccess(); }
        finally { notifyPending = false; }
      }, (color, intensity) => bloom.show(color ?? currentGlow(), intensity), prefs.launcher, loadApps, initialCategory, data.settings.menu, voicePreferences(data.settings));
    }
    if (tab === "device") content.innerHTML = '<div data-device></div><div data-device-audio></div><div data-network></div><div data-launcher></div>';
    if (tab === "control") {
      controls.attach(content);
      quickMirror.attach(content);
    }
    if (tab === "file") {
      content.innerHTML = '<section class="downloads-panel" data-downloads tabindex="-1" hidden></section><div data-shelf-panel></div>';
    }
    if (tab === "clipboard" && clipboardMod) clipboardPanel = clipboardMod.mountClipboard(content, backend);
    if (tab === "notes" && notesMod) notesPanel = notesMod.mountNotes(content, notes, backend, now, !taskFilter && mock?.scenario !== "notes", taskFilter, !!mock, openNoteOverlay);
    if (tab === "weather") { content.innerHTML = '<div data-weather></div><div data-prayer></div>'; prayerMarkup = ""; } // [Claude 2026-11-29] fix: jadwal sholat hilang saat kembali ke tab Cuaca
  }

  if (tab === "notifications") {
    const key = JSON.stringify([notifications.revision, prefs.notifications.showBody, prefs.notifications.mutedApps]);
    if (fresh || content.dataset.notificationKey !== key) {
      const active = document.activeElement;
      const refocus = active instanceof HTMLButtonElement && content.contains(active);
      content.dataset.notificationKey = key;
      content.innerHTML = notificationStack(notificationEntries(), prefs.notifications.showBody, notifications.unreadCount(notificationAllowed));
      if (refocus) (content.querySelector<HTMLElement>("[data-notification-remove]") ?? content).focus({ preventScroll: true });
    }
    paintNotificationTimes(content, now());
  }
  if (tab === "home" || tab === "todo" || tab === "calendar") planner.render(content, tab, fresh);
  if (tab === "home") paintHomeVoice(content, data.settings);
  if (tab === "screentime") guard.renderScreen(content);
  if (tab === "settings") paintBlocker?.();
  if (tab === "streak") {
    if (guard.mode === "dashboard") guard.refreshScreen();
    guard.render(content);
    if (pendingGuardAlertFocus) {
      const heading = content.querySelector<HTMLElement>("#guard-support-title");
      if (heading) {
        heading.focus({ preventScroll: true });
        pendingGuardAlertFocus = false;
      }
    }
  }
  if (tab === "music") {
    content.toggleAttribute("data-full-lyrics", fullLyrics);
    renderCurrentMedia(content, media, true);
  }
  if (tab === "device") paintLauncher(content, true);
  if (tab === "device" && (fresh || updates.has("system"))) {
    content.querySelector("[data-device]")!.innerHTML = renderDevice(data.system, history);
  }
  if (tab === "device" && (fresh || updates.has("audio") || updates.has("settings"))) {
    const markup = data.settings.media.showGenericAudio ? renderDeviceAudio(data.audio) : "";
    if (fresh || markup !== deviceAudio) content.querySelector("[data-device-audio]")!.innerHTML = markup;
    deviceAudio = markup;
  }
  if (tab === "device" && (fresh || updates.has("network") || updates.has("settings"))) {
    const markup = prefs.network.enabled ? renderNetwork(network, prefs.network.showSsid) : "";
    if (fresh || markup !== deviceNetwork) content.querySelector("[data-network]")!.innerHTML = markup;
    deviceNetwork = markup;
  }
  if (tab === "focus" && (fresh || focusDirty || updates.has("settings"))) {
    const active = document.activeElement as HTMLElement | null;
    const action = content.contains(active) ? active?.dataset.focus : undefined;
    const soundControl = active?.closest(".focus-sound") ? active : null;
    content.innerHTML = focus.markup(focusNow());
    focusSound?.mount(content);
    soundControl?.focus({ preventScroll: true });
    if (action) content.querySelector<HTMLElement>('[data-focus="' + action + '"]')?.focus({ preventScroll: true });
    focusDirty = false;
  }
  if ((tab === "convert" || tab === "compress") && fileTools) {
    if (fresh) content.innerHTML = fileTools.mount(tab);
    fileTools.paint(tab, content);
  }
  if (tab === "file" && (fresh || updates.has("shelf") || updates.has("settings"))) {
    const current = document.activeElement as HTMLElement | null;
    const action = content.contains(current) ? current?.dataset.shelf : undefined;
    const id = current?.closest<HTMLElement>("[data-shelf-id]")?.dataset.shelfId;
    shelfPage = pageOf(shelf.length, shelfPage, 6).index;
    content.querySelector("[data-shelf-panel]")!.innerHTML = renderShelf(shelf, prefs.shelf.maxItems, shelfError, shelfPage);
    if (action) {
      const row = id ? content.querySelector('[data-shelf-id="' + CSS.escape(id) + '"]') : content;
      const target = row?.querySelector<HTMLElement>('[data-shelf="' + action + '"]:enabled')
        ?? content.querySelector<HTMLElement>('[data-shelf="remove"]')
        ?? surface.querySelector<HTMLElement>('[data-panel-tab="file"]');
      target?.focus({ preventScroll: true });
    }
  }
  if (tab === "file" && (fresh || updates.has("downloads") || updates.has("settings"))) {
    downloadsPage = paintDownloads(content.querySelector("[data-downloads]")!, data.downloads, downloadsPage, showEmptyDownloads);
  }
  if (tab === "weather" && (fresh || updates.has("weather") || updates.has("settings"))) {
    const { weather, settings } = data;
    content.querySelector("[data-weather]")!.innerHTML = `<div class="current-weather">${renderCurrent(weather, settings.weather.units)}</div>
      <section class="forecast" aria-label="${th("weather_forecast")}">${renderForecast(weather, settings.weather.units, !!mock)}</section>`;
  }
  if (tab === "weather") {
    const markup = reminders.markup(coordinates(), now());
    if (markup !== prayerMarkup) {
      content.querySelector("[data-prayer]")!.innerHTML = markup;
      prayerMarkup = markup;
    }
  }
  if (tab === "tokens" && (fresh || updates.has("tokens") || updates.has("settings"))) {
    content.innerHTML = data.tokens ? renderTokens(data.tokens, now(), !!mock) : `<p class="empty" role="status">${th("token_usage_data_unavailable")}</p>`;
  }
  const active = header.querySelector<HTMLElement>(`#tab-${tab}`);
  for (const previous of header.querySelectorAll("[aria-current=true]")) {
    if (previous !== active) previous.removeAttribute("aria-current");
  }
  if (active && active.getAttribute("aria-current") !== "true") active.setAttribute("aria-current", "true");
  if ((fresh || availableChanged) && active && nav.contains(active)) revealStripItem(nav, active);
  if (!nav.onscroll) {
    nav.onscroll = () => updateTabOverflow(nav);
    panelSize.observe(nav);
  }
  updateTabOverflow(nav);
}

host.addEventListener("focusin", event => {
  const item = (event.target as Element).closest<HTMLElement>(".detail-tabs > button, .settings-nav > button");
  if (!item) return;
  const strip = item.parentElement!;
  revealStripItem(strip, item);
  if (strip.classList.contains("detail-tabs")) updateTabOverflow(strip);
});

function revealStripItem(nav: HTMLElement, item: HTMLElement): void {
  const strip = nav.getBoundingClientRect();
  const box = item.getBoundingClientRect();
  if (box.left >= strip.left + 1 && box.right <= strip.right - 1) return;
  const offset = box.left - strip.left + nav.scrollLeft;
  nav.scrollLeft = box.left < strip.left + 1 ? Math.max(0, offset - 2) : Math.max(0, offset + box.width - nav.clientWidth + 2);
}

function updateTabOverflow(nav: HTMLElement): void {
  const start = nav.scrollLeft > 1;
  const end = nav.scrollLeft + nav.clientWidth < nav.scrollWidth - 1;
  nav.toggleAttribute("data-fade-start", start);
  nav.toggleAttribute("data-fade-end", end);
  for (const button of nav.parentElement!.querySelectorAll<HTMLElement>("[data-tab-scroll]")) {
    const disabled = String(button.dataset.tabScroll === "-1" ? !start : !end);
    if (button.getAttribute("aria-disabled") !== disabled) button.setAttribute("aria-disabled", disabled);
  }
}

function renderCurrentMedia(container: HTMLElement, media: MediaState | null, inDetail = false): void {
  if (!media) {
    if (mediaFields.length) container.replaceChildren();
    if (container.hidden !== !inDetail) container.hidden = !inDetail;
    mediaFields = [];
    return;
  }
  if (container.hidden) container.hidden = false;
  const { audio, settings } = data;
  const fields = [media.sourceAppId, media.sourceKind, media.sourceName, media.title, media.artist, media.album,
    media.thumbnail, media.accentColor, settings.media.specialSkins, isNotch(), inDetail ? sourceSession(audio)?.icon : null];
  if (!fields.every((value, index) => value === mediaFields[index])) {
    const active = document.activeElement instanceof HTMLElement && container.contains(document.activeElement) ? document.activeElement : null;
    const target = active?.dataset.action ? `[data-action=${active.dataset.action}]`
      : active?.dataset.range ? `[data-range=${active.dataset.range}]` : null;
    mediaFields = fields;
    container.innerHTML = renderMedia(media, audio, settings, inDetail, isNotch());
    const player = container.querySelector(".media-player")!;
    (player.querySelector(".track-identity, .notch-media > .transport") ?? player).insertAdjacentHTML("beforeend",
      `<button type="button" class="icon-button music-dismiss" data-action="music-dismiss" aria-label="${th("close_music_mode")}" title="${th("close_music_mode")}">${icon("remove", 15)}</button>`);
    adjustMarquee(container);
    if (target) container.querySelector<HTMLElement>(target)?.focus({ preventScroll: true });
  }
  updateMedia(container.querySelector(".media-player")!, media, audio, now());
}

function sampleStats(stats: SystemStats): void {
  const last = history.at(-1);
  if (last && stats.now < last.now) history = [];
  if (stats.now === last?.now) history.pop();
  history.push({ now: stats.now, cpuPct: stats.cpuPct, gpuPct: stats.gpuPct, ramPct: stats.ramPct });
  history = history.filter(sample => sample.now >= stats.now - 60000).slice(-120);
}

const receiveGuard: GuardReceive = (key, value) => {
  if (key === "guardState") { guard.state = value as NonNullable<typeof guard.state>; planner.invalidate(); }
  if (key === "guardBlocker") guard.setBlocker(value as NonNullable<typeof guard.blocker>);
  if (key === "guardAlert" && visible && guardOptions().enabled && (guardOptions().alerts || (value as NonNullable<typeof guard.alert>).autoClosed || Boolean((value as NonNullable<typeof guard.alert>).lockUntil))) {
    const alert = value as NonNullable<typeof guard.alert>;
    guard.showAlert(alert);
    bloom.show("#FF453A", alert.lockUntil ? .8 : alert.autoClosed ? .65 : .5);
    paintGlow(automaticMedia());
    pendingGuardAlertFocus = true;
    open("streak");
    const heading = surface.querySelector<HTMLElement>("#guard-support-title");
    if (heading) {
      heading.focus({ preventScroll: true });
      pendingGuardAlertFocus = false;
    }
  }
  if (key === "guardAchievement" && visible && guardOptions().enabled) {
    const achievement = value as import("./guard-api").GuardEvents["guardAchievement"];
    const name = achievementNames[achievement.id];
    if (name) celebrate(name);
  }
  if (view === "detail" || view === "hover") syncView();
};

const receive: Receive = (key, value) => {
  const eventName = key as string;
  if (eventName === "guardState" || eventName === "guardBlocker" || eventName === "guardAlert" || eventName === "guardAchievement") {
    receiveGuard(eventName, value as unknown as Parameters<GuardReceive>[1]);
    return;
  }
  if (key === "beat") {
    const layer = canPulse() && pulseLayer();
    if (layer) beatGlow?.sample(layer, value as Feed["beat"]);
    return;
  }
  if (key === "hud" || key === "deviceConnection") {
    if (!visible || dragOver || pull || positionDrag.active || guard.alertLocked) return;
    if (key === "hud") edgeStatus.showHud(value as SystemHud);
    else edgeStatus.showDevice(value as DeviceConnection);
    return;
  }
  let chargeChanged = false;
  if (key === "visibility") {
    const next = (value as Feed["visibility"]).visible;
    if (next === visible) return;
    visible = next;
    if (!visible) { positionDrag.cancel(); resetOpening(); dragOver = false; draggedPaths = []; dropPoint = undefined; bloom.stop(); }
    activities.available(visible && !dragOver && !charging);
  } else if (key === "openSettings") {
    resetOpening();
    detail = true;
    tab = "settings";
    focusNext = true;
  } else if (key === "clipboardChange") { void clipboardPanel?.refresh(); return; }
  else if (key === "audioMaster") { controls.master(value as MasterAudio); return; }
  else if (key === "audioDevices") { controls.devices(value as AudioDevice[]); return; }
  else if (key === "network") network = value as NetworkStats;
  else if (key === "shelf") {
    shelf = value as ShelfItem[];
    shelfRevision++;
  } else if (key === "notify") putNotification(value as NotificationItem);
  else {
    if (key === "media") {
      const media = value as Feed["media"];
      musicMode.observe(media);
      if (media?.status !== "paused") pausedAt = null;
      else if (data.media?.status !== "paused" || data.media.sourceAppId !== media.sourceAppId) {
        pausedAt = data.media?.status === "playing" && data.media.sourceAppId === media.sourceAppId ? now()
          : Number.isFinite(media.updatedAt) ? Math.min(now(), media.updatedAt) : now();
      }
    }
    if (key === "system" && value) {
      const stats = value as SystemStats;
      chargeChanged = chargingTransition(stats);
      sampleStats(stats);
    }
    if (key === "settings" && value) {
      const lang = normalizeLanguage((value as Settings).appearance?.language);
      if (!hasLanguage(lang)) {
        Object.assign(data, { settings: value });
        void ensureLanguage(lang).then(() => {
          if (!updates.size) queueMicrotask(flushUpdates);
          updates.add("settings");
        });
        return;
      }
    }
    Object.assign(data, { [key]: value });
  }
  if (!updates.size) queueMicrotask(flushUpdates);
  updates.add(key);
  if (chargeChanged) updates.add("charging");
};

function paintOpeningTip(tip: HTMLElement): void {
  const mode = data.settings.behavior.openMode;
  const direction = t(host.dataset.anchor === "top" ? "down" : "inward");
  tip.querySelector("span")!.textContent = mode === "hover" ? t("hover_over_the_line")
    : t(mode === "drag" ? "opening_drag" : "opening_both", { direction });
}

function saveLanguage(language: Language): void {
  languageWrites = languageWrites.then(async () => {
    if (mock) {
      const saved = await backend.setSettings({ ...data.settings, appearance: { ...data.settings.appearance, language } });
      receive("settings", saved);
    } else {
      const { invoke } = await import("@tauri-apps/api/core");
      await invoke("set_language", { language });
    }
  }).catch(error => {
    console.error(error);
    const select = surface.querySelector<HTMLSelectElement>('[name="language"]');
    if (select) select.value = currentLanguage();
    announcement.textContent = t("could_not_save_settings");
  });
}

const focusable = "button, input, select, textarea, summary, a[href], [tabindex]";
function refreshLanguage(): () => void {
  const active = document.activeElement;
  const focused = active instanceof HTMLElement && host.contains(active) ? active : undefined;
  const selection = focused instanceof HTMLInputElement || focused instanceof HTMLTextAreaElement
    ? [focused.selectionStart, focused.selectionEnd] as const : undefined;
  const scope = focused?.closest("[data-detail-body], .panel-header, .live-layer, .island-surface");
  const scopeSelector = scope?.matches("[data-detail-body]") ? "[data-detail-body]"
    : scope?.matches(".panel-header") ? ".panel-header" : scope?.matches(".live-layer") ? ".live-layer" : ".island-surface";
  const attributes = focused?.getAttributeNames().filter(name => name === "name" || name === "id" || name.startsWith("data-")) ?? [];
  const locator = focused ? focused.tagName + attributes.map(name => "[" + CSS.escape(name) + "="
    + JSON.stringify(focused.getAttribute(name)) + "]").join("") : "";
  const index = scope && focused ? [...scope.querySelectorAll(focusable)].indexOf(focused) : -1;
  const oldBody = surface.querySelector<HTMLElement>("[data-detail-body]");
  const scrollTop = oldBody?.scrollTop ?? 0;
  const form = oldBody?.querySelector<HTMLFormElement>(".settings-panel");
  const category = form?.querySelector<HTMLElement>("[data-tab][aria-current=true]")?.dataset.tab;
  if (category) settingsCategory = category as SettingsCategory;
  const fields = form ? [...form.querySelectorAll<HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement>("input[name], select[name], textarea[name]")]
    .filter(field => field.name !== "language")
    .map(field => [field.name, field.value, field instanceof HTMLInputElement ? field.checked : null] as const) : [];
  const openingTip = surface.querySelector<HTMLElement>("[data-opening-tip]");
  if (view === "detail") {
    const template = document.createElement("template");
    template.innerHTML = renderPanel();
    panelSize.unobserve(surface.querySelector(".detail-tabs")!);
    surface.querySelector(".panel-header")!.replaceWith(template.content.querySelector(".panel-header")!);
    if (openingTip) {
      openingTip.querySelector("button")!.setAttribute("aria-label", t("dismiss_tip"));
      if (!openingTip.hidden) paintOpeningTip(openingTip);
    }
    if (tab === "notes") notesPanel?.relocalize();
    else {
      if (tab === "control") { controls.detach(); quickMirror.detach(); }
      drawnTab = undefined;
    }
    panelAvailability = "";
    lastDrawnPillar = null;
  }
  if (view === "idle") surface.querySelector(".idle-button")?.setAttribute("aria-label", t("open_drop_panels"));
  if (view === "drop") surface.innerHTML = dropMarkup();
  if (charging && data.system) paintCharging(data.system);
  edgeStatus.relocalize();
  positionDrag.relocalize();
  focusSound?.relocalize();
  bowlAvailability = "";
  mediaFields = [];
  liveItem = undefined;
  announcement.textContent = "";

  return () => {
    const newBody = surface.querySelector<HTMLElement>("[data-detail-body]");
    const newForm = newBody?.querySelector<HTMLFormElement>(".settings-panel");
    if (newForm) {
      const inputs = [...newForm.querySelectorAll<HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement>("input[name], select[name], textarea[name]")];
      for (const [name, value, checked] of fields) {
        const position = inputs.findIndex(field => field.name === name);
        if (position < 0) continue;
        const [field] = inputs.splice(position, 1);
        field.value = value;
        if (field instanceof HTMLInputElement && checked !== null) field.checked = checked;
      }
    }
    if (newBody) newBody.scrollTop = scrollTop;
    if (!focused || focused.isConnected) return;
    const replacement = host.querySelector(scopeSelector);
    const candidates = locator && replacement ? [...replacement.querySelectorAll<HTMLElement>(locator)] : [];
    const byIndex = index < 0 ? undefined : replacement?.querySelectorAll<HTMLElement>(focusable)[index];
    const next = candidates.length === 1 ? candidates[0] : byIndex ?? candidates[0] ?? surface.querySelector<HTMLElement>("[aria-current=true]");
    next?.focus({ preventScroll: true });
    if (selection?.[0] != null && selection[1] != null && (next instanceof HTMLInputElement || next instanceof HTMLTextAreaElement)) {
      next.setSelectionRange(selection[0], selection[1]);
    }
  };
}

function flushUpdates(): void {
  let restoreFocus: (() => void) | undefined;
  if (updates.has("settings")) {
    if (setLanguage(data.settings.appearance.language)) restoreFocus = refreshLanguage();
    planner.invalidate();
    const { appearance, behavior } = data.settings;
    const openMode = behavior.openMode === "hover" || behavior.openMode === "drag" ? behavior.openMode : "both";
    data.settings = { ...data.settings, appearance: normalizeAppearance(appearance), behavior: { ...behavior, openMode },
      guard: mockGuard?.options(data.settings.guard) ?? data.settings.guard };
    syncMockVoice(data.settings);
    if (!guardOptions().enabled || !guardOptions().alerts && guard.alert) guard.leave();
    if (openMode === "drag") hovered = false;
    const notesWereEnabled = prefs.notes.enabled;
    prefs = preferences(data.settings);
    if (prefs.launcher.enabled && prefs.launcher.apps.length && !appsLoaded) void loadApps().catch(() => {});
    if (!prefs.notifications.bloom) bloom.stop();
    reminders.update(prefs.reminders, now());
    activities.keep(item => item.notification ? notificationAllowed(item.notification)
      : item.noteReminder ? prefs.notes.enabled
      : item.reminder === "eye" ? prefs.reminders.eyeEnabled
      : item.reminder === "water" ? prefs.reminders.waterEnabled
      : !item.id.startsWith("prayer:") || prefs.reminders.prayerEnabled);
    if (!notesWereEnabled && prefs.notes.enabled) pollNoteReminders();
    applyAppearance();
  }
  if (updates.has("weather")) planner.invalidate();
  if (!canPulse()) beatGlow?.stop();
  if (updates.has("settings")) paintBadge(surface.querySelector(".notification-badge"));
  if (view === "hover" || view === "detail" || updates.has("settings") || updates.has("visibility")
    || updates.has("openSettings") || updates.has("shelf") || updates.has("charging")) {
    syncView();
  } else if (view !== "hidden" && (updates.has("media") || updates.has("system"))) {
    // Preserve the idle source and low-battery glow. Unchanged colors do not write to the DOM.
    paintGlow(automaticMedia());
  }
  if (view === "idle" && isNotch() && (updates.has("weather") || updates.has("system") || updates.has("settings"))) {
    paintIdlePill();
  }
  if (updates.has("media") || updates.has("privacy") || updates.has("downloads")) paintLiveStatus();
  restoreFocus?.();
  updates.clear();
}

function stopPull(): void {
  if (!pull) return;
  const { id } = pull;
  pull = undefined;
  cancelAnimationFrame(pullFrame);
  pullFrame = 0;
  if (host.hasPointerCapture(id)) host.releasePointerCapture(id);
}

function resetOpening(): void {
  stopPull();
  clearTimeout(entering);
  clearTimeout(leaving);
  detail = hovered = hoverLatched = false;
  hoverBlocked = mouseInside;
}

function close(focus = false): void {
  if (guard.alertLocked) return;
  quickMirror.detach();
  guard.leave();
  guard.hideNudge();
  resetOpening();
  focusNext = focus;
  syncView();
}

function open(selected = firstTab(), focus = false, direct = false): void {
  if (guard.alertLocked && selected !== "streak") return;
  linkedTab = direct ? selected : undefined;
  if (selected !== "music") fullLyrics = false;
  if (selected === "notifications" && prefs.notifications.enabled) {
    notifications.markRead(notificationAllowed);
    paintBadge(surface.querySelector(".notification-badge"));
  } else if (!availableTabs().includes(selected) && !(selected === "streak" && guard.alert)) return;
  guard.hideNudge();
  detail = true;
  tab = selected;
  focusNext = focus;
  syncView();
}

function selectScenario(scenario: Scenario): void {
  mouseInside = false;
  resetOpening();
  hoverLatched = scenario.startsWith("hover");
  const selected: Partial<Record<Scenario, Tab>> = {
    settings: "settings", "detail-token": "tokens", "detail-device": "device", "detail-network": "device",
    "pomodoro-break": "focus", shelf: "file", prayer: "weather",
    notes: "notes", "notes-editor": "notes", "notes-image": "notes",
  };
  detail = scenario.startsWith("detail-") || scenario in selected;
  tab = selected[scenario] ?? (detail ? "music" : "home");
  linkedTab = undefined;
  fullLyrics = false;
  dragOver = false;
  draggedPaths = [];
  dropPoint = undefined;
  activities.clear();
  bloom.stop();
  clearTimeout(chargeTimer);
  charging = false;
  chargeLayer.hidden = true;
  activities.available(visible);
  data.system = null;
  if (notesPanel) {
    surface.querySelector("[data-detail-body]")?.replaceChildren();
    notesPanel = undefined;
    drawnTab = undefined;
  }
  const saved = notes.flush();
  mock?.select(scenario);
  planner.select(now());
  noteStartedAt = now();
  const loadScenario = async () => {
    await saved;
    if (mock?.scenario !== scenario) return;
    await notes.load();
    if (mock?.scenario === scenario) pollNoteReminders();
  };
  void loadScenario();
  if (scenario === "focus-running" || scenario === "pomodoro-break") {
    focus.seed(scenario === "focus-running" ? "timer" : "pomodoro", focusNow());
    focusDirty = true;
  }
  if (scenario === "reminder-eye") {
    reminders.update(prefs.reminders, now());
    reminders.seedEye(now());
  }
}

host.addEventListener("pointerenter", event => {
  if (event.pointerType === "touch" || pull || positionDrag.active) return;
  clearTimeout(leaving);
  mouseInside = true;
  const { openMode } = data.settings.behavior;
  if (hoverBlocked || detail || hoverLatched || activities.current || charging || dragOver || openMode === "drag") return;
  const show = () => {
    if (!mouseInside || pull || detail || hoverBlocked || activities.current || charging || dragOver || data.settings.behavior.openMode === "drag") return;
    hovered = true;
    syncView();
  };
  // Give a press on the resting glowline a chance before hover opens the bowl.
  if (openMode === "both" && host.dataset.idleStyle === "glowline") {
    entering = window.setTimeout(show, 140);
  } else show();
});
host.addEventListener("pointerleave", event => {
  if (event.pointerType === "touch" || pull || positionDrag.active) return;
  mouseInside = hoverBlocked = false;
  clearTimeout(entering);
  if (hovered && !detail) {
    leaving = window.setTimeout(() => { hovered = false; syncView(); }, 280);
  }
});
document.addEventListener("pointerdown", event => {
  if (!positionDrag.active && !pull && !host.contains(event.target as Node) && !(event.target as Element).closest(".mock-controls")) {
    mouseInside = false;
    close();
  }
});
window.addEventListener("blur", () => {
  positionDrag.cancel();
  mouseInside = false;
  const field = document.activeElement;
  if (!notifyPending && !quickMirror.pending && !fileTools?.picking && !dragOver && !field?.matches('input[type=color], input[type=datetime-local], select')) close();
});

function pullDistance(event: PointerEvent, start: { x: number; y: number }): number {
  return inwardDistance(anchorFor(host.dataset.position), event.clientX - start.x, event.clientY - start.y);
}

function paintPull(distance: number): void {
  morph.pull(Math.max(0, distance), data.settings.appearance.scale, contentHeight, contentWidth);
}

host.addEventListener("pointerdown", event => {
  if (pull || event.button !== 0 || !event.isPrimary) return;
  const target = event.target as Element;
  if (target.closest(".status-edge")) return;
  const download = target.closest("[data-download-drag]")?.closest<HTMLElement>("[data-download-path]")?.dataset.downloadPath;
  if (download) {
    shelfDrag = { path: download, pointer: event.pointerId, x: event.clientX, y: event.clientY };
    event.preventDefault();
    return;
  }
  const file = (event.target as Element).closest<HTMLElement>("[data-file-drag]")?.closest<HTMLElement>("[data-shelf-id]");
  if (file?.dataset.shelfId) {
    shelfDrag = { id: file.dataset.shelfId, pointer: event.pointerId, x: event.clientX, y: event.clientY };
    event.preventDefault();
    return;
  }
  const button = (event.target as Element).closest("button");
  const dismiss = view === "hover" && hoverLatched && (!button || button.classList.contains("bowl-clock"));
  const anchor = anchorFor(host.dataset.position);
  const nearLine = anchor === "top" ? event.clientY <= (isNotch() ? 30 : 8) && Math.abs(event.clientX - islandCenterX()) <= 110
    : onIdleLine(anchor, event.clientX, event.clientY);
  const fromLine = data.settings.behavior.openMode !== "hover" &&
    ((view === "idle" && (anchor === "top" || nearLine)) || (view === "hover" && !hoverLatched && nearLine && (!isNotch() || !button)));
  if (!fromLine && !dismiss) return;

  event.preventDefault();
  clearTimeout(entering);
  clearTimeout(leaving);
  pull = { id: event.pointerId, x: event.clientX, y: event.clientY, distance: 0, kind: dismiss ? "bowl" : "line" };
  host.setPointerCapture(event.pointerId);
  lastPullFrame = -Infinity;
  if (fromLine) {
    hovered = false;
    syncView();
  }
});
window.addEventListener("pointermove", event => {
  const drag = shelfDrag;
  if (!drag || drag.pointer !== event.pointerId || Math.hypot(event.clientX - drag.x, event.clientY - drag.y) < 5) return;
  shelfDrag = undefined;
  const action = "id" in drag ? backend.shelfStartDrag([drag.id]) : backend.downloadsStartDrag(drag.path);
  void action.catch(error => reportShelfError(t("could_not_drag_file"), error));
});
for (const type of ["pointerup", "pointercancel", "blur"]) window.addEventListener(type, () => { shelfDrag = undefined; });

host.addEventListener("pointermove", event => {
  if (pull?.kind !== "line" || pull.id !== event.pointerId) return;
  pull.distance = pullDistance(event, pull);
  if (!pullFrame) pullFrame = requestAnimationFrame(function follow(at) {
    if (!pull) return;
    if (at - lastPullFrame < frameInterval) {
      pullFrame = requestAnimationFrame(follow);
      return;
    }
    pullFrame = 0;
    lastPullFrame = at;
    // [Claude 2026-11-30] Permintaan user: geser dari garis membuka menu awal (mangkuk) dulu, bukan panel detail.
    // Panel detail dibuka dengan menggeser mangkuk ke bawah lagi atau mengetuknya.
    if (pull.distance >= pullThresholds.hover) {
      pull.kind = "detail";
      hoverLatched = true;
      syncView();
      return;
    }
    paintPull(pull.distance);
  });
});
host.addEventListener("pointermove", event => {
  if (pull?.kind !== "bowl" || pull.id !== event.pointerId) return;
  if (pullDistance(event, pull) >= pullThresholds.hover) {
    pull.kind = "detail";
    open(firstTab());
  }
});
host.addEventListener("pointerup", event => {
  if (!pull || pull.id !== event.pointerId) return;
  const distance = pullDistance(event, pull);
  const { kind, x, y } = pull;
  stopPull();
  if (kind === "detail") return;
  if (kind === "bowl") {
    if (distance <= -pullThresholds.hover) close();
    else if (anchorFor(host.dataset.position) === "top"
      ? Math.abs(distance) < 5 && Math.abs(event.clientX - x) < 5
      : Math.hypot(event.clientX - x, event.clientY - y) < 5) open(firstTab());
  } else if (distance >= pullThresholds.hover) {
    hoverLatched = true;
    syncView();
  } else if (isNotch() && Math.hypot(event.clientX - x, event.clientY - y) < 5) {
    open(firstTab());
  } else close();
});
function cancelPull(event: PointerEvent): void {
  if (pull?.id !== event.pointerId) return;
  if (pull.kind === "detail") stopPull();
  else close();
}
host.addEventListener("pointercancel", cancelPull);
host.addEventListener("lostpointercapture", cancelPull);

async function command(run: () => Promise<void>): Promise<void> {
  try {
    await run();
    announcement.textContent = "";
  } catch (error) {
    announcement.textContent = t("media_control_failed");
    console.error("Kontrol media gagal", error);
  }
}

host.addEventListener("click", async event => {
  const target = event.target as Element;
  if (target === host) return; // Click synthesized after pointer capture.
  const button = target.closest<HTMLButtonElement>("button");
  if (button?.disabled) return;
  if (button?.dataset.tabScroll) {
    if (button.getAttribute("aria-disabled") === "true") return;
    const nav = surface.querySelector<HTMLElement>(".detail-tabs")!;
    const direction = Number(button.dataset.tabScroll);
    nav.scrollBy({ left: direction * Math.max(32, nav.clientWidth - 32), behavior: "instant" });
    updateTabOverflow(nav);
    return;
  }
  if (button?.dataset.fileAction && (tab === "convert" || tab === "compress")) { await (await loadFileTools()).click(button, tab); return; }
  if (button && planner.click(button)) return;
  if (button?.dataset.guardAction) {
    const result = await guard.action(button.dataset.guardAction);
    if (result === "close") close(event.detail === 0);
    if (result === "focus") surface.querySelector<HTMLElement>("#guard-support-title, [data-guard-action=back]")?.focus({ preventScroll: true });
    return;
  }
  if (button?.dataset.page === "guard-time") { guard.page(Number(button.dataset.step)); return; }
  if (button?.hasAttribute("data-dismiss-tip")) { button.closest<HTMLElement>("[data-opening-tip]")!.hidden = true; return; }
  if (button?.dataset.launchApp) {
    try { await backend.appLaunch(button.dataset.launchApp); }
    catch { announcement.textContent = t("could_not_open_app"); }
    return;
  }
  if (button?.hasAttribute("data-launch-tasks")) {
    taskFilter = true;
    open("notes", event.detail === 0);
    return;
  }
  // [Diubah oleh Gemini - 2026-11-29] CTA "Tambah shortcut" di tab Perangkat membuka Settings -> Launcher.
  if (button?.hasAttribute("data-voice-toggle")) {
    button.setAttribute("aria-busy", "true");
    button.disabled = true;
    try {
      const voice = voicePreferences(data.settings);
      const saved = mock ? await backend.setSettings({ ...data.settings, voice: { ...voice, enabled: !voice.enabled } })
        : await invoke<Settings>("voice_toggle");
      receive("settings", saved);
    } catch (error) { announcement.textContent = voiceError(error); }
    finally { button.disabled = false; button.removeAttribute("aria-busy"); }
    return;
  }
  if (button?.hasAttribute("data-open-launcher-settings")) {
    settingsCategory = "launcher";
    open("settings", event.detail === 0);
    return;
  }
  if (button?.hasAttribute("data-open-downloads")) {
    downloadsPage = 0;
    showEmptyDownloads = isNotch();
    open("file", event.detail === 0 && !showEmptyDownloads, true);
    if (showEmptyDownloads) surface.querySelector<HTMLElement>("[data-downloads]")?.focus();
    return;
  }
  if (button?.dataset.page === "downloads") {
    downloadsPage += Number(button.dataset.step);
    receive("downloads", data.downloads);
    return;
  }
  if (button?.dataset.download) {
    const path = button.closest<HTMLElement>("[data-download-path]")?.dataset.downloadPath;
    if (!path || !data.downloads.active.some(item => item.finished && item.path === path)) return;
    if (button.dataset.download === "shelf") {
      mutateShelf(() => backend.shelfAdd([path]), t("could_not_save_file"));
    } else {
      void backend.downloadsOpen(path).catch(error => reportShelfError(t("downloads_open_error"), error));
    }
    return;
  }
  if (button?.dataset.page === "file") {
    shelfPage += Number(button.dataset.step);
    receive("shelf", shelf);
    return;
  }
  if (!button && target.closest(".live-layer, .charge-layer, .bowl-context")) return;
  if (button?.dataset.live) {
    const activity = activities.current;
    if (activity?.reminder) reminders.finish(activity.reminder, button.dataset.live === "snooze", now());
    if (activity?.noteReminder) {
      const found = reminderTarget(notes.doc, activity.noteReminder);
      if (found) {
        finishNoteReminder(found.target, button.dataset.live === "snooze" ? prefs.notes.snoozeMin : null, now());
        activities.dismiss();
        notes.edit(found.note);
        void notes.flush();
        notesPanel?.updateReminders(found.note.id);
        focusNext = event.detail === 0;
        return;
      }
    }
    focusNext = event.detail === 0;
    activities.dismiss();
    return;
  }
  if (button?.dataset.focus) {
    focusDirty = focus.action(button.dataset.focus, focusNow());
    if (focusSound) focusSound.focus(focus.working);
    else if (focus.working) void loadFocusSound().then(sound => sound.focus(focus.working));
    if (focusDirty) syncView();
    return;
  }
  if (button?.dataset.shelf) {
    const id = button.closest<HTMLElement>("[data-shelf-id]")?.dataset.shelfId;
    if (button.dataset.shelf === "clear") mutateShelf(() => backend.shelfClear(), t("could_not_clear_file_shelf"));
    if (button.dataset.shelf === "remove" && id) mutateShelf(() => backend.shelfRemove([id]), t("could_not_remove_file_from_the_list"));
    if (button.dataset.shelf === "reveal" && id) void backend.shelfReveal(id).catch(error => reportShelfError(t("could_not_open_file_location"), error));
    return;
  }
  if (button?.hasAttribute("data-notification-read")) {
    notifications.markRead(notificationAllowed);
    paintBadge(null);
    syncView();
    return;
  }
  if (button?.dataset.notificationRemove) {
    notifications.remove(button.dataset.notificationRemove);
    paintBadge(null);
    syncView();
    return;
  }
  if (button?.dataset.homeTab) {
    const selected = button.dataset.homeTab as Tab;
    if (availableTabs(visibleMedia(), false).includes(selected)) {
      if (selected === "music" && data.settings.media.musicMode !== "off") musicMode.reopen();
      open(selected, event.detail === 0);
    }
    return;
  }
  if (button?.dataset.pillar) {
    const pillar = button.dataset.pillar as Pillar;
    const candidates = pillarTabs(pillar, availableTabs());
    if (candidates.length) {
      const preferred = lastPillarTab.get(pillar);
      const target = preferred && candidates.includes(preferred) ? preferred : candidates[0];
      taskFilter = false;
      if (target === "music" && data.settings.media.musicMode !== "off") musicMode.reopen();
      open(target, event.detail === 0);
    }
    return;
  }
  if (button?.dataset.jumpTab) {
    const target = button.dataset.jumpTab as Tab;
    toggleQuickJump(false);
    taskFilter = false;
    if (target === "music" && data.settings.media.musicMode !== "off") musicMode.reopen();
    open(target, true, true);
    return;
  }
  if (button?.dataset.panelTab) {
    toggleQuickJump(false);
    if (taskFilter && button.dataset.panelTab === "notes") drawnTab = undefined;
    taskFilter = false;
    if (button.dataset.panelTab === "music" && data.settings.media.musicMode !== "off") musicMode.reopen();
    open(button.dataset.panelTab as Tab, event.detail === 0, button.dataset.panelTab === linkedTab || !!button.closest(".notch-shortcuts"));
    return;
  }
  const action = button?.dataset.action ?? (!button && view === "hover" ? "expand" : "");
  if (action === "quick-jump") {
    toggleQuickJump();
  } else if (action === "quick-mirror") {
    open("control", event.detail === 0, true);
    void quickMirror.open();
  } else if (action === "calendar-today" || action === "calendar-upcoming") {
    planner.select(action === "calendar-upcoming" ? upcomingAt ?? now() : now());
    open("calendar", true);
  } else if (action === "quick-focus") {
    focusDirty = focus.action("quick-25", focusNow());
    if (focusSound) focusSound.focus(focus.working);
    else if (focus.working) void loadFocusSound().then(sound => sound.focus(focus.working));
    open("focus", true, true);
  } else if (action === "streak-screen") {
    open("screentime", event.detail === 0);
  } else if (action === "home-clipboard") {
    open("clipboard", true);
  } else if (action === "home-todo") {
    open("todo", true);
  } else if (action === "home-notes") {
    if (prefs.notes.enabled) open("notes", true, true);
    else open("device", true, true);
  } else if (action === "lyrics-toggle") {
    fullLyrics = !fullLyrics;
    syncView();
  } else if (action === "music-dismiss") {
    const current = visibleMedia();
    if (current) musicMode.dismiss(current);
    if (view === "detail") {
      resetOpening();
      hovered = true;
    }
    syncView();
    if (event.detail === 0) {
      (surface.querySelector<HTMLElement>(".music-open:not([hidden])") ?? surface.querySelector<HTMLElement>(".bowl-clock"))?.focus({ preventScroll: true });
    }
  } else if (action === "music-open") {
    musicMode.reopen();
    syncView();
    if (event.detail === 0) surface.querySelector<HTMLElement>(".music-dismiss")?.focus({ preventScroll: true });
  } else if (action === "notifications") open("notifications", true);
  else if (action === "expand") open(button?.classList.contains("compact-track") ? "music" : firstTab(), event.detail === 0);
  else if (action === "close") close(event.detail === 0);
  else if (action === "mute") {
    volumeQueue = volumeQueue.then(() => command(async () => {
      const session = sourceSession(data.audio);
      if (session) await backend.setAppVolume(session.pid, session.volume, !session.muted);
    }));
  } else if (action && !mediaBusy && visibleMedia()) {
    mediaBusy = true;
    await command(() => backend.mediaControl(action as MediaAction));
    mediaBusy = false;
  }
});

host.addEventListener("submit", event => {
  const form = event.target as HTMLFormElement;
  if (form.hasAttribute("data-plan-form")) {
    event.preventDefault();
    planner.submit(form);
    return;
  }
  if (form.hasAttribute("data-guard-start")) { event.preventDefault(); void guard.start(form); return; }
  if (!form.hasAttribute("data-focus-custom")) return;
  event.preventDefault();
  focusDirty = focus.action("custom", focusNow(), (form.elements.namedItem("minutes") as HTMLInputElement).valueAsNumber);
  if (focusDirty) {
    syncView();
    surface.querySelector<HTMLElement>('[data-focus="toggle"]')?.focus({ preventScroll: true });
  }
});

for (const type of ["dragstart", "dragend", "dragover", "drop"]) {
  host.addEventListener(type, event => planner.drag(event as DragEvent));
}

host.addEventListener("change", async event => {
  const input = event.target as HTMLInputElement;
  if (!input.hasAttribute("data-auto-hide") || autoHidePending) return;
  input.disabled = autoHidePending = true;
  try {
    const saved = await backend.setSettings({ ...data.settings,
      behavior: { ...data.settings.behavior, hideOnFullscreen: input.checked } });
    receive("settings", saved);
  } catch {
    input.checked = data.settings.behavior.hideOnFullscreen;
    announcement.textContent = t("could_not_save_auto_hide_setting");
  } finally { input.disabled = autoHidePending = false; }
});

function reportShelfError(message: string, error: unknown): void {
  shelfError = message;
  console.error(message, error);
  announcement.textContent = message;
  receive("shelf", shelf);
}

function mutateShelf(command: () => Promise<ShelfItem[]>, failure: string, showFiles = false): void {
  shelfQueue = shelfQueue.then(async () => {
    try {
      const revision = shelfRevision;
      const items = await command();
      shelfError = "";
      receive("shelf", revision === shelfRevision ? items : shelf);
      if (showFiles && visible) open("file", false, true);
    } catch (error) { reportShelfError(failure, error); }
  });
}

function handleFileDrop(event: FileDrop): void {
  if (positionDrag.active || !visible) return;
  if (event.type === "enter") draggedPaths = event.paths;
  const dpr = window.devicePixelRatio || 1;
  dropPoint = event.type === "leave" ? undefined : { x: event.position.x / dpr, y: event.position.y / dpr };
  const point = dropPoint;
  const inTool = detail && (tab === "convert" || tab === "compress");
  const bounds = host.getBoundingClientRect();
  const { x, y, w, h } = dragOver ? { x: bounds.x, y: bounds.y, w: bounds.width, h: bounds.height }
    : dropZone(anchorFor(host.dataset.position), islandCenterX(), false);
  const near = point && (beatShape?.notchShoulder
    ? insideNotch(point.x - beatShape.x, point.y - beatShape.y, beatShape.w, beatShape.h, beatShape.notchShoulder, beatShape.radius)
    : point.x >= x && point.x < x + w && point.y >= y && point.y < y + h);
  if (event.type === "drop" || event.type === "leave") {
    const target = event.type === "drop" && draggedPaths.length && (dragOver || inTool)
      ? paintDropTargets(surface, event.paths, point) : undefined;
    draggedPaths = [];
    dropPoint = undefined;
    dragOver = false;
    if (event.type === "drop") routeDrop(target, event.paths, {
      shelf: paths => mutateShelf(() => backend.shelfAdd(paths), t("could_not_save_file"), true),
      convert: paths => { open("convert", false, true); void loadFileTools().then(tools => tools.add("convert", paths)); },
      compress: paths => { open("compress", false, true); void loadFileTools().then(tools => tools.add("compress", paths)); },
    });
  } else {
    dragOver = !inTool && draggedPaths.length > 0 && !!near;
  }
  activities.available(visible && !dragOver && !charging);
  syncView();
}

host.addEventListener("change", event => {
  if (event.target instanceof HTMLSelectElement && event.target.dataset.fileOption) fileTools?.change(event.target);
});

function range(target: EventTarget | null): HTMLInputElement | null {
  return target instanceof HTMLInputElement && target.dataset.range ? target : null;
}
host.addEventListener("pointerdown", event => range(event.target)?.setAttribute("data-editing", ""));
window.addEventListener("pointerup", () => {
  window.setTimeout(() => {
    surface.querySelectorAll<HTMLInputElement>("[data-editing]").forEach(input => {
      if (!pendingRanges.has(input)) input.removeAttribute("data-editing");
    });
  });
});
host.addEventListener("pointercancel", event => range(event.target)?.removeAttribute("data-editing"));
function renderQuickJump(query = ""): void {
  const list = surface.querySelector<HTMLElement>("[data-quick-jump-list]");
  if (!list) return;
  const term = query.trim().toLowerCase();
  const candidates = availableTabs().filter(key => {
    const meta = tabMetadata.find(item => item.key === key);
    if (!meta) return false;
    if (!term) return true;
    return meta.label.toLowerCase().includes(term) || key.toLowerCase().includes(term);
  });
  list.innerHTML = candidates.length
    ? candidates.slice(0, 8).map(key => {
        const meta = tabMetadata.find(item => item.key === key)!;
        return `<button type="button" class="quick-jump-item" data-jump-tab="${key}">${icon(meta.glyph, 14)}<span>${escape(meta.label)}</span></button>`;
      }).join("")
    : `<p class="quick-jump-empty">${th("no_matching_features")}</p>`;
}

function toggleQuickJump(force?: boolean): void {
  const box = surface.querySelector<HTMLElement>("[data-quick-jump]");
  if (!box) return;
  const next = force ?? box.hidden;
  box.hidden = !next;
  const trigger = surface.querySelector<HTMLButtonElement>('[data-action="quick-jump"]');
  trigger?.setAttribute("aria-pressed", String(next));
  if (next) {
    const input = box.querySelector<HTMLInputElement>("[data-quick-jump-input]")!;
    input.value = "";
    renderQuickJump("");
    input.focus({ preventScroll: true });
  }
  sizeOpenSurface();
}

host.addEventListener("input", event => {
  if (event.target instanceof HTMLInputElement && event.target.hasAttribute("data-quick-jump-input")) {
    renderQuickJump(event.target.value);
    return;
  }
  const input = range(event.target);
  if (input) updateRange(input);
});
host.addEventListener("change", event => {
  const input = range(event.target);
  if (!input) return;
  const value = Number(input.value);
  const media = visibleMedia();
  const session = sourceSession(data.audio);
  const seek = input.dataset.range === "seek";
  input.setAttribute("data-editing", "");
  pendingRanges.set(input, (pendingRanges.get(input) ?? 0) + 1);
  const send = async () => {
    await command(async () => {
      const active = visibleMedia();
      if (!active || active.sourceAppId !== media?.sourceAppId || active.title !== media.title) return;
      if (seek) await backend.mediaSeek(value);
      else {
        const current = sourceSession(data.audio);
        if (current && current.pid === session?.pid) await backend.setAppVolume(current.pid, value / 100, current.muted);
      }
    });
    const pending = (pendingRanges.get(input) ?? 1) - 1;
    if (pending) pendingRanges.set(input, pending);
    else {
      pendingRanges.delete(input);
      input.removeAttribute("data-editing");
    }
  };
  if (seek) seekQueue = seekQueue.then(send);
  else volumeQueue = volumeQueue.then(send);
});

document.addEventListener("keydown", event => {
  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
    event.preventDefault();
    if (view !== "detail") open(tab, false);
    toggleQuickJump();
    return;
  }
  if (event.key === "Enter" && event.target instanceof HTMLInputElement && event.target.hasAttribute("data-quick-jump-input")) {
    const first = surface.querySelector<HTMLButtonElement>("[data-jump-tab]");
    if (first) {
      event.preventDefault();
      first.click();
    }
    return;
  }
  if (event.key === "Escape") {
    const jumpBox = surface.querySelector<HTMLElement>("[data-quick-jump]");
    if (jumpBox && !jumpBox.hidden) {
      toggleQuickJump(false);
      return;
    }
    if (surface.querySelector("[data-note-dialog][open]")) return;
    if (guard.alertLocked) return;
    if (guard.alert) close(true);
    else if (guard.nudge) { guard.hideNudge(); syncView(); }
    else if (activities.current) { focusNext = true; activities.dismiss(); }
    else close(true);
    return;
  }
  const currentTab = (event.target as HTMLElement | null)?.closest<HTMLElement>(".panel-header [data-panel-tab]")?.dataset.panelTab;
  if (currentTab && (event.key === "ArrowLeft" || event.key === "ArrowRight")) {
    const available = availableTabs();
    const index = available.indexOf(currentTab as Tab);
    event.preventDefault();
    taskFilter = false;
    open(available[(index + (event.key === "ArrowRight" ? 1 : -1) + available.length) % available.length], true);
    return;
  }
  if (!mock || !mockMeta || event.ctrlKey || event.altKey || event.metaKey
    || (event.target as Element | null)?.closest("input, textarea, select, [contenteditable]")) return;
  const index = mockMeta.mockKeys.indexOf(event.key);
  if (index !== -1) selectScenario(mockMeta.scenarios[index]);
});

if (mock && mockMeta && new URLSearchParams(location.search).has("controls")) {
  const { labels } = mock;
  const { scenarios, mockKeys } = mockMeta;
  const controls = document.createElement("nav");
  controls.className = "mock-controls";
  controls.setAttribute("aria-label", "Skenario mock");
  controls.innerHTML = scenarios.map((scenario, i) => `<button type="button" data-scenario="${scenario}">${mockKeys[i] ? "<kbd>" + mockKeys[i] + "</kbd> " : ""}${labels[scenario]}</button>`).join("")
    + `<button type="button" data-tray-settings>${icon("gear", 13)} Buka dari tray</button>`;
  controls.addEventListener("click", event => {
    const button = (event.target as Element).closest("button");
    if (button?.dataset.scenario) selectScenario(button.dataset.scenario as Scenario);
    else if (button?.hasAttribute("data-tray-settings")) mock?.openSettings();
  });
  root.append(controls);
}

if (!mock) {
  // The morph only mutates this attribute when entering or leaving the bent shape.
  new MutationObserver(syncBeatVisual).observe(host, { attributes: true, attributeFilter: ["data-bending"] });
}
theme.addEventListener("change", () => { applyAppearance(); paintGlow(automaticMedia()); });
reducedMotion.addEventListener("change", () => {
  if (reducedMotion.matches) {
    openAnimation?.cancel();
    tabAnimation?.cancel();
    exitPanel?.remove();
    exitPanel = undefined;
  }
  bloom.stop();
  beatGlow?.stop();
  syncView();
});
window.addEventListener("pagehide", () => { quickMirror.detach(); beatVisualKey = undefined; publishBeatVisual(null); void notes.flush(); });
window.addEventListener("resize", () => {
  if (pull?.kind === "line") paintPull(pull.distance);
  else syncView();
  adjustMarquee(surface);
});

applyAppearance();
activities.available(visible);
if (mock) selectScenario(mock.scenario);
else syncView();
if (!hasLanguage(initialDefaults.appearance.language)) {
  void ensureLanguage(initialDefaults.appearance.language).then(lang => {
    if (currentLanguage() === lang) {
      if (typeof document !== "undefined") document.documentElement.lang = lang;
      const restore = refreshLanguage();
      syncView();
      restore();
    }
  });
}
syncMockVoice(data.settings);
let voiceActive = false;
watchMainVoice(() => {
  const voice = latestVoice();
  const active = Boolean(voice?.active && !voice.testing);
  if (active !== voiceActive) {
    voiceActive = active;
    paintLiveStatus();
  }
  const slot = surface.querySelector("[data-detail-body]");
  if (slot) paintHomeVoice(slot, data.settings);
});
mockGuard?.connect(receiveGuard);
if (mock && new URLSearchParams(location.search).has("diagnostics")) {
  window.addEventListener("glass-island:mock-language", event => saveLanguage(normalizeLanguage((event as CustomEvent).detail)));
  window.addEventListener("glass-island:mock-next-track", () => { void mock?.mediaControl("next"); });
  window.addEventListener("glass-island:mock-v19", event => {
    const { key, value } = (event as CustomEvent<{ key: "hud" | "deviceConnection" | "privacy" | "downloads"; value: Feed["hud" | "deviceConnection" | "privacy" | "downloads"] }>).detail;
    receive(key, value);
  });
}
void backend.connect(receive).then(() => {
  void guard.load().then(() => { planner.invalidate(); if (view === "hover" || view === "detail") syncView(); });
  if (overlays) {
    void Promise.all([overlays.connect(), notes.load()]).then(() => {
      pollNoteReminders();
      if (notes.loaded) return overlays.restore();
    }).catch(error => console.error("Catatan tempel belum terhubung.", error));
  }
  mutateShelf(() => backend.shelfList(), t("could_not_load_file_shelf"));
}).catch(error => {
  console.error("Koneksi Drop Panels gagal", error);
  announcement.textContent = t("could_not_connect_to_drop_panels_data");
});
void backend.onFileDrop(handleFileDrop).catch(error => reportShelfError(t("file_drag_and_drop_unavailable"), error));
reminders.update(prefs.reminders, now());

function tick(): void {
  const timestamp = now();
  const mediaExpired = pausedAt !== null && timestamp - pausedAt >= pauseWindow;
  if (mediaExpired) pausedAt = null;
  const focusChanged = focus.tick(focusNow());
  focusSound?.focus(focus.working);
  if (view === "detail" && tab === "focus") {
    const date = localDay(focusNow(), zone);
    if (focusDate && focusDate !== date) focusDirty = true;
    focusDate = date;
  }
  if (focusChanged) {
    planner.invalidate();
    if (view === "detail" && tab === "focus") focusDirty = true;
  }
  reminders.tick(prefs.reminders, coordinates(), timestamp, data.settings.weather.city?.trim() || data.weather?.locationName?.trim());
  notesPanel?.tick();
  mockGuard?.pollBlocker();
  const beforeNudge = guard.nudge;
  guard.pollNudge(visible && !document.hidden && !detail && !charging && !dragOver && !activities.current);
  if (beforeNudge !== guard.nudge) syncView();
  if (!document.hidden && (focus.running || focusChanged || view === "hover" || view === "detail")) syncView();
  else if (mediaExpired && view !== "hidden") {
    paintGlow(null);
    paintLiveStatus();
  }
  if (!document.hidden && view === "idle" && (isNotch() || (host.dataset.idleStyle === "droplet" && host.dataset.palette === "solid"))) paintIdlePill();
}
window.setInterval(tick, 1000);
window.setInterval(pollNoteReminders, 20_000);
document.addEventListener("visibilitychange", () => {
  if (document.hidden) beatGlow?.stop();
  syncBeatVisual();
  tick();
  if (!document.hidden) pollNoteReminders();
});
