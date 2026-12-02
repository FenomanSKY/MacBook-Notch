import type { DeviceConnection, DownloadState, IslandShape, MediaState, PrivacyStatus, StatusRect, SystemHud, SystemStats } from "./contract";
import type { MessageKey } from "./i18n";
import type { Glyph } from "./icons";
import { clamp } from "./format";

export type LiveIndicator =
  | { kind: "music"; title: string; thumbnail: string | null }
  | { kind: "focus"; time: string }
  | { kind: "dictation" }
  | { kind: "reminder"; title: string }
  | { kind: "download"; count: number; rateBps: number }
  | { kind: "camera" | "microphone"; app?: string };

export interface LiveStatusInput {
  media: Pick<MediaState, "status" | "title" | "thumbnail"> | null;
  focus: { running: boolean; time: string };
  voiceActive: boolean;
  reminder: string | null;
  downloads: DownloadState;
  privacy: PrivacyStatus;
  mirrorActive: boolean;
  keepPausedMedia?: boolean;
}

export function resolveLiveStatus(input: LiveStatusInput): LiveIndicator[] {
  const { media, focus, voiceActive, reminder, downloads, privacy, mirrorActive } = input;
  const indicators: LiveIndicator[] = [];
  if (media?.status === "playing" || (input.keepPausedMedia && media?.status === "paused")) {
    indicators.push({ kind: "music", title: media.title, thumbnail: media.thumbnail });
  }
  if (focus.running) indicators.push({ kind: "focus", time: focus.time });
  if (voiceActive) indicators.push({ kind: "dictation" });
  if (reminder !== null) indicators.push({ kind: "reminder", title: reminder });
  const active = downloads.active.filter(item => !item.finished);
  if (active.length) indicators.push({ kind: "download", count: active.length, rateBps: active.reduce((sum, item) => sum + item.rateBps, 0) });
  if (privacy.cameraActive || mirrorActive) indicators.push({ kind: "camera", ...(privacy.cameraApp ? { app: privacy.cameraApp } : {}) });
  if (privacy.micActive) indicators.push({ kind: "microphone", ...(privacy.micApp ? { app: privacy.micApp } : {}) });
  return indicators;
}

function level(value: number | undefined): number | undefined {
  return value !== undefined && Number.isFinite(value) ? Math.round(clamp(value, 0, 100)) : undefined;
}

export function hudPresentation(hud: SystemHud): { label: MessageKey; icon: Glyph; percent?: number } {
  switch (hud.kind) {
    case "volume": return { label: "master_volume", icon: "volume", percent: level(hud.value) };
    case "brightness": return { label: "brightness", icon: "sun", percent: level(hud.value) };
    case "mute": return hud.active
      ? { label: "hud_muted", icon: "mute" }
      : { label: "hud_unmuted", icon: "volume", percent: level(hud.value) };
    case "capslock": return { label: hud.active ? "hud_caps_on" : "hud_caps_off", icon: "capslock" };
  }
}

export function devicePresentation(device: DeviceConnection): { icon: Glyph; label: MessageKey; battery?: number } {
  const battery = level(device.batteryPct);
  return {
    icon: device.kind === "bluetooth" ? "bluetooth" : device.kind === "usb" ? "usb" : "headphones",
    label: device.connected ? "device_connected" : "device_disconnected",
    ...(battery === undefined ? {} : { battery }),
  };
}

export type ChargeStatus = "charging" | "full" | "unplugged";

export function chargeStatus(battery: Pick<SystemStats, "charging" | "batteryPct"> | null): ChargeStatus | null {
  if (!battery || battery.charging === null || battery.batteryPct === null) return null;
  if (!battery.charging) return "unplugged";
  return battery.batteryPct >= 100 ? "full" : "charging";
}

type Size = Pick<StatusRect, "w" | "h">;

export function placeStatus(shape: Omit<IslandShape, "radius">, size: Size, viewport: Size): StatusRect {
  const { w, h } = size;
  const gap = 4;
  const side = shape.anchor === "left" || shape.anchor === "right";
  const bottom = shape.anchor?.startsWith("bottom-");
  const centerX = shape.x + (shape.w - w) / 2;
  const x = !side ? centerX : shape.anchor === "left" ? shape.x + shape.w + gap : shape.x - w - gap;
  const y = side ? shape.y + (shape.h - h) / 2 : bottom ? shape.y - h - gap : shape.y + shape.h + gap;
  return {
    x: Math.round(clamp(x, 0, Math.max(0, viewport.w - w))),
    y: Math.round(clamp(y, 0, Math.max(0, viewport.h - h))),
    w, h,
  };
}

function stopTracks(stream: MediaStream): void {
  for (const track of stream.getTracks()) track.stop();
}

export class CameraSession {
  #generation = 0;
  #stream?: MediaStream;
  #pending?: Promise<MediaStream | null>;

  #capture: () => Promise<MediaStream>;

  constructor(capture: () => Promise<MediaStream>) { this.#capture = capture; }

  open(): Promise<MediaStream | null> {
    if (this.#stream) return Promise.resolve(this.#stream);
    if (this.#pending) return this.#pending;
    const generation = this.#generation;
    const request = Promise.resolve().then(() => this.#capture()).then(stream => {
      if (this.#generation !== generation) {
        stopTracks(stream);
        return null;
      }
      this.#stream = stream;
      return stream;
    }).finally(() => {
      if (this.#pending === request) this.#pending = undefined;
    });
    this.#pending = request;
    return request;
  }

  close(): void {
    this.#generation++;
    this.#pending = undefined;
    if (this.#stream) stopTracks(this.#stream);
    this.#stream = undefined;
  }
}
