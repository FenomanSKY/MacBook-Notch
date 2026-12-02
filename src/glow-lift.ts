// [Claude 2026-11-30] Aksen cover lagu bisa hampir hitam (#302F35) sehingga garis glow dan denyut beat tak terlihat
// di layar gelap. Aksen keabu-abuan diganti cadangan; aksen berwarna dicerahkan dengan hue tetap.
const MIN_LUMINANCE = .2;
const MIN_SATURATION = .3;

const toLinear = (c: number) => c <= .04045 ? c / 12.92 : ((c + .055) / 1.055) ** 2.4;
const luminance = ([r, g, b]: number[]) => .2126 * toLinear(r) + .7152 * toLinear(g) + .0722 * toLinear(b);

function hsl([r, g, b]: number[]): [number, number, number] {
  const max = Math.max(r, g, b), min = Math.min(r, g, b), l = (max + min) / 2, d = max - min;
  if (d === 0) return [0, 0, l];
  const s = d / (1 - Math.abs(2 * l - 1));
  const h = max === r ? ((g - b) / d + 6) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return [h * 60, s, l];
}

function rgb(h: number, s: number, l: number): number[] {
  const c = (1 - Math.abs(2 * l - 1)) * s, x = c * (1 - Math.abs((h / 60) % 2 - 1)), m = l - c / 2;
  const [r, g, b] = h < 60 ? [c, x, 0] : h < 120 ? [x, c, 0] : h < 180 ? [0, c, x] : h < 240 ? [0, x, c] : h < 300 ? [x, 0, c] : [c, 0, x];
  return [r + m, g + m, b + m];
}

const hex = (channels: number[]) => "#" + channels.map(c => Math.round(c * 255).toString(16).padStart(2, "0")).join("").toUpperCase();

export function liftAccent(value: unknown, fallback: string): string {
  if (typeof value !== "string" || !/^#[\da-f]{6}$/i.test(value)) return fallback;
  const channels = [1, 3, 5].map(i => parseInt(value.slice(i, i + 2), 16) / 255);
  if (luminance(channels) >= MIN_LUMINANCE) return value.toUpperCase();
  const [h, s, l] = hsl(channels);
  if (s < MIN_SATURATION) return fallback;
  for (let next = l; next <= .9; next += .02) {
    const lifted = rgb(h, s, next);
    if (luminance(lifted) >= MIN_LUMINANCE) return hex(lifted);
  }
  return fallback;
}
