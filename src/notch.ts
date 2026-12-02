// [Diubah oleh Gemini - 2026-12-02] Hapus lensa kamera virtual notch; ganti indikator tengah configurable (jam/cuaca/CPU-RAM/notifikasi/polos) + penyesuaian lebar Live Wings.
import type { NotchIdleIndicator } from "./contract";
import { escape } from "./format";
import { icon, weatherIcon } from "./icons";

export const notchIdle = { w: 184, h: 30, radius: 14, shoulder: 7 };
export const notchHover = { w: 460, clean: 160, dense: 244, radius: 24, shoulder: 12 };
export const notchToastRow = 42;

export interface NotchIndicatorInput {
  mode: NotchIdleIndicator;
  timeText: string;
  weather: { code: number; isDay: boolean; tempText: string } | null;
  system: { cpuPct: number; ramPct: number } | null;
  unreadCount: number;
  compact: boolean;
}

export function notchWingsWidth(count: number, indicator: NotchIdleIndicator): number {
  if (!count) return 0;
  if (indicator === "none") return count > 3 ? 316 : 280;
  return count > 3 ? 356 : 316;
}

export function renderNotchIndicator(input: NotchIndicatorInput): string {
  const { mode, timeText, weather, system, unreadCount, compact } = input;
  if (mode === "none") return "";
  const compactAttr = compact ? " data-compact" : "";
  switch (mode) {
    case "clock":
      return `<span class="notch-indicator" data-notch-indicator="clock"${compactAttr} aria-hidden="true"><time>${escape(timeText)}</time></span>`;
    case "clock-weather":
      if (compact || !weather) {
        return `<span class="notch-indicator" data-notch-indicator="clock-weather"${compactAttr} aria-hidden="true"><time>${escape(timeText)}</time></span>`;
      }
      return `<span class="notch-indicator" data-notch-indicator="clock-weather" aria-hidden="true"><time>${escape(timeText)}</time><span class="notch-ind-sep">·</span><span class="notch-ind-pair">${weatherIcon(weather.code, weather.isDay, 12)}<span>${escape(weather.tempText)}</span></span></span>`;
    case "weather":
      return weather
        ? `<span class="notch-indicator" data-notch-indicator="weather"${compactAttr} aria-hidden="true">${weatherIcon(weather.code, weather.isDay, 12)}<span>${escape(weather.tempText)}</span></span>`
        : `<span class="notch-indicator" data-notch-indicator="weather"${compactAttr} aria-hidden="true">${icon("cloud", 12)}<span>—</span></span>`;
    case "system": {
      if (!system) {
        return `<span class="notch-indicator" data-notch-indicator="system"${compactAttr} aria-hidden="true">${icon("chip", 12)}<span>—</span></span>`;
      }
      const cpu = Math.round(system.cpuPct);
      const ram = Math.round(system.ramPct);
      if (compact) {
        return `<span class="notch-indicator" data-notch-indicator="system" data-compact aria-hidden="true"><strong>${cpu}%</strong><span class="notch-ind-sep">·</span><strong>${ram}%</strong></span>`;
      }
      return `<span class="notch-indicator" data-notch-indicator="system" aria-hidden="true"><span class="notch-ind-label">CPU</span><strong>${cpu}%</strong><span class="notch-ind-sep">·</span><span class="notch-ind-label">RAM</span><strong>${ram}%</strong></span>`;
    }
    case "notifications": {
      const countText = unreadCount > 99 ? "99+" : String(Math.max(0, unreadCount));
      const unreadAttr = unreadCount > 0 ? ' data-has-unread="true"' : "";
      return `<span class="notch-indicator" data-notch-indicator="notifications"${unreadAttr}${compactAttr} aria-hidden="true">${icon("bell", 12)}<strong>${countText}</strong></span>`;
    }
  }
}

export const notchOverlay = `<svg class="notch-outline" aria-hidden="true">
  <path class="notch-border"/><path class="notch-highlight"/><path class="notch-accent" pathLength="100"/>
</svg>`;

/** The shoulders turn inward around (0,s) and (w,s). The lower corners turn around (s+r,h-r) and its reflection.
 * Offsetting changes the radii while keeping these four centers and the tangents fixed. */
export function notchOutline(w: number, h: number, s: number, r: number, inset = 0): string {
  const left = s + inset;
  const right = w - left;
  const bottom = h - inset;
  const shoulder = s + inset;
  const corner = r - inset;
  const atBezel = Math.sqrt(shoulder * shoulder - s * s);
  return `M ${atBezel} 0 A ${shoulder} ${shoulder} 0 0 1 ${left} ${s}
    V ${h - r} A ${corner} ${corner} 0 0 0 ${s + r} ${bottom}
    H ${w - s - r} A ${corner} ${corner} 0 0 0 ${right} ${h - r}
    V ${s} A ${shoulder} ${shoulder} 0 0 1 ${w - atBezel} 0`;
}

export function insideNotch(x: number, y: number, w: number, h: number, s: number, r: number): boolean {
  if (y < 0 || y >= h) return false;
  const depth = y - (h - r);
  const inset = y < s ? Math.sqrt(s * s - (s - y) ** 2)
    : depth > 0 ? s + r - Math.sqrt(r * r - depth * depth) : s;
  return x >= inset && x < w - inset;
}
