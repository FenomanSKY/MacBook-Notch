import { CameraSession } from "./live-status";
import { icon } from "./icons";
import { t, th } from "./i18n";

export class QuickMirror {
  #session = new CameraSession(() => navigator.mediaDevices.getUserMedia({ video: true }));
  #box?: HTMLElement;
  #toggle?: HTMLButtonElement;
  #video?: HTMLVideoElement;
  #status?: HTMLElement;
  #revision = 0;
  #changed: () => void;
  active = false;
  pending = false;

  constructor(changed: () => void) { this.#changed = changed; }

  attach(container: HTMLElement): void {
    this.detach();
    const box = document.createElement("section");
    box.className = "quick-mirror";
    box.innerHTML = `<button type="button" class="minor-button" data-mirror-toggle aria-expanded="false">${icon("camera", 16)}<span>${th("quick_mirror")}</span></button>
      <video aria-label="${th("quick_mirror_preview")}" autoplay muted playsinline hidden></video>
      <p class="mirror-status" role="status" hidden></p>`;
    this.#box = box;
    this.#toggle = box.querySelector("button")!;
    this.#video = box.querySelector("video")!;
    this.#status = box.querySelector("p")!;
    this.#toggle.onclick = () => {
      if (this.active || this.pending) this.#stop();
      else void this.open();
    };
    container.append(box);
  }

  detach(): void {
    if (!this.#box) return;
    this.#stop();
    this.#box.remove();
    this.#box = this.#toggle = this.#video = this.#status = undefined;
  }

  #stop(): void {
    this.#revision++;
    this.#session.close();
    const wasActive = this.active;
    this.active = this.pending = false;
    if (this.#video) {
      this.#video.srcObject = null;
      this.#video.hidden = true;
    }
    if (this.#status) this.#status.hidden = true;
    if (this.#toggle) {
      this.#toggle.setAttribute("aria-expanded", "false");
      this.#toggle.querySelector("span")!.textContent = t("quick_mirror");
    }
    if (wasActive) this.#changed();
  }

  async open(): Promise<void> {
    if (!this.#box || this.active || this.pending) return;
    const revision = ++this.#revision;
    const video = this.#video!;
    const status = this.#status!;
    const toggle = this.#toggle!;
    this.pending = true;
    toggle.querySelector("span")!.textContent = t("quick_mirror_close");
    status.textContent = t("quick_mirror_waiting");
    status.hidden = false;
    try {
      const stream = await this.#session.open();
      if (revision !== this.#revision || !stream) return;
      this.pending = false;
      this.active = true;
      video.srcObject = stream;
      video.hidden = false;
      status.hidden = true;
      toggle.setAttribute("aria-expanded", "true");
      for (const track of stream.getTracks()) track.addEventListener("ended", () => {
        if (revision === this.#revision) this.#stop();
      }, { once: true });
      this.#changed();
      await video.play();
    } catch {
      if (revision !== this.#revision) return;
      this.#stop();
      status.textContent = t("quick_mirror_error");
      status.hidden = false;
    }
  }
}
