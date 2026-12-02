export class Chime {
  #audio?: AudioContext;
  #resuming?: Promise<void>;
  #pause = 0;

  arm(): void {
    if (typeof AudioContext === "undefined") return;
    try {
      this.#audio ??= new AudioContext();
      if (this.#audio.state === "suspended" && !this.#resuming) {
        this.#resuming = this.#audio.resume().catch(() => {}).finally(() => { this.#resuming = undefined; });
      }
    } catch { /* The activity remains visible when audio is unavailable. */ }
  }

  play(): void {
    this.arm();
    const audio = this.#audio;
    if (!audio) return;
    const requested = performance.now();
    const sound = () => {
      if (audio.state !== "running" || performance.now() - requested > 1000) return;
      clearTimeout(this.#pause);
      this.#pause = window.setTimeout(() => { void audio.suspend().catch(() => {}); }, 650);
      for (const [i, hz] of [523.25, 659.25].entries()) {
        const start = audio.currentTime + i * .13;
        const tone = audio.createOscillator();
        const gain = audio.createGain();
        tone.frequency.value = hz;
        gain.gain.setValueAtTime(.001, start);
        gain.gain.exponentialRampToValueAtTime(.075, start + .045);
        gain.gain.exponentialRampToValueAtTime(.001, start + .28);
        tone.connect(gain).connect(audio.destination);
        tone.start(start);
        tone.stop(start + .3);
      }
    };
    if (audio.state === "running") sound();
    else void this.#resuming?.then(sound);
  }
}
