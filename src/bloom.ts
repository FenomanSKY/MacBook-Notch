import { hexGlow } from "./appearance";
import type { NotificationItem } from "./contract";
import { clamp, imageUrl } from "./format";
import { appKey, type Preferences } from "./preferences";

const appPalette: Record<string, string> = {
  whatsapp: "#25D366", telegram: "#2AABEE", discord: "#5865F2", gmail: "#EA4335", outlook: "#0078D4",
  slack: "#36C5F0", line: "#06C755", instagram: "#E1306C", teams: "#6264A7", "microsoft teams": "#6264A7",
  kalender: "#4285F4", calendar: "#4285F4", signal: "#3A76F0", spotify: "#1DB954",
};
const iconColors = new Map<string, Promise<string | null>>();

async function sampleIcon(url: string): Promise<string | null> {
  const icon = new Image();
  try {
    icon.src = url;
    await icon.decode();
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 16;
    const ctx = canvas.getContext("2d")!;
    ctx.drawImage(icon, 0, 0, 16, 16);
    const { data } = ctx.getImageData(0, 0, 16, 16);
    const colors = new Map<number, { weight: number; rgb: number[] }>();
    for (let i = 0; i < data.length; i += 4) {
      const [r, g, b, alpha] = data.subarray(i, i + 4);
      const saturation = Math.max(r, g, b) - Math.min(r, g, b);
      if (alpha < 96 || saturation < 24) continue;
      const key = (r >> 5) * 64 + (g >> 5) * 8 + (b >> 5);
      const weight = alpha * saturation;
      const bin = colors.get(key);
      if (bin) {
        bin.weight += weight;
        bin.rgb[0] += r * weight;
        bin.rgb[1] += g * weight;
        bin.rgb[2] += b * weight;
      } else colors.set(key, { weight, rgb: [r * weight, g * weight, b * weight] });
    }
    const dominant = [...colors.values()].sort((a, b) => b.weight - a.weight)[0];
    return dominant ? "#" + dominant.rgb.map(channel => Math.round(channel / dominant.weight).toString(16).padStart(2, "0")).join("").toUpperCase() : null;
  } catch { return null; }
}

export function notificationColor(item: NotificationItem, settings: Preferences["notifications"]): string | Promise<string | null> | null {
  const key = appKey(item.appName);
  const override = Object.entries(settings.appColors).find(([name]) => appKey(name) === key)?.[1];
  const color = hexGlow(override) ?? hexGlow(settings.bloomColor) ?? (Object.hasOwn(appPalette, key) ? appPalette[key] : null);
  if (color) return color;
  const url = imageUrl(item.appIcon);
  if (!url) return null;
  let sampled = iconColors.get(key);
  if (!sampled) {
    sampled = sampleIcon(url);
    iconColors.set(key, sampled);
  }
  return sampled;
}

export class Bloom {
  #animation?: Animation;

  constructor(private layer: HTMLElement, private reducedMotion: MediaQueryList) {}

  show(color: string, intensity: number): void {
    this.stop();
    if (!(intensity > 0)) return;
    this.layer.style.setProperty("--bloom-color", color);
    const amount = clamp(intensity, 0, 1);
    const reduced = this.reducedMotion.matches;
    this.#animation = this.layer.animate([
      { opacity: 0, transform: reduced ? "none" : "scale(.66, .53)", offset: 0, easing: "ease-out" },
      { opacity: amount, transform: reduced ? "none" : "scale(.91, .85)", offset: .2, easing: "ease-out" },
      { opacity: amount * .49, transform: reduced ? "none" : "scale(1.06, 1.03)", offset: .47, easing: "ease-in-out" },
      { opacity: 0, transform: reduced ? "none" : "scale(1.24, 1.15)", offset: 1 },
    ], { duration: reduced ? 420 : 1500 });
    this.#animation.onfinish = () => { this.#animation = undefined; };
  }

  stop(): void {
    if (!this.#animation) return;
    this.#animation.onfinish = null;
    this.#animation.cancel();
    this.#animation = undefined;
  }
}
