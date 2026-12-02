import { normalizeLanguage } from "./i18n";
// [Diubah oleh Gemini - 2026-11-29] Dipindahkan dari src/v6/appearance.ts untuk menyatukan satu sumber kebenaran di src/.
// [Diubah oleh Gemini - 2026-12-01] Tambah normalisasi bowlStyle/bowlDensity v18 & resolver warna garis bloom reaktif lintas kondisi (pelanggaran/notif/pengingat/musik+equalizer/fokus/tugas/baterai).
// [Diubah oleh Gemini - 2026-12-02] Tambah normalisasi notchIdleIndicator untuk indikator tengah Apple MacBook Notch yang dapat diatur pengguna.
import type { AudioSession, BloomState, BowlDensity, BowlStyle, IslandPosition, LayoutMode, MediaState, NotchIdleIndicator, Settings, SourceKind, SystemStats } from "./contract";
import { clamp } from "./format";
import { liftAccent } from "./glow-lift";

export const neutralGlow = "#c5ddfa";
const sourceGlow: Partial<Record<SourceKind, string>> = {
  spotify: "#1DB954", youtube_music: "#ff5078", youtube: "#ff3939", media_player: "#8d9dff",
};

export function hexGlow(value: unknown): string | null {
  return typeof value === "string" && /^#[\da-f]{6}$/i.test(value) ? value.toUpperCase() : null;
}

export type SurfaceAppearance = Pick<Settings["appearance"], "surface" | "surfaceOpacity" | "palette" | "bowlStyle" | "bowlDensity" | "layoutMode" | "notchStyle" | "notchIdleIndicator">;

export const defaultLayoutMode: LayoutMode =
  typeof __GI_DEFAULT_LAYOUT__ === "undefined" ? "bowl" : __GI_DEFAULT_LAYOUT__;

export function normalizeLayoutMode(value: unknown): LayoutMode {
  return value === "macbook-notch" ? value : "bowl";
}

export function normalizeNotchStyle(value: unknown): BowlStyle {
  return value === "liquid-glass" || value === "titanium" ? value : "apple-notch";
}

export function normalizeNotchIdleIndicator(value: unknown): NotchIdleIndicator {
  switch (value) {
    case "clock-weather":
    case "weather":
    case "system":
    case "notifications":
    case "none":
      return value;
    default:
      return "clock";
  }
}

export function layoutPosition(position: IslandPosition = "top-center", layout?: LayoutMode): IslandPosition {
  if (layout !== "macbook-notch") return position;
  if (position.includes("left")) return "top-left";
  return position.includes("right") ? "top-right" : "top-center";
}

const positions: readonly IslandPosition[] = [
  "top-left", "top-center", "top-right", "left-center", "right-center",
  "corner-top-left", "corner-top-right", "corner-bottom-left", "corner-bottom-right",
];

export function normalizeBowlStyle(value: unknown): BowlStyle {
  return value === "apple-notch" || value === "titanium" ? value : "liquid-glass";
}

export function normalizeBowlDensity(value: unknown): BowlDensity {
  return value === "dense" ? "dense" : "clean";
}

export function normalizeAppearance(appearance: Settings["appearance"]): Settings["appearance"] {
  return {
    ...appearance,
    acrylic: false,
    palette: appearance.palette === "mono" || appearance.palette === "classic" || appearance.palette === "glass" ? appearance.palette : "solid",
    bowlStyle: normalizeBowlStyle(appearance.bowlStyle),
    bowlDensity: normalizeBowlDensity(appearance.bowlDensity),
    layoutMode: normalizeLayoutMode(appearance.layoutMode),
    notchStyle: normalizeNotchStyle(appearance.notchStyle),
    notchIdleIndicator: normalizeNotchIdleIndicator(appearance.notchIdleIndicator),
    language: normalizeLanguage(appearance.language),
    position: appearance.position && positions.includes(appearance.position) ? appearance.position : "top-center",
    idleStyle: appearance.idleStyle === "droplet" ? "droplet" : "glowline",
    glowColor: hexGlow(appearance.glowColor),
    surface: appearance.surface === "clear" ? "clear" : "glass",
    surfaceOpacity: Number.isFinite(appearance.surfaceOpacity) ? clamp(appearance.surfaceOpacity, .1, 1) : .85,
  };
}

export function mediaGlowColor(media: MediaState): string {
  const fallback = sourceGlow[media.sourceKind] ?? neutralGlow;
  return liftAccent(media.accentColor, fallback);
}

export function glowColor(custom: string | null, media: MediaState | null, system: SystemStats | null): string {
  if (custom) return custom;
  if (system?.batteryPct != null && system.batteryPct < 15 && system.charging === false) return "#ffc06c";
  return media ? mediaGlowColor(media) : neutralGlow;
}

export interface BloomContext {
  custom: string | null;
  media: MediaState | null;
  system: SystemStats | null;
  violation?: boolean;
  notificationColor?: string | null;
  unreadNotificationColor?: string | null;
  reminderColor?: string | null;
  focusActive?: boolean;
  pendingTasks?: number;
  monochromeNeutral?: string | null;
}

export interface BloomSignal {
  state: BloomState;
  color: string;
  beatReactive: boolean;
}

/** Menentukan warna & status garis bloom idle sesuai prioritas kondisi nyata pengguna.
 *  Saat musik diputar, warna sampul lagu memandu garis bloom + denyut beat memanjang (tidak tertutup unread pasif). */
export function resolveBloomSignal(ctx: BloomContext): BloomSignal {
  const beatReactive = ctx.media?.status === "playing";
  const pick = (state: BloomState, autoColor: string): BloomSignal => ({
    state,
    color: ctx.custom ?? autoColor,
    beatReactive,
  });
  if (ctx.violation) return pick("violation", "#FF453A");
  if (ctx.notificationColor) return pick("notif", hexGlow(ctx.notificationColor) ?? "#38BDF8");
  if (ctx.reminderColor) return pick("reminder", hexGlow(ctx.reminderColor) ?? "#38BDF8");
  if (ctx.media && ctx.media.status === "playing") return pick("music", mediaGlowColor(ctx.media));
  if (ctx.unreadNotificationColor) return pick("notif", hexGlow(ctx.unreadNotificationColor) ?? "#38BDF8");
  if (ctx.media) return pick("music", mediaGlowColor(ctx.media));
  if (ctx.focusActive) return pick("focus", "#F59E0B");
  if ((ctx.pendingTasks ?? 0) > 0) return pick("task", "#34D399");
  if (ctx.system?.batteryPct != null && ctx.system.batteryPct < 15 && ctx.system.charging === false) {
    return pick("low-battery", "#FFC06C");
  }
  return pick("idle", ctx.monochromeNeutral ?? neutralGlow);
}

export function sourceSession(sessions: AudioSession[]): AudioSession | undefined {
  return sessions.find(session => session.isMediaSource && session.active)
    ?? sessions.find(session => session.isMediaSource);
}

export function sourcePeak(sessions: AudioSession[]): number {
  return clamp(sessions.reduce((peak, session) =>
    session.isMediaSource && session.active ? Math.max(peak, session.peak) : peak, 0), 0, 1);
}
