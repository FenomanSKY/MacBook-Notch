import { t } from "./i18n";
import type { Backend } from "./backend";
import type { MediaState } from "./contract";
import { position } from "./format";

export interface LyricLine { atMs: number; text: string }

export class LyricsView {
  #key = "";
  #lines: LyricLine[] = [];
  #slot: HTMLElement | null = null;
  #media: MediaState | null = null;
  #timer = 0;
  #index = -2;
  #full = false;

  constructor(private backend: Backend, private now: () => number) {}

  update(slot: HTMLElement | null, media: MediaState | null, full = false): void {
    if (slot !== this.#slot || full !== this.#full) {
      this.#full = full;
      this.#slot = slot;
      this.#index = -2;
    }
    this.#media = media;
    clearTimeout(this.#timer);
    if (!slot || !media) {
      if (slot) slot.hidden = true;
      return;
    }
    const key = JSON.stringify([media.title, media.artist, media.album, media.durationMs]);
    if (key !== this.#key && (media.status === "playing" || full)) {
      this.#key = key;
      this.#lines = [];
      this.#index = -2;
      void this.backend.lyricsGet(media).then(lines => {
        if (this.#key !== key) return;
        this.#lines = lines.some(line => line.text) ? lines : [];
        this.#paint();
      }).catch(() => {
        if (this.#key === key) this.#key = "";
      });
    }
    if (this.#key !== key) { slot.hidden = true; return; }
    this.#paint();
  }

  #paint(): void {
    clearTimeout(this.#timer);
    const slot = this.#slot;
    const media = this.#media;
    const ms = media ? position(media, this.now()) : null;
    if (!slot?.isConnected || ms == null || !this.#lines.length) {
      if (slot) {
        slot.hidden = !this.#full;
        if (this.#full && slot.textContent !== t("synced_lyrics_unavailable")) slot.textContent = t("synced_lyrics_unavailable");
      }
      return;
    }
    let lo = 0;
    let hi = this.#lines.length;
    while (lo < hi) {
      const mid = (lo + hi) >>> 1;
      if (this.#lines[mid].atMs <= ms) lo = mid + 1;
      else hi = mid;
    }
    const index = lo - 1;
    const current = this.#lines[index]?.text ?? "";
    const compact = slot.hasAttribute("data-lyrics-compact");
    const hidden = compact && !current;
    if (slot.hidden !== hidden) slot.hidden = hidden;
    if (this.#index !== index) {
      const firstPaint = this.#index === -2;
      this.#index = index;
      if (this.#full) {
        if (firstPaint || !slot.querySelector("[data-line-index]")) {
          const rows = this.#lines.map((lyric, offset) => {
            const line = document.createElement("span");
            line.dataset.lineIndex = String(offset);
            line.textContent = lyric.text;
            return line;
          });
          slot.replaceChildren(...rows);
        }
        const previous = slot.querySelector("[aria-current=true]");
        previous?.removeAttribute("aria-current");
        previous?.removeAttribute("data-lyric");
        const active = slot.querySelector<HTMLElement>('[data-line-index="' + index + '"]');
        if (active) {
          active.setAttribute("aria-current", "true");
          active.dataset.lyric = "active";
          slot.scrollTop += active.getBoundingClientRect().top - slot.getBoundingClientRect().top -
            (slot.clientHeight - active.offsetHeight) / 2;
        }
      } else {
        const line = document.createElement("span");
        line.dataset.lyric = "active";
        line.textContent = current;
        if (current) line.setAttribute("aria-current", "true");
        slot.replaceChildren(line);
      }
    }
    const next = this.#lines[lo];
    if (next && media?.status === "playing" && !document.hidden) {
      this.#timer = window.setTimeout(() => this.#paint(), Math.max(16, next.atMs - ms));
    }
  }
}
