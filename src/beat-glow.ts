import type { MediaBeat } from "./contract";

/** Browser mock for synthetic media://beat fixtures. */
export class BeatGlow {
  #layer?: HTMLElement | SVGElement;
  #motion?: Animation;
  #level = 0;
  #beat = false;
  #lastSample = -Infinity;
  #opacities: number[] = [0, 0];

  sample(layer: HTMLElement | SVGElement, { level, beat }: MediaBeat): void {
    if (!Number.isFinite(level)) return;
    if (this.#layer !== layer) {
      this.stop();
      this.#layer = layer;
    }
    const next = Math.max(0, Math.min(1, level));
    const now = performance.now();
    if (!beat && next !== 0 && now - this.#lastSample < 48 && Math.abs(next - this.#level) < .22) return;
    this.#level = next;
    this.#beat ||= beat;
    this.#lastSample = now;
    this.#draw();
  }

  stop(): void {
    this.#motion?.cancel();
    this.#motion = undefined;
    if (this.#layer) this.#layer.style.opacity = "";
    this.#layer = undefined;
    this.#beat = false;
    this.#lastSample = -Infinity;
    this.#opacities = [0, 0];
  }

  #draw = (): void => {
    const layer = this.#layer!;
    const to = this.#level * .74;
    const progress = this.#motion?.effect?.getComputedTiming().progress ?? 1;
    const phase = progress * (this.#opacities.length - 1);
    const i = Math.min(Math.floor(phase), this.#opacities.length - 2);
    const from = this.#opacities[i] + (this.#opacities[i + 1] - this.#opacities[i]) * (phase - i);
    this.#motion?.cancel();
    layer.style.opacity = to.toFixed(2);
    const beat = this.#beat;
    this.#beat = false;
    this.#opacities = beat ? [from, Math.min(1, Math.max(from, to) + .26), to] : [from, to];
    if (Math.abs(to - from) < .025 && !beat) return;
    const frames = this.#opacities.map(opacity => ({ opacity }));
    // Web Animations menginterpolasi opacity pada frame compositor tanpa loop JS kontinu.
    this.#motion = layer.animate(frames, { duration: beat ? 150 : to > from ? 85 : 130, easing: "ease-out" });
  };
}
