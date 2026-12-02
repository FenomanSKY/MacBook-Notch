import { acceptTrack, type Track } from "./focus-sound-prefs";

export type Ambience = Track;

export async function loadAmbience(): Promise<Ambience[]> {
  try {
    const response = await fetch("./ambience/manifest.json", { signal: AbortSignal.timeout(4000) });
    if (!response.ok) return [];
    const rows: unknown = await response.json();
    if (!Array.isArray(rows)) return [];
    const accepted = rows.flatMap(row => { const track = acceptTrack(row); return track ? [track] : []; });
    const tracks = await Promise.all(accepted.map(async row => {
      const audio = await fetch("./ambience/" + row.file, { method: "HEAD", signal: AbortSignal.timeout(4000) })
        .catch(() => null);
      const mime = audio?.headers.get("content-type") ?? "";
      return audio?.ok && /^(audio\/|application\/ogg)/i.test(mime) ? row : null;
    }));
    const byId = new Map(tracks.flatMap(row => row ? [[row.group + ":" + row.id, row] as const] : []));
    return [...byId.values()];
  } catch {
    return [];
  }
}

type Fade = { from: number; to: number; start: number; time: number };
type Deck = { media: HTMLAudioElement; gain: number; fade?: Fade };

export class AmbiencePlayer {
  #decks: [Deck, Deck];
  #active = 0;
  #timer = 0;
  #phase: "loading" | "playing" | "paused" | "stopping" | "stopped" = "loading";
  #volume: number;

  constructor(file: string, volume: number, private fail: () => void) {
    const make = (): Deck => {
      const media = new Audio("./ambience/" + file);
      media.preload = "auto";
      media.volume = 0;
      media.addEventListener("error", () => this.#failure());
      media.addEventListener("timeupdate", () => this.#tick());
      media.addEventListener("ended", () => this.#tick());
      return { media, gain: 0 };
    };
    this.#decks = [make(), make()];
    this.#volume = volume;
  }

  async play(): Promise<boolean> {
    const deck = this.#decks[this.#active];
    await deck.media.play();
    if (this.#phase === "stopped" || this.#phase === "stopping") {
      deck.media.pause();
      return false;
    }
    this.#phase = "playing";
    this.#fade(deck, 1, 1500);
    this.#startTick();
    return true;
  }

  pause(): void {
    this.#phase = "paused";
    clearInterval(this.#timer);
    this.#decks.forEach(deck => {
      deck.media.pause();
      deck.fade = undefined;
    });
    const spare = this.#decks[1 - this.#active];
    spare.media.currentTime = 0;
    spare.gain = 0;
  }

  stop(): void {
    if (this.#phase === "stopped") return;
    if (this.#phase !== "playing") {
      this.#release();
      return;
    }
    this.#phase = "stopping";
    this.#decks.forEach(deck => this.#fade(deck, 0, 1000));
    this.#startTick();
  }

  volume(value: number): void {
    this.#volume = value;
    this.#decks.forEach(deck => { deck.media.volume = deck.gain * value; });
  }

  #startTick(): void {
    clearInterval(this.#timer);
    this.#timer = window.setInterval(() => this.#tick(), 35);
  }

  #fade(deck: Deck, to: number, time: number): void {
    deck.fade = { from: deck.gain, to, start: performance.now(), time };
  }

  #tick(): void {
    if (this.#phase !== "playing" && this.#phase !== "stopping") return;
    const now = performance.now();
    for (const deck of this.#decks) {
      if (!deck.fade) continue;
      const { from, to, start, time } = deck.fade;
      const position = Math.min(1, (now - start) / time);
      deck.gain = from + (to - from) * position;
      deck.media.volume = deck.gain * this.#volume;
      if (position < 1) continue;
      deck.fade = undefined;
      if (to === 0 && this.#phase === "playing") {
        deck.media.pause();
        deck.media.currentTime = 0;
      }
    }
    if (this.#phase === "stopping") {
      if (this.#decks.every(deck => !deck.fade)) this.#release();
      return;
    }

    const active = this.#decks[this.#active];
    const spare = this.#decks[1 - this.#active];
    const remaining = active.media.duration - active.media.currentTime;
    if (!spare.media.paused || spare.fade || !Number.isFinite(remaining)) return;
    // Batasi overlap untuk klip yang lebih pendek dari empat detik.
    if (remaining > Math.min(2, active.media.duration / 2)) return;
    this.#active = 1 - this.#active;
    const time = Math.max(35, remaining * 1000);
    this.#fade(spare, 1, time);
    this.#fade(active, 0, time);
    void spare.media.play().catch(() => {
      if (this.#phase === "playing" && this.#decks[this.#active] === spare) this.#failure();
    });
  }

  #failure(): void {
    if (this.#phase === "stopped" || this.#phase === "stopping") return;
    this.#release();
    this.fail();
  }

  #release(): void {
    this.#phase = "stopped";
    clearInterval(this.#timer);
    this.#decks.forEach(({ media }) => {
      media.pause();
      media.removeAttribute("src");
      media.load();
    });
  }
}
