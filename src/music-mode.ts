import type { MediaState, Settings } from "./contract";

type Track = Pick<MediaState, "sourceAppId" | "title" | "artist">;
type StorageAccess = Pick<Storage, "getItem" | "setItem" | "removeItem">;
const storageKey = "gi.media.dismissed";
const trackKey = (track: Track) => [track.sourceAppId, track.title, track.artist].join("|");

export class MusicMode {
  #dismissed: string | null = null;

  constructor(private storage?: StorageAccess) {
    try { this.#dismissed = storage?.getItem(storageKey) ?? null; } catch { /* Session fallback. */ }
  }

  observe(track: Track | null): void {
    if (track && this.#dismissed !== null && trackKey(track) !== this.#dismissed) this.reopen();
  }

  shows(track: Track, mode: Settings["media"]["musicMode"]): boolean {
    return mode !== "off" && this.#dismissed !== trackKey(track);
  }

  dismiss(track: Track): void {
    this.#dismissed = trackKey(track);
    try { this.storage?.setItem(storageKey, this.#dismissed); } catch { /* Session fallback. */ }
  }

  reopen(): void {
    if (this.#dismissed === null) return;
    this.#dismissed = null;
    try { this.storage?.removeItem(storageKey); } catch { /* Session fallback. */ }
  }
}
