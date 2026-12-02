import type { DeviceConnection, IslandShape, StatusRegions, SystemHud } from "./contract";
import { escape, imageUrl, percent, transferRate } from "./format";
import { icon } from "./icons";
import { t } from "./i18n";
import { devicePresentation, hudPresentation, placeStatus, type LiveIndicator } from "./live-status";
import { notchToastRow } from "./notch";

function chip(kind: string, label: string, content: string): string {
  return `<span data-live-kind="${kind}" title="${escape(label)}" aria-label="${escape(label)}" role="img">${content}</span>`;
}

function downloadButton(kind: string, label: string, content: string): string {
  return `<button type="button" data-open-downloads data-live-kind="${kind}" title="${escape(label)}" aria-label="${escape(label)}">${content}</button>`;
}

function indicator(item: LiveIndicator): string {
  switch (item.kind) {
    case "music": {
      const art = imageUrl(item.thumbnail);
      return chip(item.kind, t("live_music", { title: item.title }), art ? `<img alt="" src="${art}">` : icon("music", 13));
    }
    case "focus": return chip(item.kind, t("live_focus", { time: item.time }), icon("timer", 13) + escape(item.time));
    case "dictation": return chip(item.kind, t("live_dictation"), icon("microphone", 13));
    case "reminder": return chip(item.kind, item.title, icon("bell", 13));
    case "download": {
      const rate = transferRate(item.rateBps);
      return downloadButton(item.kind, t("live_downloads", { count: item.count, rate }),
        icon("download", 13) + '<span class="live-download-rate">' + escape(rate) + "</span>");
    }
    case "camera":
    case "microphone": {
      const label = t(item.kind === "camera" ? "live_camera" : "live_microphone");
      return chip(item.kind, item.app ? t("live_privacy_app", { label, app: item.app }) : label, '<i aria-hidden="true"></i>');
    }
  }
}

function notchWings(items: readonly LiveIndicator[], ready: string): string {
  let left = "";
  let right = "";
  for (const item of items) {
    if (item.kind === "music") {
      left += indicator(item);
      right += '<span class="notch-wave" aria-hidden="true"><i></i><i></i><i></i><i></i><i></i></span>';
    } else if (item.kind === "focus") {
      const label = t("live_focus", { time: item.time });
      left += chip("focus-icon", label, icon("timer", 14));
      right += chip(item.kind, label, escape(item.time));
    } else if (item.kind === "camera" || item.kind === "microphone" || item.kind === "dictation") {
      right += indicator(item);
    } else {
      left += indicator(item);
    }
  }
  return left || right || ready
    ? `<div class="notch-wing-left">${left}${ready}</div><div class="notch-wing-right">${right}</div>` : "";
}

function paintNotchWings(root: HTMLElement, markup: string): void {
  const template = document.createElement("template");
  template.innerHTML = markup;
  const key = (node: Element) => node.getAttribute("data-live-kind") ?? node.className;
  for (const [index, next] of [...template.content.children].entries()) {
    const wing = root.children[index];
    const remaining = new Map([...wing.children].map(node => [key(node), node]));
    for (const [i, item] of [...next.children].entries()) {
      const id = key(item);
      const existing = remaining.get(id);
      const node = existing?.outerHTML === item.outerHTML ? existing : item;
      if (existing && node !== existing) existing.replaceWith(node);
      if (wing.children[i] !== node) wing.insertBefore(node, wing.children[i] ?? null);
      remaining.delete(id);
    }
    for (const item of remaining.values()) item.remove();
  }
}

function layer(parent: HTMLElement, name: string, passive = true): HTMLElement {
  const element = document.createElement("div");
  element.className = "status-edge " + name;
  element.hidden = true;
  if (passive) element.setAttribute("role", "status");
  parent.append(element);
  return element;
}

export class EdgeStatusView {
  #live: HTMLElement;
  #hud: HTMLElement;
  #device: HTMLElement;
  #hudIcon: HTMLElement;
  #hudLabel: HTMLElement;
  #hudValue: HTMLElement;
  #hudLevel: HTMLElement;
  #liveMarkup = "";
  #liveWidth = 0;
  #hudState?: SystemHud;
  #deviceState?: DeviceConnection;
  #hudTimer = 0;
  #deviceTimer = 0;
  #changed: () => void;

  constructor(private host: HTMLElement, changed: () => void) {
    this.#changed = changed;
    this.#live = layer(host, "status-live", false);
    this.#hud = layer(host, "status-hud");
    this.#device = layer(host, "status-device");
    this.#hud.innerHTML = '<i data-hud-icon></i><span data-hud-label></span><strong data-hud-value></strong><i data-hud-track aria-hidden="true"><i data-hud-level></i></i>';
    this.#hudIcon = this.#hud.querySelector("[data-hud-icon]")!;
    this.#hudLabel = this.#hud.querySelector("[data-hud-label]")!;
    this.#hudValue = this.#hud.querySelector("[data-hud-value]")!;
    this.#hudLevel = this.#hud.querySelector("[data-hud-level]")!;
  }

  get notchToastCount(): number {
    return Number(!this.#hud.hidden) + Number(!this.#device.hidden);
  }

  live(items: readonly LiveIndicator[], finished: number, notch = false, slot?: HTMLElement): void {
    const parent = slot ?? this.host;
    if (this.#live.parentElement !== parent) parent.append(this.#live);
    this.#live.toggleAttribute("data-notch-embedded", !!slot);
    if (notch) {
      this.#live.style.removeProperty("left");
      this.#live.style.removeProperty("top");
    }
    if (!items.length && !finished && !this.#liveMarkup) return;
    const ready = finished
      ? downloadButton("download-ready", t("live_downloads_ready", { count: finished }), icon("check", 13))
      : "";
    const markup = notch && !slot ? notchWings(items, ready) : items.map(indicator).join("") + ready;
    if (markup === this.#liveMarkup) return;
    const active = this.#live.contains(document.activeElement) && (document.activeElement as HTMLElement).dataset.liveKind;
    this.#liveMarkup = markup;
    if (markup && notch && !slot && this.#live.firstElementChild?.matches(".notch-wing-left")) {
      paintNotchWings(this.#live, markup);
    } else {
      this.#live.innerHTML = markup;
    }
    this.#live.hidden = !markup;
    if (active) this.#live.querySelector<HTMLElement>(`button[data-live-kind="${CSS.escape(active)}"]`)?.focus({ preventScroll: true });
    const width = markup && !notch ? Math.ceil(this.#live.getBoundingClientRect().width) : 0;
    if (this.#liveWidth !== width) {
      this.#liveWidth = width;
      this.#changed();
    }
  }

  showHud(hud: SystemHud): void {
    this.#hudState = hud;
    this.#hud.hidden = false;
    this.#paintHud();
    clearTimeout(this.#hudTimer);
    this.#hudTimer = window.setTimeout(() => {
      this.#hudState = undefined;
      this.#hud.hidden = true;
      this.#changed();
    }, 1600);
    this.#changed();
  }

  showDevice(device: DeviceConnection): void {
    this.#deviceState = device;
    this.#device.hidden = false;
    this.#paintDevice();
    clearTimeout(this.#deviceTimer);
    this.#deviceTimer = window.setTimeout(() => {
      this.#deviceState = undefined;
      this.#device.hidden = true;
      this.#changed();
    }, 2500);
    this.#changed();
  }

  clearToasts(): void {
    if (!this.#deviceState && !this.#hudState) return;
    clearTimeout(this.#hudTimer);
    clearTimeout(this.#deviceTimer);
    this.#deviceState = this.#hudState = undefined;
    this.#device.hidden = this.#hud.hidden = true;
    this.#changed();
  }

  relocalize(): void {
    if (this.#hudState) this.#paintHud();
    if (this.#deviceState) this.#paintDevice();
  }

  #paintHud(): void {
    const state = hudPresentation(this.#hudState!);
    if (this.#hudIcon.dataset.icon !== state.icon) {
      this.#hudIcon.dataset.icon = state.icon;
      this.#hudIcon.innerHTML = icon(state.icon, 16);
    }
    const name = t(state.label);
    if (this.#hudLabel.textContent !== name) this.#hudLabel.textContent = name;
    this.#hudValue.textContent = state.percent === undefined ? "" : percent(state.percent);
    this.#hud.toggleAttribute("data-has-level", state.percent !== undefined);
    if (state.percent !== undefined) this.#hudLevel.style.setProperty("--level", String(state.percent / 100));
  }

  #paintDevice(): void {
    const device = this.#deviceState!;
    const state = devicePresentation(device);
    const label = t(state.label);
    this.#device.innerHTML = icon(state.icon, 17) + `<span><b title="${escape(device.name)}">${escape(device.name)}</b><small>${escape(label)}</small></span>`
      + (state.battery === undefined ? "" : `<strong>${percent(state.battery)}</strong>`);
  }

  regions(shape: IslandShape): StatusRegions | undefined {
    if (!shape.w || !shape.h) return;
    if (shape.notchShoulder !== undefined) return this.#notchRegions(shape);
    const entries = [
      ["live", this.#live, this.#liveWidth, 24],
      ["hud", this.#hud, 192, 38],
      ["device", this.#device, 220, 40],
    ] as const;
    const visible = entries.filter(([, element, width]) => !element.hidden && width);
    if (!visible.length) return;
    const width = Math.max(...visible.map(([, , w]) => w));
    const height = visible.reduce((total, [, , , h]) => total + h + 4, -4);
    const origin = placeStatus(shape, { w: width, h: height }, { w: innerWidth, h: innerHeight });
    const regions: StatusRegions = {};
    let y = origin.y;
    for (const [name, element, w, h] of visible) {
      const x = origin.x + Math.floor((width - w) / 2);
      const left = x + "px";
      const top = y + "px";
      if (element.style.left !== left) element.style.left = left;
      if (element.style.top !== top) element.style.top = top;
      regions[name] = { x, y, w, h };
      y += h + 4;
    }
    return regions;
  }

  #notchRegions(shape: IslandShape): StatusRegions | undefined {
    if (!this.notchToastCount) return;
    const regions: StatusRegions = {};
    let top = shape.h - this.notchToastCount * notchToastRow;
    for (const [name, element, width] of [["hud", this.#hud, 192], ["device", this.#device, 220]] as const) {
      if (element.hidden) continue;
      const left = (shape.w - width) / 2;
      element.style.left = left + "px";
      element.style.top = top + "px";
      regions[name] = { x: shape.x + left, y: shape.y + top, w: width, h: 36 };
      top += notchToastRow;
    }
    return regions;
  }
}
