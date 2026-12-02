// [Diubah oleh Gemini - 2026-11-29] Dipindahkan dari src/v6/format.ts untuk menyatukan satu sumber kebenaran di src/.
import { escapeHtml, locale, numberFormat, t } from "./i18n";
import type { MediaState, Settings } from "./contract";

export const escape = escapeHtml;
export const clamp = (value: number, min: number, max: number): number => Math.max(min, Math.min(max, value));
export const numeric = (value: number): string => numberFormat(value, { maximumFractionDigits: 1 });
export const compactNumber = (value: number): string => numberFormat(value, { notation: "compact", maximumFractionDigits: 1 });
export const cost = (value: number): string => numberFormat(value, { style: "currency", currency: "USD" });
export const percent = (value: number | null | undefined): string => value == null ? "—" : numberFormat(clamp(value, 0, 100) / 100, { style: "percent" });
export const temperature = (c: number, units: Settings["weather"]["units"]): string =>
  `${Math.round(units === "imperial" ? c * 9 / 5 + 32 : c)}°`;
export const windSpeed = (kmh: number, units: Settings["weather"]["units"]): string =>
  units === "imperial" ? `${numeric(kmh / 1.609344)} ${t("mph")}` : `${numeric(kmh)} ${t("kilometers_per_hour")}`;

export function transferRate(value: number | undefined): string {
  if (value === undefined || !Number.isFinite(value)) return "—";
  const units = ["B/s", "KB/s", "MB/s", "GB/s", "TB/s"];
  let unit = 0;
  let amount = Math.max(0, value);
  while (amount >= 999.95 && unit < units.length - 1) {
    amount /= 1000;
    unit++;
  }
  return numeric(amount) + " " + units[unit];
}

export function textTime(ms: number): string {
  const seconds = Math.max(0, Math.floor(ms / 1000));
  const minutes = Math.floor(seconds / 60);
  const rest = String(seconds % 60).padStart(2, "0");
  return minutes < 60 ? `${minutes}:${rest}` : `${Math.floor(minutes / 60)}:${String(minutes % 60).padStart(2, "0")}:${rest}`;
}

export function position(media: MediaState, time: number): number | null {
  if (media.positionMs === null) return null;
  const elapsed = media.status === "playing" ? Math.max(0, time - media.updatedAt) : 0;
  return clamp(media.positionMs + elapsed, 0, media.durationMs ?? Infinity);
}

export function imageUrl(value: string | null): string | null {
  return value !== null && /^data:image\/(?:png|jpeg|jpg|webp|gif|x-icon|vnd\.microsoft\.icon);base64,[a-z0-9+/=]+$/i.test(value)
    ? value : null;
}

const dateFormats = new Map<string, Intl.DateTimeFormat>();
export function clock(time: number, options: Intl.DateTimeFormatOptions, mock: boolean): string {
  const key = JSON.stringify([locale(), mock, options]);
  let formatter = dateFormats.get(key);
  if (!formatter) {
    formatter = new Intl.DateTimeFormat(locale(), { ...options, ...(mock ? { timeZone: "Asia/Jakarta" } : {}) });
    dateFormats.set(key, formatter);
  }
  return formatter.format(time);
}
