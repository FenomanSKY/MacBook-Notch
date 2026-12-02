import { t, th } from "./i18n";
// [Diubah oleh Gemini - 2026-11-29] Dipindahkan dari src/v6/media.ts untuk menyatukan satu sumber kebenaran di src/.
import { sourceSession } from "./appearance";
import type { AudioSession, MediaState, RepeatMode, Settings, SourceKind } from "./contract";
import { clamp, escape, imageUrl, position, textTime } from "./format";
import { icon, type Glyph } from "./icons";

type Skin = "spotify" | "youtube_music" | "youtube" | "media_player" | "generic";
const skins: Partial<Record<SourceKind, Skin>> = {
  spotify: "spotify", youtube_music: "youtube_music", youtube: "youtube", media_player: "media_player",
};

function button(action: string): string {
  return `<button class="icon-button control ${action === "play_pause" ? "play-control" : ""}" data-action="${action}" type="button"></button>`;
}

function cover(media: MediaState, skin: Skin): string {
  const art = imageUrl(media.thumbnail);
  const coverIcons: Record<Skin, Glyph> = { spotify: "spotify", youtube_music: "disc", youtube: "play", media_player: "mediaPlayer", generic: "music" };
  return `<div class="cover cover-${skin}">${art ? `<img src="${escape(art)}" alt="">` : `<span class="cover-art">${icon(coverIcons[skin], 20)}</span>`}</div>`;
}

export function renderMedia(media: MediaState, audio: AudioSession[], settings: Settings, detail: boolean, notch = false): string {
  const skin = settings.media.specialSkins ? skins[media.sourceKind] ?? "generic" : "generic";
  const title = media.title || media.sourceName || t("media");
  const byline = media.artist || media.album || media.sourceName;
  const transport = button("prev") + button("play_pause") + button("next");
  const seek = `<div class="seek-row"><span data-elapsed>—</span>
    <input class="media-range" type="range" data-range="seek" aria-label="${th("playback_position")}" min="0" max="1" step="1" value="0" disabled>
    <span data-duration>—</span></div>`;
  const opening = `class="media-player skin-${skin} ${detail ? "media-detail" : "media-compact"}"`;
  if (!detail && notch) {
    const identity = cover(media, skin);
    return `<div class="media-player skin-${skin} media-compact notch-media">
      <button class="compact-track notch-album" type="button" data-action="expand" aria-label="${th("open_music_panel")}">${identity}</button>
      <div class="media-text"><span class="track-title" title="${escape(title)}">${escape(title)}</span>
        <span class="track-byline" title="${escape(byline)}">${escape(byline)}</span><span class="lyrics-compact" data-lyrics-compact hidden></span></div>
      <div class="transport">${transport}</div>
      <div class="notch-record" aria-hidden="true"><div class="notch-disc">${identity}<span class="notch-spindle"></span></div><span class="notch-reflection"></span></div>
      ${seek}
    </div>`;
  }
  if (!detail) {
    return `<div ${opening}>
      <div class="vinyl-stage" aria-hidden="true"><div class="vinyl-disc"></div></div>
      <button class="compact-track" type="button" data-action="expand" aria-label="${th("open_music_panel")}">${cover(media, skin)}<span class="media-text"><span class="track-title" title="${escape(title)}">${escape(title)}</span><span class="track-byline" title="${escape(byline)}">${escape(byline)}</span><span class="lyrics-compact" data-lyrics-compact hidden></span><span class="media-equalizer" aria-hidden="true">${icon("equalizer", 20)}</span></span></button>
      <div class="compact-transport"><div class="transport">${transport}</div>
      <div class="media-progress" role="progressbar" aria-label="${th("playback_progress")}" aria-valuemin="0" aria-valuemax="100"><i></i></div></div>
    </div>`;
  }
  const sourceGlyph: Record<Skin, Glyph> = { spotify: "spotify", youtube_music: "disc", youtube: "video", media_player: "mediaPlayer", generic: "music" };
  const sourceArt = imageUrl(sourceSession(audio)?.icon ?? null);
  const source = sourceArt ? `<img src="${escape(sourceArt)}" alt="">` : icon(sourceGlyph[skin], 14);
  return `<div ${opening}>
    <div class="track-identity">${cover(media, skin)}<div class="media-text">
      <span class="source-caption">${source}<span>${escape(media.sourceName)}</span></span>
      <span class="track-title" title="${escape(title)}">${escape(title)}</span>
      <span class="track-byline" title="${escape(byline)}">${escape(byline)}</span></div></div>
    ${seek}
    <div class="detail-transport"><div class="transport">${button("shuffle_toggle")}${transport}${button("repeat_cycle")}</div></div>
    <div class="volume-row">${button("mute")}
      <input class="media-range" type="range" data-range="volume" aria-label="${th("app_volume")}" min="0" max="100" step="1" value="0" disabled>
      <span data-volume>—</span>
    </div>
    <div class="lyrics-panel" data-lyrics-detail aria-label="${th("synced_lyrics")}" hidden></div>
  </div>`;
}

export function adjustMarquee(container: HTMLElement): void {
  for (const lane of container.querySelectorAll<HTMLElement>(".text-lane")) {
    const label = lane.querySelector<HTMLElement>(":scope > span > span:first-child")!;
    const overflow = lane.clientWidth > 0 ? label.offsetWidth - lane.clientWidth : 0;
    lane.toggleAttribute("data-marquee", overflow > 2);
    if (overflow > 2) {
      lane.style.setProperty("--marquee-distance", `${label.offsetWidth + 24}px`);
      lane.style.setProperty("--marquee-time", `${Math.max(7, label.offsetWidth / 24)}s`);
    }
  }
}

function control(player: HTMLElement, action: string, label: string, glyph: Glyph, enabled: boolean, pressed?: boolean): void {
  const node = player.querySelector<HTMLButtonElement>(`[data-action=${action}]`)!;
  node.disabled = !enabled;
  if (node.getAttribute("aria-label") !== label) {
    node.setAttribute("aria-label", label);
    node.title = label;
    node.innerHTML = icon(glyph, action === "play_pause" && player.classList.contains("media-detail") ? 22 : 15);
  }
  if (pressed !== undefined) node.setAttribute("aria-pressed", String(pressed));
}

const repeatLabel: Record<RepeatMode, string> = { get none() { return t("repeat_off"); }, get list() { return t("repeat_playlist"); }, get track() { return t("repeat_track"); } };

export function updateRange(input: HTMLInputElement): void {
  const amount = Number(input.value);
  input.style.setProperty("--progress", String(amount / (Number(input.max) || 1)));
  const player = input.closest(".media-player")!;
  if (input.dataset.range === "seek") {
    player.querySelector("[data-elapsed]")!.textContent = input.disabled ? "—" : textTime(amount);
    input.setAttribute("aria-valuetext", textTime(amount));
  } else {
    player.querySelector("[data-volume]")!.textContent = input.disabled ? "—" : `${amount}%`;
    input.setAttribute("aria-valuetext", `${amount}%`);
  }
}

function updateSeek(player: HTMLElement, media: MediaState, value: number | null): void {
  const seek = player.querySelector<HTMLInputElement>("[data-range=seek]")!;
  const duration = media.durationMs;
  seek.disabled = !media.canSeek || !duration;
  if (!seek.hasAttribute("data-editing")) {
    seek.max = String(duration || 1);
    seek.value = String(value ?? 0);
    updateRange(seek);
    player.querySelector("[data-elapsed]")!.textContent = value === null ? "—" : textTime(value);
  }
  player.querySelector("[data-duration]")!.textContent = duration && value !== null ? "−" + textTime(duration - value) : "—";
}

// [Diubah oleh Gemini - 2026-11-29] Hindari penulisan atribut/style DOM yang nilainya tidak berubah agar vinyl tidak memicu layout/paint berulang.
export function updateMedia(player: HTMLElement, media: MediaState, audio: AudioSession[], now: number): void {
  const playing = media.status === "playing";
  const playingFlag = String(playing);
  if (player.dataset.playing !== playingFlag) player.dataset.playing = playingFlag;
  control(player, "prev", t("previous"), "skipPrev", media.canPrev);
  control(player, "play_pause", playing ? t("pause") : t("play"), playing ? "pause" : "play", media.canPlayPause);
  control(player, "next", t("next"), "skipNext", media.canNext);
  const value = position(media, now);
  const duration = media.durationMs;
  const progress = duration && value !== null ? clamp(value / duration, 0, 1) : 0;
  const bar = player.querySelector<HTMLElement>(".media-progress");
  if (bar) {
    const hideBar = !duration || value === null;
    if (bar.hidden !== hideBar) bar.hidden = hideBar;
    const nextProgress = progress.toFixed(3);
    if (bar.style.getPropertyValue("--progress") !== nextProgress) bar.style.setProperty("--progress", nextProgress);
    const nextNow = String(Math.round(progress * 100));
    if (bar.getAttribute("aria-valuenow") !== nextNow) bar.setAttribute("aria-valuenow", nextNow);
    return;
  }
  updateSeek(player, media, value);
  if (player.classList.contains("notch-media")) return;
  const repeat = media.repeat ?? "none";
  control(player, "shuffle_toggle", media.shuffle == null ? t("shuffle_status_unavailable") : media.shuffle ? t("shuffle_on") : t("shuffle_off"),
    "shuffle", media.canShuffle, media.shuffle === true);
  control(player, "repeat_cycle", media.repeat == null ? t("repeat_status_unavailable") : repeatLabel[repeat],
    repeat === "track" ? "repeatOne" : repeat === "list" ? "repeat" : "repeatOff", media.canRepeat, repeat !== "none");
  const session = sourceSession(audio);
  const hasVolume = Number.isFinite(session?.volume) && typeof session?.muted === "boolean";
  control(player, "mute", session?.muted ? t("unmute") : t("mute"), session?.muted ? "mute" : "volume", hasVolume, session?.muted ?? false);
  const volume = player.querySelector<HTMLInputElement>("[data-range=volume]")!;
  volume.disabled = !hasVolume;
  if (!volume.hasAttribute("data-editing")) {
    volume.value = String(hasVolume ? Math.round(clamp(session!.volume, 0, 1) * 100) : 0);
    updateRange(volume);
  }
}
