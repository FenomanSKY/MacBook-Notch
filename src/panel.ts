import { t, th } from "./i18n";
import { weatherDescription } from "./i18n/weather";
// [Diubah oleh Gemini - 2026-12-01] Impor duration dari guard-meta agar quotes.json tidak terbawa ke bundel awal.
import { duration } from "./guard-meta";
// [Diubah oleh Gemini - 2026-11-29] Dipindahkan dari src/v6/panel.ts untuk menyatukan satu sumber kebenaran di src/.
import type { AudioSession, MenuTab, Settings, SystemStats, TokenReport, Weather } from "./contract";
import { clamp, clock, compactNumber, cost, escape, numeric, percent, temperature, windSpeed } from "./format";
import { batteryIcon, icon, weatherIcon, type Glyph } from "./icons";

import { positionHandle } from "./position-drag";

export type Tab = MenuTab | "home" | "todo" | "calendar" | "screentime" | "settings" | "notifications";
export const tabs: { key: Tab; label: string; glyph: Glyph }[] = [
  { key: "home", get label() { return t("home"); }, glyph: "panels" },
  { key: "music", get label() { return t("music"); }, glyph: "music" },
  { key: "focus", get label() { return t("focus"); }, glyph: "timer" },
  { key: "todo", get label() { return t("to_do"); }, glyph: "tasks" },
  { key: "calendar", get label() { return t("calendar"); }, glyph: "calendar" },
  { key: "screentime", get label() { return t("screen_time"); }, glyph: "chart" },
  { key: "device", get label() { return t("device"); }, glyph: "chip" },
  { key: "control", get label() { return t("controls"); }, glyph: "volume" },
  { key: "weather", get label() { return t("weather"); }, glyph: "cloud" },
  { key: "tokens", get label() { return t("ai_tokens"); }, glyph: "token" },
  { key: "file", get label() { return t("file_shelf_tab"); }, glyph: "folder" },
  { key: "convert", get label() { return t("file_convert"); }, glyph: "repeat" },
  { key: "compress", get label() { return t("file_compress"); }, glyph: "inbox" },
  { key: "notes", get label() { return t("notes"); }, glyph: "note" },
  { key: "streak", get label() { return t("streak"); }, glyph: "bolt" },
  { key: "clipboard", get label() { return t("clipboard"); }, glyph: "clipboard" },
  { key: "notifications", get label() { return t("notifications"); }, glyph: "bell" },
  { key: "settings", get label() { return t("settings"); }, glyph: "gear" },
];

// [Diubah oleh Gemini - 2026-12-01] Navigasi 5 pilar V18 (Now/Focus/Desk/Files/System) + sub-pil kontekstual + cari cepat (Ctrl+K) dengan kompatibilitas penuh selector tab lama.
export type Pillar = "now" | "focus" | "desk" | "files" | "system";
export const pillars: { key: Pillar; label: string; glyph: Glyph; tabs: Tab[] }[] = [
  { key: "now", get label() { return t("pillar_now"); }, glyph: "panels", tabs: ["home", "music", "control"] },
  { key: "focus", get label() { return t("pillar_focus"); }, glyph: "timer", tabs: ["focus", "streak", "screentime"] },
  { key: "desk", get label() { return t("pillar_desk"); }, glyph: "note", tabs: ["notes", "todo", "calendar", "clipboard"] },
  { key: "files", get label() { return t("pillar_files"); }, glyph: "folder", tabs: ["file", "convert", "compress"] },
  { key: "system", get label() { return t("pillar_system"); }, glyph: "chip", tabs: ["device", "weather", "tokens", "notifications"] },
];

export function pillarFor(tab: Tab): Pillar | null {
  return pillars.find(pillar => pillar.tabs.includes(tab))?.key ?? null;
}

export function pillarTabs(pillar: Pillar, available: Tab[]): Tab[] {
  const entry = pillars.find(item => item.key === pillar);
  if (!entry) return [];
  return entry.tabs.filter(key => available.includes(key));
}

function tabButton(key: Tab, active: Tab, className = "", showLabel = true, inPillar = true): string {
  const { label, glyph } = tabs.find(tab => tab.key === key)!;
  return '<button type="button" id="tab-' + key + '" data-panel-tab="' + key + '" data-in-pillar="' + String(inPillar) +
    '" class="' + className + '" aria-controls="detail-body" aria-label="' + label + '" title="' + label + '"' +
    (key === active ? ' aria-current="true"' : '') + '>' + icon(glyph, showLabel ? 14 : 16) +
    (showLabel ? '<span>' + escape(label) + '</span>' : '') + '</button>';
}

export function renderPillars(available: Tab[], activePillar: Pillar | null): string {
  return pillars.filter(pillar => pillar.tabs.some(key => available.includes(key))).map(pillar =>
    `<button type="button" data-pillar="${pillar.key}" aria-pressed="${String(pillar.key === activePillar)}">${icon(pillar.glyph, 13)}<span>${escape(pillar.label)}</span></button>`
  ).join("");
}

export function renderTabs(available: Tab[], active: Tab, activePillar: Pillar = pillarFor(active) ?? "now"): string {
  const visible = available.filter(key => key !== "settings");
  const activeSet = new Set(pillarTabs(activePillar, visible));
  const ordered = [
    ...pillarTabs(activePillar, visible),
    ...visible.filter(key => !activeSet.has(key)),
  ];
  return ordered.map(key => tabButton(key, active, "subpill-tab", true, activeSet.has(key))).join("")
    + '<span class="tab-pillar-spacer" aria-hidden="true"></span>';
}

export function renderPanel(): string {
  return `<div class="panel">
    <header class="panel-header">
      <h1 class="sr-only">${th("drop_panels")}</h1>
      <div class="pillar-bar">
        <nav class="pillar-nav" data-pillar-nav aria-label="${th("panel_pillars")}"></nav>
        <div class="panel-tools">
          <span class="notch-privacy-slot"></span>
          <button class="icon-button frame-button" type="button" data-action="quick-jump" aria-label="${th("quick_jump")}" title="${th("quick_jump")}">${icon("search", 15)}</button>
          <button class="icon-button frame-button" type="button" id="tab-notifications" data-notification-history data-action="notifications" aria-label="${th("notification_history")}" title="${th("notification_history")}" hidden>${icon("bell", 15)}</button>
          ${tabButton("settings", "home", "icon-button frame-button panel-settings", false, false)}
          ${positionHandle()}
          <button class="icon-button frame-button" type="button" data-action="close" aria-label="${th("close_panel")}" title="${th("close_panel")}">${icon("collapse", 16)}</button>
        </div>
      </div>
      <div class="subnav-row">
        <div class="tab-strip">
          <nav class="detail-tabs" id="detail-tabs" aria-label="${th("drop_panels_sections")}"></nav>
        </div>
        <span class="panel-tab-title" data-tab-title aria-hidden="true"></span>
        <button class="lyrics-toggle" type="button" data-action="lyrics-toggle" aria-pressed="false" hidden>${th("lyrics")}</button>
      </div>
    </header>
    <div class="quick-jump" data-quick-jump hidden>
      <input type="search" data-quick-jump-input aria-label="${th("quick_jump")}" placeholder="${th("quick_jump_placeholder")}" autocomplete="off">
      <div class="quick-jump-list" data-quick-jump-list></div>
    </div>
    <aside class="opening-tip" data-opening-tip hidden><span></span><button type="button" class="icon-button" data-dismiss-tip aria-label="${th("dismiss_tip")}">×</button></aside>
    <section id="detail-body" class="panel-scroll" data-detail-body></section>
  </div>`;
}

export function renderCurrent(weather: Weather | null, units: Settings["weather"]["units"]): string {
  if (!weather) return `<span class="weather-missing" role="status">${icon("cloud", 24)} ${th("weather_unavailable")}</span>`;
  const location = weather.locationName?.trim() || `${numeric(weather.lat)}°, ${numeric(weather.lon)}°`;
  return `<div class="current-primary">
    <div class="current-icon">${weatherIcon(weather.code, weather.isDay, 31)}</div>
    <div class="current-temp" title="${th("temperature_label", { unit: units === "imperial" ? "°F" : "°C" })}">${temperature(weather.tempC, units)}</div>
    <div class="current-location">
      <span title="${escape(location)}">${icon("pin", 12)} ${escape(location)}</span>
      <span>${escape(weatherDescription(weather.code))}</span>
    </div>
  </div>
  <div class="weather-details" aria-label="${th("weather_details")}">
    <span>${weather.apparentC === null ? t("feels_like") : t("feels_like_value", { value: temperature(weather.apparentC, units) })}</span>
    <span title="${th("humidity")}" aria-label="${th("humidity")} · ${percent(weather.humidity)}">${icon("water", 12)} ${percent(weather.humidity)}</span>
    <span title="${th("wind_speed")}" aria-label="${th("wind_speed")} · ${weather.windKmh === null ? t("unavailable") : windSpeed(weather.windKmh, units)}">${icon("wind", 12)} ${weather.windKmh === null ? "—" : windSpeed(weather.windKmh, units)}</span>
  </div>`;
}

const oneDay = 86_400_000;
function isForecastDay(date: number, weather: Weather): boolean {
  if (weather.sunrise === null || weather.sunset === null) return weather.isDay;
  const sinceRise = ((date - weather.sunrise) % oneDay + oneDay) % oneDay;
  const dayLength = ((weather.sunset - weather.sunrise) % oneDay + oneDay) % oneDay;
  return sinceRise < dayLength;
}

export function renderForecast(weather: Weather | null, units: Settings["weather"]["units"], mock: boolean): string {
  const hours = weather?.hourly.slice(0, 8) ?? [];
  return `<h2>${th("forecast")} ${hours.length ? th("hours", { count: hours.length }) : th("per_hour")}</h2>
    ${!hours.length || !weather ? `<div class="forecast-empty" role="status">${th("forecast_unavailable")}</div>`
      : `<div class="forecast-hours" style="--hours:${hours.length}">
        ${hours.map(item => {
          const label = clock(item.t, { hour: "2-digit", minute: "2-digit", hourCycle: "h23" }, mock).replace(".", ":");
          const day = isForecastDay(item.t, weather);
          return `<div class="forecast-hour ${day ? "sun-hour" : "moon-hour"}"><time datetime="${new Date(item.t).toISOString()}">${label}</time>
            ${weatherIcon(item.code, day, 15)}<strong>${temperature(item.tempC, units)}</strong></div>`;
        }).join("")}</div>`}`;
}

const metricList = [
  { key: "cpuPct", get name() { return t("cpu"); } },
  { key: "gpuPct", name: "GPU" },
  { key: "ramPct", get name() { return t("ram"); } },
] as const;
export type Sample = Pick<SystemStats, "now" | "cpuPct" | "gpuPct" | "ramPct">;

function trace(history: Sample[], metric: typeof metricList[number]["key"], now: number): string {
  if (!history.length) return "";
  let lifted = true;
  return history.map(sample => {
    const value = sample[metric];
    if (value === null) { lifted = true; return ""; }
    const x = clamp((sample.now - now + 60000) / 60000, 0, 1) * 118 + 1;
    const y = 28 - clamp(value, 0, 100) * .26;
    const point = `${lifted ? "M" : "L"}${x.toFixed(1)} ${y.toFixed(1)}`;
    lifted = false;
    return point;
  }).join(" ");
}

export function renderDevice(stats: SystemStats | null, history: Sample[]): string {
  const battery = stats?.batteryPct ?? null;
  const timeLeft = stats?.batteryMinutesLeft;
  const remaining = timeLeft == null ? "" : duration(timeLeft * 60);
  const batteryLabel = stats?.charging ? t("charging_short") : remaining ? t("remaining_duration", { duration: remaining }) : battery === null ? t("unavailable_label") : "";
  return `<div class="section-title">${icon("chip", 15)}<h2>${th("device")}</h2>
    <div class="device-battery" role="group" aria-label="${th("battery")}">
      ${batteryIcon(battery, stats?.charging ?? false)} <strong>${percent(battery)}</strong>
      ${batteryLabel ? `<span class="battery-detail">${batteryLabel}</span>` : ""}
    </div>
  </div>
  <div class="device-metrics">
    ${metricList.map(({ key, name }) => {
      const value = stats?.[key] ?? null;
      const detail = name === t("ram") && stats ? `${numeric(stats.ramUsedGb)} / ${numeric(stats.ramTotalGb)} GB`
        : name === "GPU" ? stats?.gpuName : null;
      return `<div class="metric"><span class="metric-label">${name}</span><strong>${percent(value)}</strong>
        ${detail ? `<small class="metric-meta">${escape(detail)}</small>` : ""}
        <svg viewBox="0 0 120 32" preserveAspectRatio="none" role="img" aria-label="${th("metric_history", { name })}"><path class="metric-base" d="M1 29H119"/><path class="metric-trace" d="${trace(history, key, stats?.now ?? Date.now())}"/></svg></div>`;
    }).join("")}
  </div>`;
}

export function renderDeviceAudio(sessions: AudioSession[]): string {
  const active = sessions.filter(session => session.active && !session.isMediaSource);
  if (!active.length) return "";
  const extra = active.length - 2;
  return `<div class="app-audio" role="group" aria-label="${th("app_audio")}">${icon("wave", 16)}
    ${active.slice(0, 2).map(session => `<span class="app-audio-name">${escape(session.displayName)}</span>`).join("")}
    ${extra > 0 ? `<span class="app-audio-extra" aria-hidden="true">+${extra}</span><span class="sr-only">${th("more_apps", { count: extra })}</span>` : ""}
  </div>`;
}

type LimitWindow = { used: number | null; name: string; resetAt: number | null };

function limitCaption(window: LimitWindow, now: number, mock: boolean): string {
  if (window.resetAt === null) return "—";
  const options: Intl.DateTimeFormatOptions = { hour: "2-digit", minute: "2-digit", hourCycle: "h23" };
  const today = clock(now, { dateStyle: "short" }, mock) === clock(window.resetAt, { dateStyle: "short" }, mock);
  if (!today) Object.assign(options, { day: "numeric", month: "short" });
  return clock(window.resetAt, options, mock).replace(/(\d)\.(\d{2})$/, "$1:$2");
}

function renderLimit(window: LimitWindow, now: number, mock: boolean): string {
  const used = window.used === null ? null : clamp(window.used, 0, 100);
  const level = used === null || used < 70 ? "normal" : used <= 90 ? "warning" : "critical";
  const reset = limitCaption(window, now, mock);
  return `<div class="token-limit" data-level="${level}">
    <span>${window.name}</span>
    <span class="limit-track" role="meter" aria-label="${th("limit_used", { name: window.name })}" aria-valuemin="0" aria-valuemax="100" ${used === null ? `aria-valuetext="${th("unavailable_label")}"` : `aria-valuenow="${used}"`}><i style="--progress:${(used ?? 0) / 100}"></i></span>
    <strong>${percent(used)}</strong><span class="reset-time" title="${th("reset_time", { time: reset })}">${reset}</span>
  </div>`;
}

export function renderTokens(report: TokenReport, now: number, mock: boolean): string {
  const limits = report.codex.limits;
  const windows: LimitWindow[] = [
    { used: limits?.primaryPct ?? null, name: t("hours", { count: 5 }), resetAt: limits?.primaryResetsAt ?? null },
    { used: limits?.secondaryPct ?? null, name: t("weekly"), resetAt: limits?.secondaryResetsAt ?? null },
  ];
  return `<div class="section-title"><h2>${th("ai_tokens_today")}</h2>
    <span class="total-cost" title="${th("estimated_cost_in_usd")}">${cost(report.claude.estCostUsd + report.codex.estCostUsd)}</span></div>
    <div class="token-totals">
      <div><span class="token-name">${th("claude")}</span><strong title="${th("token_count", { count: report.claude.total })}">${compactNumber(report.claude.total)}</strong></div>
      <div><span class="token-name">${th("codex")}</span><strong title="${th("token_count", { count: report.codex.total })}">${compactNumber(report.codex.total)}</strong></div>
    </div>
    <div class="token-estimates"><span>${th("rate")} <strong>${th("rate_per_hour", { value: compactNumber(report.burnPerHour) })}</strong></span><span>${th("projected")} <strong>${compactNumber(report.projectedEndOfDay)}</strong></span></div>
    <div class="token-limits" aria-label="${th("codex_limit_used")}">
      <div class="limit-header"><span>${th("codex_limit_used")}</span><span>${th("reset")}</span></div>
      ${windows.map(window => renderLimit(window, now, mock)).join("")}
    </div>`;
}
