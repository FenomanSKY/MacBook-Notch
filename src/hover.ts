import { t, th } from "./i18n";
import { weatherDescription } from "./i18n/weather";
// [Diubah oleh Gemini - 2026-11-29] Dipindahkan dari src/v6/hover.ts untuk menyatukan satu sumber kebenaran di src/.
import type { HoverItem, NetworkStats, Settings, SystemStats, Weather } from "./contract";
import { clock, escape, percent, temperature, transferRate } from "./format";
import { batteryIcon, icon, weatherIcon } from "./icons";
import { networkStatus } from "./device-network";
import { renderSky } from "./sky";
import { localDay, shortDate, longDate } from "./calendar-date";
import { positionHandle } from "./position-drag";

export function hoverMarkup(items: HoverItem[], anchored = false, notch = false): string {
  const show = (item: HoverItem, html: string) => items.includes(item) ? html : "";
  const overview = `<div class="bowl-overview">
      ${show("weather", '<div class="bowl-weather" data-hover-weather></div>')}
      <div class="bowl-center"><div data-hover-sky></div><div data-media-player hidden></div></div>
      ${show("device", '<div class="bowl-device" data-hover-device></div>')}
    </div>${notch ? "" : positionHandle()}`;
  const timeRow = `<div class="bowl-time-row">
      <span class="bowl-context"><button type="button" class="notification-badge" data-action="notifications" aria-controls="detail-body" hidden>${icon("bell", 13)}<span></span></button>${show("network", '<span class="hover-network" data-hover-network></span>')}${show("focus", '<span class="bowl-focus" data-focus-time hidden></span>')}</span>
      <div class="bowl-clock-stack">
        <button type="button" class="bowl-clock" data-action="expand" aria-label="${th("open_drop_panels")}"><span class="bowl-mark">${icon("panels", 15)}</span><time data-clock></time></button>
        <button type="button" class="bowl-date" data-action="calendar-today"><time data-bowl-date></time><i aria-hidden="true" hidden></i></button>
      </div>
      <span class="bowl-side">${show("battery", '<span class="bowl-battery" data-hover-battery hidden></span>')}
        <button type="button" class="icon-button music-open" data-action="music-open" aria-label="${th("open_music_mode")}" hidden>${icon("music", 16)}</button></span>
    </div>`;
  const agenda = '<button type="button" class="bowl-note bowl-agenda" data-action="calendar-upcoming" data-hover-note hidden></button>';
  if (notch) {
    const quick = [
      ["folder", "file_shelf", 'data-panel-tab="file"'],
      ["camera", "quick_mirror", 'data-action="quick-mirror"'],
      ["download", "downloads", "data-open-downloads"],
      ["timer", "focus", 'data-panel-tab="focus"'],
      ["calendar", "calendar", 'data-action="calendar-today"'],
    ] as const;
    return `<div class="notch-overview">
      <div class="notch-toolbar">${timeRow}<div class="notch-toolbar-tools"><span class="notch-privacy-slot"></span>${positionHandle()}
        <button type="button" class="icon-button notch-close" data-action="close" aria-label="${th("close_panel")}" title="${th("close_panel")}">${icon("collapse", 16)}</button>
      </div></div>
      ${overview}
      <nav class="notch-shortcuts" aria-label="${th("drop_panels_sections")}">
        ${quick.map(([glyph, label, action]) => `<button type="button" ${action}>${icon(glyph, 14)}<span>${th(label)}</span></button>`).join("")}
      </nav>
      <div class="notch-extras">
        ${agenda}${show("streak", '<div class="bowl-streak" data-hover-streak hidden></div>')}
        ${items.includes("launcher") || items.includes("tasks") ? '<div class="bowl-launcher" data-launcher></div>' : ""}
      </div>
      <div class="bowl-nudge" data-guard-nudge hidden></div>
    </div>`;
  }
  return `<div class="bowl">
    ${anchored ? timeRow + agenda + overview : overview + timeRow}
    ${show("streak", '<div class="bowl-streak" data-hover-streak hidden></div>')}
    ${items.includes("launcher") || items.includes("tasks") ? '<div class="bowl-launcher" data-launcher></div>' : ""}
    ${anchored ? "" : agenda}
    <div class="bowl-nudge" data-guard-nudge hidden></div>
  </div>`;
}

export function updateHoverNetwork(slot: HTMLElement, stats: NetworkStats | null, enabled: boolean, now: number): void {
  const second = Math.floor(now / 1000);
  if (slot.dataset.second === String(second) && slot.dataset.enabled === String(enabled)) return;
  slot.dataset.second = String(second);
  slot.dataset.enabled = String(enabled);
  const { name, glyph } = networkStatus(stats);
  const layout = enabled ? glyph : "";
  if (slot.dataset.layout !== layout) {
    slot.dataset.layout = layout;
    slot.innerHTML = layout ? `<span role="img" aria-label="${name}" title="${name}">${icon(glyph, 15)}</span><span class="hover-rates"><span><b aria-hidden="true">↓</b><span class="sr-only">${th("download")} </span><span data-down></span></span><span><b aria-hidden="true">↑</b><span class="sr-only">${th("upload")} </span><span data-up></span></span></span>` : "";
  }
  if (!layout) return;
  const down = slot.querySelector("[data-down]")!;
  const up = slot.querySelector("[data-up]")!;
  const nextDown = transferRate(stats?.online ? stats.downBps : undefined);
  const nextUp = transferRate(stats?.online ? stats.upBps : undefined);
  if (down.textContent !== nextDown) down.textContent = nextDown;
  if (up.textContent !== nextUp) up.textContent = nextUp;
}

export function updateHoverWeather(surface: HTMLElement, weather: Weather | null, units: Settings["weather"]["units"]): void {
  const description = weather ? weatherDescription(weather.code) : t("weather_unavailable");
  const slot = surface.querySelector("[data-hover-weather]");
  if (!slot) return;
  slot.innerHTML = `
    <span class="bowl-weather-icon">${weather ? weatherIcon(weather.code, weather.isDay, 22) : icon("cloud", 22)}</span>
    <strong>${weather ? temperature(weather.tempC, units) : "—"}</strong><span>${escape(description)}</span>`;
}

// [Diubah oleh Gemini - 2026-11-29] Perbarui DOM RAM/CPU/baterai di hover secara inkremental hanya saat teks/status berubah.
export function updateHoverDevice(surface: HTMLElement, stats: SystemStats | null): void {
  const device = surface.querySelector<HTMLElement>("[data-hover-device]");
  if (device) {
    const ram = percent(stats?.ramPct);
    const cpu = percent(stats?.cpuPct);
    if (!device.firstElementChild) {
      device.innerHTML = `<div><span>${th("ram")}</span><strong data-hover-ram>${ram}</strong></div><div><span>${th("cpu")}</span><strong data-hover-cpu>${cpu}</strong></div>`;
    } else {
      const ramEl = device.querySelector("[data-hover-ram]")!;
      const cpuEl = device.querySelector("[data-hover-cpu]")!;
      if (ramEl.textContent !== ram) ramEl.textContent = ram;
      if (cpuEl.textContent !== cpu) cpuEl.textContent = cpu;
    }
  }
  const battery = stats?.batteryPct ?? null;
  const charge = stats?.charging ?? false;
  const element = surface.querySelector<HTMLElement>("[data-hover-battery]");
  if (!element) return;
  const low = String(battery !== null && battery < 15 && !charge);
  if (element.dataset.low !== low) element.dataset.low = low;
  const hideBattery = battery === null;
  if (element.hidden !== hideBattery) element.hidden = hideBattery;
  const batteryKey = `${battery ?? ""}/${charge}`;
  if (element.dataset.batteryKey !== batteryKey) {
    element.dataset.batteryKey = batteryKey;
    element.innerHTML = battery === null ? "" : `${batteryIcon(battery, charge)} <span>${percent(battery)}</span>`;
  }
}

export function updateHoverTime(surface: HTMLElement, settings: Settings, weather: Weather | null, now: number, mock: boolean, hasAgenda: boolean): void {
  const value = clock(now, { hour: "2-digit", minute: "2-digit", hourCycle: "h23",
    ...(settings.appearance.showSeconds ? { second: "2-digit" } : {}) }, mock).replaceAll(".", ":");
  const time = surface.querySelector<HTMLTimeElement>("[data-clock]")!;
  if (time.textContent !== value) time.textContent = value;
  if (time.dateTime !== value) time.dateTime = value;
  const date = localDay(now, mock ? "Asia/Jakarta" : undefined);
  const day = surface.querySelector<HTMLTimeElement>("[data-bowl-date]")!;
  const button = day.closest("button")!;
  const marker = button.querySelector("i")!;
  if (day.dateTime !== date) {
    day.dateTime = date;
    day.textContent = clock(now, shortDate, mock);
    button.title = clock(now, longDate, mock);
  }
  if (marker.hidden === hasAgenda) marker.hidden = !hasAgenda;
  const label = button.title + (hasAgenda ? " " + t("events_scheduled") : "");
  if (button.getAttribute("aria-label") !== label) button.setAttribute("aria-label", label);
  const sky = surface.querySelector<HTMLElement>("[data-hover-sky]")!;
  if (sky.hidden) return;
  const key = JSON.stringify([Math.floor(now / 60000), weather?.lat, weather?.lon, weather?.sunrise, weather?.sunset, settings.weather.lat, settings.weather.lon]);
  if (sky.dataset.minute !== key) {
    sky.dataset.minute = key;
    sky.innerHTML = renderSky(now, weather, settings.weather);
  }
}
