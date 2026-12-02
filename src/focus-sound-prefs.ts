export const soundKey = "drop-panels:focus-sound";
export const lengths = [15, 30, 60, 0];
export const maxCustom = 20;
export const defaultTrack = "musik:lofi";
export const presets = [
  { id: "3fnor9SW55U", title: "Lofi chill", author: "Rainy Lofi Desk" },
  { id: "mnFy62qe5N0", title: "Minecraft chill", author: "Drift Away Ambience" },
  { id: "4yjfQ90CFk0", title: "Rain forest", author: "Rainy Bedroom" },
  { id: "7NOSDKb0HlU", title: "Lofi study (live)", author: "Chillhop Music" },
  { id: "5yx6BWlEVcY", title: "Jazzy lofi (live)", author: "Chillhop Music" },
  { id: "4xDzrJKXOOY", title: "Synthwave (live)", author: "Lofi Girl" },
];

export type Video = { id: string; title: string };
export type Position = { x: number; y: number };
const presetIds = new Set(presets.map(video => video.id));
const videoId = /^[\w-]{11}$/;
export const natureIds = ["hujan", "hutan", "api", "kafe", "ombak", "sungai"];
// [Claude 2026-11-30] Musik chill offline (CC0/CC BY) di public/ambience, grup "musik" di manifest.
export const musicIds = ["lofi", "synthwave", "lobby", "bossa", "brunch", "dreamy", "lemon", "floating", "meditasi", "wallpaper", "smooth"];
export type TrackGroup = "musik" | "alam";
export type Track = {
  id: string; group: TrackGroup; label: string; file: string; durationSec: number; license: string;
  licenseUrl: string; source: string; author: string; lufs: number | string;
};

export function acceptTrack(row: Partial<Track> | null): Track | null {
  if (!row || typeof row.id !== "string") return null;
  const group: TrackGroup | null = row.group === "musik" ? "musik" : row.group === undefined || row.group === "alam" ? "alam" : null;
  if (!group || !(group === "musik" ? musicIds : natureIds).includes(row.id)) return null;
  if (typeof row.file !== "string" || !/^[\w-]+\.(ogg|wav)$/i.test(row.file)) return null;
  if (![row.label, row.license, row.author].every(value => typeof value === "string" && value.trim() !== "")) return null;
  if (typeof row.licenseUrl !== "string" || !/^https:\/\//i.test(row.licenseUrl)) return null;
  return { ...(row as Track), group };
}

export function watchUrl(id: string): string {
  return "https://www.youtube.com/watch?v=" + id;
}

export function parseYouTubeId(input: string): string | null {
  const value = input.trim();
  if (videoId.test(value)) return value;
  try {
    const url = new URL(/^[a-z][a-z\d+.-]*:/i.test(value) ? value : "https://" + value);
    if (!["https:", "http:"].includes(url.protocol) || url.username || url.password || url.port) return null;
    const yt = ["youtube.com", "www.youtube.com", "m.youtube.com", "music.youtube.com"].includes(url.hostname);
    const pathname = url.pathname.replace(/\/$/, "");
    const id = url.hostname === "youtu.be" ? pathname.slice(1)
      : yt && pathname === "/watch" ? url.searchParams.get("v")
        : yt ? /^\/(?:live|shorts)\/([\w-]+)$/.exec(pathname)?.[1] : null;
    return id && videoId.test(id) ? id : null;
  } catch {
    return null;
  }
}

export function readSoundPrefs(raw: string | null) {
  let saved;
  try { saved = JSON.parse(raw ?? "null"); } catch { /* Pakai nilai bawaan. */ }
  const seen = new Set(presetIds);
  const custom: Video[] = [];
  for (const entry of Array.isArray(saved?.custom) ? saved.custom : []) {
    if (typeof entry?.id !== "string" || !videoId.test(entry.id) || seen.has(entry.id)) continue;
    seen.add(entry.id);
    const title = typeof entry.title === "string" ? entry.title.trim().slice(0, 200) : "";
    custom.push({ id: entry.id, title: title || entry.id });
    if (custom.length === maxCustom) break;
  }
  const hidden: string[] = [...new Set<string>((Array.isArray(saved?.hidden) ? saved.hidden : [])
    .filter((id: string) => presetIds.has(id)))];
  const track = typeof saved?.track === "string" && (
    (saved.track.startsWith("yt:") && seen.has(saved.track.slice(3))) ||
    natureIds.some(id => saved.track === "alam:" + id) ||
    musicIds.some(id => saved.track === "musik:" + id)
  ) ? String(saved.track) : defaultTrack;
  const position: Position | null = Number.isSafeInteger(saved?.position?.x) && Number.isSafeInteger(saved?.position?.y)
    ? { x: saved.position.x, y: saved.position.y } : null;
  return {
    track, custom, hidden, position,
    volume: Number.isFinite(saved?.volume) ? Math.min(1, Math.max(0, Number(saved.volume))) : .35,
    minutes: lengths.includes(saved?.minutes) ? Number(saved.minutes) : 15,
    linked: saved?.linked === true,
    alwaysOnTop: saved?.alwaysOnTop !== false,
  };
}
