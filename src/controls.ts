import { t, th } from "./i18n";
// [Diubah oleh Gemini - 2026-11-29] Dipindahkan dari src/v6/controls.ts untuk menyatukan satu sumber kebenaran di src/.
import type { Backend } from "./backend";
import type { AudioDevice, MixerSession, Brightness, MasterAudio } from "./contract";
import { escape, imageUrl } from "./format";
import { icon } from "./icons";
import { pageOf, pager } from "./paging";

export class DeviceControls {
  #master: MasterAudio | null = null;
  #devices: AudioDevice[] = [];
  #brightness: Brightness | null = null;
  #version = { master: 0, devices: 0, brightness: 0 };
  #queue = Promise.resolve();
  #mixerPage = 0;
  #mixerKey = "";
  #root: HTMLElement | null = null;
  #detach?: () => void;

  detach() { this.#detach?.(); this.#detach = undefined; }

  constructor(private backend: Backend) {}

  master(state: MasterAudio) { this.#master = state; this.#version.master++; this.#paint(); }
  devices(state: AudioDevice[]) { this.#devices = state; this.#version.devices++; this.#paint(); }

  // [Diubah oleh Gemini - 2026-11-29] Pasang UI Kontrol pada wrapper anak baru agar listener tidak menumpuk/bocor di #detail-body saat pindah tab.
  attach(container: HTMLElement) {
    this.detach();
    const root = document.createElement("div");
    root.className = "controls-panel";
    container.replaceChildren(root);
    this.#root = root;
    this.#mixerKey = "";
    this.#mixerPage = 0;
    root.innerHTML = `<div class="hardware-controls">
      <label class="output-control"><span>${th("audio_output")}</span><select data-output aria-label="${th("audio_output")}" disabled></select></label>
      <div class="hardware-level" data-master>
        <button type="button" class="icon-button" data-master-mute aria-label="${th("mute_audio")}">${icon("volume", 16)}</button>
        <label><span>${th("master_volume")}</span><input type="range" data-master-volume aria-label="${th("master_volume")}" min="0" max="100" disabled></label>
        <output data-master-value>—</output>
      </div>
      <div class="hardware-level" data-brightness hidden>${icon("sun", 16)}
        <label><span>${th("brightness")}</span><input type="range" data-brightness-level aria-label="${th("brightness")}" min="0" max="100"></label>
        <output data-brightness-value></output>
      </div>
    </div><div data-mixer></div><p class="control-status" role="status" hidden></p>`;
    this.#paint();
    const version = { ...this.#version };
    void Promise.allSettled([this.backend.audioMasterGet(), this.backend.audioDevices(), this.backend.brightnessGet()])
      .then(([master, devices, brightness]) => {
        if (this.#root !== root || !root.isConnected) return;
        if (version.master === this.#version.master && master.status === "fulfilled") this.#master = master.value;
        if (version.devices === this.#version.devices && devices.status === "fulfilled") this.#devices = devices.value;
        if (version.brightness === this.#version.brightness && brightness.status === "fulfilled") this.#brightness = brightness.value;
        if (master.status === "rejected" || devices.status === "rejected") {
          const status = root.querySelector<HTMLElement>(".control-status")!;
          status.textContent = t("some_audio_controls_are_unavailable");
          status.hidden = false;
        }
        this.#paint();
      });

    let sessions: MixerSession[] = [];
    const pending = new Map<HTMLInputElement | HTMLSelectElement, number>();
    const dragging = new Set<HTMLInputElement | HTMLSelectElement>();
    const request = (fn: () => Promise<unknown>, field?: HTMLInputElement | HTMLSelectElement) => {
      const status = root.querySelector<HTMLElement>(".control-status")!;
      status.hidden = true;
      if (field) {
        field.dataset.controlEditing = "";
        pending.set(field, (pending.get(field) ?? 0) + 1);
      }
      this.#queue = this.#queue.then(async () => {
        try { await fn(); }
        catch { status.textContent = t("could_not_apply_control"); status.hidden = false; }
        finally {
          if (field) {
            const remaining = (pending.get(field) ?? 1) - 1;
            if (remaining) pending.set(field, remaining);
            else {
              pending.delete(field);
              if (!dragging.has(field)) delete field.dataset.controlEditing;
            }
          }
          this.#paint();
          if (this.#root === root) this.#paintMixer(sessions);
        }
      });
    };
    root.addEventListener("pointerdown", event => {
      const field = (event.target as HTMLElement).closest<HTMLInputElement>('input[type="range"]');
      if (!field) return;
      field.dataset.controlEditing = "";
      dragging.add(field);
      const release = () => {
        window.removeEventListener("pointerup", release);
        window.removeEventListener("pointercancel", release);
        window.setTimeout(() => {
          dragging.delete(field);
          if (!pending.has(field)) delete field.dataset.controlEditing;
        }, 30);
      };
      window.addEventListener("pointerup", release);
      window.addEventListener("pointercancel", release);
    });
    root.addEventListener("input", event => {
      const field = event.target as HTMLInputElement;
      if (!(field instanceof HTMLInputElement) || field.type !== "range") return;
      const out = field.closest(".hardware-level, .mixer-row")?.querySelector("output");
      if (out) out.value = field.value + "%";
      field.style.setProperty("--progress", String(Number(field.value) / 100));
    });
    root.addEventListener("change", event => {
      const field = event.target as HTMLInputElement;
      const value = Number(field.value) / 100;
      if (field.hasAttribute("data-master-volume")) request(async () => this.master(await this.backend.audioMasterSet({ volume: value })), field);
      if (field.hasAttribute("data-brightness-level")) request(async () => { this.#brightness = await this.backend.brightnessSet(value); this.#version.brightness++; }, field);
      if (field.hasAttribute("data-output")) {
        const id = field.value;
        request(async () => this.devices(await this.backend.audioSetDefault(id)), field);
      }
      if (field.dataset.mixerVolume) {
        const id = field.dataset.mixerVolume;
        request(async () => {
          await this.backend.mixerSet(id, { volume: value });
          const row = sessions.find(session => session.id === id);
          if (row) row.volume = value;
        }, field);
      }
    });
    root.addEventListener("click", event => {
      const button = (event.target as Element).closest<HTMLButtonElement>("button");
      if (button?.hasAttribute("data-master-mute")) request(async () => {
        if (this.#master) this.master(await this.backend.audioMasterSet({ muted: !this.#master.muted }));
      });
      if (button?.dataset.mixerMute) {
        const id = button.dataset.mixerMute;
        request(async () => {
          const current = sessions.find(session => session.id === id);
          if (!current) return;
          const muted = !current.muted;
          await this.backend.mixerSet(id, { muted });
          const row = sessions.find(session => session.id === id);
          if (row) row.muted = muted;
        });
      }
      if (button?.dataset.page === "mixer") {
        this.#mixerPage += Number(button.dataset.step);
        this.#paintMixer(sessions);
        root.querySelector<HTMLElement>(`[data-page=mixer][data-step="${button.dataset.step}"]:enabled`)?.focus();
      }
    });
    let mixerTimer = 0;
    let stopped = false;
    const sampleMixer = async () => {
      try {
        const next = await this.backend.mixerList();
        if (stopped) return;
        sessions = next;
        this.#paintMixer(sessions);
      } catch {
        if (stopped) return;
        const status = root.querySelector<HTMLElement>(".control-status")!;
        status.textContent = t("app_mixer_unavailable");
        status.hidden = false;
      } finally {
        if (!stopped) mixerTimer = window.setTimeout(sampleMixer, 1000);
      }
    };
    this.#detach = () => {
      stopped = true;
      clearTimeout(mixerTimer);
      if (this.#root === root) this.#root = null;
    };
    this.#paintMixer(sessions);
    void sampleMixer();
  }

  #paint() {
    const root = this.#root;
    if (!root?.isConnected) return;
    const output = root.querySelector<HTMLSelectElement>("[data-output]")!;
    const options = this.#devices.map(device => `<option value="${escape(device.id)}">${escape(device.name)}</option>`).join("")
      || `<option value="">${th("no_output_available")}</option>`;
    if (!output.hasAttribute("data-control-editing")) {
      if (output.dataset.options !== options) { output.innerHTML = options; output.dataset.options = options; }
      output.value = this.#devices.find(device => device.isDefault)?.id ?? this.#devices[0]?.id ?? "";
    }
    output.disabled = !this.#devices.length;
    const mute = root.querySelector<HTMLButtonElement>("[data-master-mute]")!;
    mute.disabled = !this.#master;
    const label = this.#master?.muted ? t("unmute") : t("mute_audio");
    if (mute.getAttribute("aria-label") !== label) {
      mute.setAttribute("aria-label", label);
      mute.innerHTML = icon(this.#master?.muted ? "mute" : "volume", 16);
    }
    const pressed = String(!!this.#master?.muted);
    if (mute.getAttribute("aria-pressed") !== pressed) mute.setAttribute("aria-pressed", pressed);
    const volume = root.querySelector<HTMLInputElement>("[data-master-volume]")!;
    volume.disabled = !this.#master;
    this.#setRange(volume, this.#master?.volume);
    root.querySelector<HTMLElement>("[data-brightness]")!.hidden = !this.#brightness?.supported;
    this.#setRange(root.querySelector<HTMLInputElement>("[data-brightness-level]")!, this.#brightness?.value);
  }

  #setRange(input: HTMLInputElement, value?: number) {
    if (input.hasAttribute("data-control-editing")) return;
    const amount = Math.round((value ?? 0) * 100);
    input.value = String(amount);
    input.style.setProperty("--progress", String(amount / 100));
    const out = input.closest(".hardware-level, .mixer-row")?.querySelector("output");
    if (out) out.value = value == null ? "—" : amount + "%";
  }

  #paintMixer(sessions: MixerSession[]) {
    const root = this.#root?.querySelector<HTMLElement>("[data-mixer]");
    if (!root?.isConnected) return;
    const page = pageOf(sessions.length, this.#mixerPage, 3);
    this.#mixerPage = page.index;
    const visible = sessions.slice(page.start, page.end);
    const key = JSON.stringify([page.index, page.pages, visible.map(({ id, displayName, icon }) => [id, displayName, icon])]);
    if (key !== this.#mixerKey) {
      this.#mixerKey = key;
      root.innerHTML = `<div class="mixer-heading"><h2>${th("app_mixer")}</h2>${pager(page, "mixer")}</div>
        ${visible.map(session => {
          const name = escape(session.displayName);
          const image = imageUrl(session.icon);
          return `<div class="mixer-row"><button type="button" class="icon-button" data-mixer-mute="${escape(session.id)}"></button>
            <span class="mixer-app">${image ? `<img src="${image}" alt="">` : icon("music", 14)}<span title="${name}">${name}</span></span>
            <input type="range" aria-label="${th("app_volume_label", { app: session.displayName })}" data-mixer-volume="${escape(session.id)}" min="0" max="100"><output></output></div>`;
        }).join("") || `<p class="mixer-empty">${th("no_audio_sessions_yet")}</p>`}`;
    }
    for (const session of visible) {
      const button = root.querySelector<HTMLButtonElement>(`[data-mixer-mute="${CSS.escape(session.id)}"]`)!;
      const label = t(session.muted ? "unmute_app" : "mute_app", { app: session.displayName });
      if (button.getAttribute("aria-label") !== label) {
        button.setAttribute("aria-label", label);
        button.setAttribute("aria-pressed", String(session.muted));
        button.innerHTML = icon(session.muted ? "mute" : "volume", 14);
      }
      this.#setRange(root.querySelector<HTMLInputElement>(`[data-mixer-volume="${CSS.escape(session.id)}"]`)!, session.volume);
    }
  }
}
