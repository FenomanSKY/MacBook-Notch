import { localizeWindow } from "./i18n/window";
import { t } from "./i18n";
import "./yt-mini.css";
import { emitTo, listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { ytControl, ytStatus, type MiniConfig, type MiniControl, type MiniEvent, type Playback } from "./focus-youtube";

type Player = {
  playVideo(): void;
  pauseVideo(): void;
  setVolume(value: number): void;
  mute(): void;
  getVolume(): number;
  isMuted(): boolean;
  unMute(): void;
  destroy(): void;
};
type PlayerEvent = { target: Player; data: number };
type IFrameApi = { Player: new (frame: HTMLIFrameElement, options: {
  events: Record<string, (event: PlayerEvent) => void>;
}) => Player };
declare global {
  interface Window {
    __FOCUS_YT__?: MiniConfig;
    __focusYtQa?: () => { volume: number; muted: boolean } | undefined;
    YT?: IFrameApi;
    onYouTubeIframeAPIReady?: () => void;
  }
}

const title = document.querySelector<HTMLElement>("#video-title")!;
const holder = document.querySelector<HTMLElement>("#player")!;
const pin = document.querySelector<HTMLButtonElement>("#pin")!;
const close = document.querySelector<HTMLButtonElement>("#close")!;

localizeWindow(() => {
  document.title = t("widget_title", { feature: t("background_sound") });
  pin.setAttribute("aria-label", pin.title = t("always_on_top"));
  close.setAttribute("aria-label", close.title = t("close_player"));
  const iframe = holder.querySelector("iframe");
  if (iframe) iframe.title = t("youtube_player", { title: title.textContent ?? "" });
});

async function setup(config: MiniConfig): Promise<void> {
  const { id, token, mute } = config;
  const native = getCurrentWindow();
  let player: Player | undefined;
  let ready = false;
  let closing = false;
  let failed = false;
  let attempted = 0;
  let timeout = 0;
  let retry = 0;
  let volume = config.volume;
  let alwaysOnTop = config.alwaysOnTop;
  let appliedVolume: number | undefined;
  let wanted = true;
  const report = (event: MiniEvent) => { void emitTo("main", ytStatus, event).catch(() => {}); };
  const state = (next: Playback | "connected", code?: number) => {
    document.body.dataset.state = next;
    if (code !== undefined) document.body.dataset.error = String(code);
    report({ token, state: next, code });
  };

  const finish = (code?: number) => {
    failed = true;
    clearTimeout(timeout);
    clearTimeout(retry);
    state("error", code);
  };

  function attach() {
    if (closing || failed || !window.YT?.Player) return;
    const attempt = ++attempted;
    ready = false;
    appliedVolume = undefined;
    player?.destroy();
    const host = attempt === 1 ? "www.youtube-nocookie.com" : "www.youtube.com";
    const embed = new URL("https://" + host + "/embed/" + id);
    embed.search = new URLSearchParams({
      enablejsapi: "1", origin: location.origin, hl: "id", playsinline: "1",
      widget_referrer: config.referrer ?? location.origin,
    }).toString();
    const iframe = document.createElement("iframe");
    iframe.title = t("youtube_player", { title: config.title });
    iframe.allow = "autoplay; encrypted-media; picture-in-picture; fullscreen";
    iframe.allowFullscreen = true;
    iframe.referrerPolicy = "strict-origin-when-cross-origin";
    iframe.src = embed.href;
    holder.replaceChildren(iframe);
    const current = () => !closing && !failed && attempted === attempt;

    player = new window.YT.Player(iframe, {
      events: {
        onReady({ target }) {
          if (!current()) return;
          ready = true;
          clearTimeout(timeout);
          clearTimeout(retry);
          if (mute || volume === 0) target.mute();
          target.setVolume(volume);
          appliedVolume = volume;
          if (wanted) target.playVideo();
          else state("paused");
        },
        onStateChange({ data }) {
          if (!current()) return;
          document.body.dataset.playerState = String(data);
          if (data === 1) state("playing");
          else if (data === 2 || data === 5) state("paused");
          else if (data === 0) state("idle");
          else if (data === 3) state(wanted ? "loading" : "paused");
        },
        onAutoplayBlocked() {
          if (current()) state("paused");
        },
        onError({ data }) {
          if (!current()) return;
          if (attempt !== 1) { finish(data); return; }
          if (ready) timeout = window.setTimeout(() => finish(data), 5000);
          attach();
        },
      },
    });
  }

  function start() {
    if (timeout || attempted || closing) return;
    state("loading");
    timeout = window.setTimeout(() => finish(), 10_000);
    retry = window.setTimeout(() => { if (!ready && attempted === 1) attach(); }, 5000);
    window.onYouTubeIframeAPIReady = attach;
    const script = document.createElement("script");
    script.src = "https://www.youtube.com/iframe_api";
    script.onerror = () => finish();
    document.head.append(script);
  }

  function stop() {
    if (closing) return;
    closing = true;
    clearTimeout(timeout);
    clearTimeout(retry);
    player?.pauseVideo();
    void native.close().catch(() => {});
  }

  if (mute) window.__focusYtQa = () => player && ready
    ? { volume: player.getVolume(), muted: player.isMuted() } : undefined;
  title.textContent = config.title;
  title.title = config.title;
  pin.setAttribute("aria-pressed", String(alwaysOnTop));
  pin.onclick = async () => {
    const next = !alwaysOnTop;
    try {
      await native.setAlwaysOnTop(next);
      alwaysOnTop = next;
      pin.setAttribute("aria-pressed", String(next));
      report({ token, alwaysOnTop: next });
    } catch { /* Posisi susun jendela belum berubah. */ }
  };
  close.onclick = stop;
  title.onpointerdown = event => {
    if (event.button === 0) void native.startDragging().catch(() => {});
  };
  let moveTimer = 0;
  await native.onMoved(({ payload: position }) => {
    clearTimeout(moveTimer);
    moveTimer = window.setTimeout(() => report({ token, position }), 120);
  });
  await listen<MiniControl & { token: number }>(ytControl, ({ payload }) => {
    if (payload.token !== token || closing) return;
    switch (payload.action) {
      case "start": volume = payload.volume; start(); break;
      case "volume":
        volume = payload.volume;
        if (ready && player) {
          player.setVolume(volume);
          if (volume === 0) player.mute();
          else if (!mute && appliedVolume === 0) player.unMute();
          appliedVolume = volume;
        }
        break;
      case "play": wanted = true; if (ready) player?.playVideo(); break;
      case "pause": wanted = false; if (ready) player?.pauseVideo(); state("paused"); break;
      case "stop": stop(); break;
    }
  });
  state("connected");
}

if (window.__FOCUS_YT__) {
  const config = window.__FOCUS_YT__;
  void setup(config).catch(() => { void emitTo("main", ytStatus, { token: config.token, state: "error" }).catch(() => {}); });
}
