import { invoke, isTauri } from "@tauri-apps/api/core";
import { emitTo, listen } from "@tauri-apps/api/event";
import type { Position, Video } from "./focus-sound-prefs";

export const ytStatus = "focus-yt-status";
export const ytControl = "focus-yt-control";
export type Playback = "idle" | "loading" | "playing" | "paused" | "error" | "closed";
export type MiniConfig = Video & { token: number; volume: number; alwaysOnTop: boolean; mute?: boolean; referrer?: string };
export type MiniEvent =
  | { token: number; state: Playback | "connected"; code?: number }
  | { token: number; position: Position }
  | { token: number; alwaysOnTop: boolean };
export type MiniControl =
  | { action: "start" | "volume"; volume: number }
  | { action: "play" | "pause" | "stop" };

export async function videoTitle(id: string): Promise<string> {
  try {
    if (isTauri()) return (await invoke<string | null>("yt_video_title", { id })) || id;
    const url = new URL("https://www.youtube.com/oembed");
    url.search = new URLSearchParams({ url: "https://www.youtube.com/watch?v=" + id, format: "json" }).toString();
    const response = await fetch(url, { signal: AbortSignal.timeout(5000) });
    if (response.ok) {
      const { title } = await response.json();
      if (typeof title === "string") return title.trim().slice(0, 200) || id;
    }
  } catch { /* ID tetap bisa dipilih saat metadata tidak tersedia. */ }
  return id;
}

export function openInBrowser(url: string): Promise<void> {
  if (isTauri()) return invoke("open_external", { url });
  window.open(url, "_blank", "noopener");
  return Promise.resolve();
}

export class YouTubeMini {
  #nextToken = 0;
  #queue = Promise.resolve();

  open(video: Video, volume: number, alwaysOnTop: boolean, position: Position | null,
    receive: (event: MiniEvent) => void) {
    const token = ++this.#nextToken;
    let closed = false;
    let opened = false;
    let connected = false;
    let started = false;
    let testSeconds: number | null = null;
    let currentVolume = volume;
    let unlisten: (() => void) | undefined;
    let resolveClose!: () => void;
    const whenClosed = new Promise<void>(resolve => { resolveClose = resolve; });
    const cleanup = () => { unlisten?.(); resolveClose(); };
    const send = (message: MiniControl) => emitTo("yt-mini", ytControl, { token, ...message });
    const ready = () => {
      if (!opened || !connected || started || closed) return;
      started = true;
      void send({ action: "start", volume: currentVolume }).catch(() => receive({ token, state: "error" }));
    };

    this.#enqueue(async () => {
      if (closed) return;
      if (!isTauri()) {
        // Pratinjau peramban tidak memiliki jendela native kedua.
        receive({ token, state: "error" });
        return;
      }
      try {
        unlisten = await listen<MiniEvent>(ytStatus, ({ payload }) => {
          if (payload.token !== token) return;
          if ("state" in payload && payload.state === "closed") {
            cleanup();
            if (!closed) receive(payload);
            return;
          }
          if (closed) return;
          if ("state" in payload && payload.state === "connected") {
            connected = true;
            ready();
          } else receive(payload);
        });
        if (closed) { cleanup(); return; }
        testSeconds = await invoke("yt_mini_open", { config: { ...video, token, volume, alwaysOnTop }, position });
        opened = true;
        ready();
      } catch {
        cleanup();
        if (!closed) receive({ token, state: "error" });
      }
    });
    return {
      setVolume(value: number) {
        currentVolume = value;
        if (started && !closed) void send({ action: "volume", volume: value }).catch(() => {});
      },
      control(action: "play" | "pause") {
        if (started && !closed) void send({ action }).catch(() => receive({ token, state: "error" }));
      },
      testSeconds: () => testSeconds,
      stop: () => {
        if (closed) return;
        closed = true;
        this.#enqueue(async () => {
          try {
            if (!opened) return;
            if (connected) {
              await send({ action: "stop" }).catch(() => {});
              if (await this.#wait(whenClosed, 650)) return;
            }
            await invoke("yt_mini_close");
            await this.#wait(whenClosed, 1000);
          } finally {
            cleanup();
          }
        });
      },
    };
  }

  #enqueue(action: () => Promise<void>): void {
    this.#queue = this.#queue.then(action).catch(error => console.error("Jendela Suara latar gagal diatur", error));
  }

  async #wait(closed: Promise<void>, milliseconds: number): Promise<boolean> {
    let timer = 0;
    const timeout = new Promise<false>(resolve => { timer = window.setTimeout(() => resolve(false), milliseconds); });
    try {
      return await Promise.race([closed.then(() => true), timeout]);
    } finally {
      clearTimeout(timer);
    }
  }
}
