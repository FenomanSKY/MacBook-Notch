import { t, th } from "./i18n";
// [Diubah oleh Gemini - 2026-11-29] Dipindahkan dari src/v6/device-network.ts untuk menyatukan satu sumber kebenaran di src/.
import type { NetworkStats } from "./contract";
import { escape, percent, transferRate } from "./format";
import { icon, type Glyph } from "./icons";

const kinds = { wifi: "Wi-Fi", ethernet: "Ethernet", get cellular() { return t("cellular"); }, get other() { return t("other_network"); } } as const;

export function networkStatus(stats: NetworkStats | null): { name: string; glyph: Glyph } {
  if (!stats) return { name: t("waiting_for_network_data"), glyph: "globe" };
  if (!stats.online) return { name: t("disconnected"), glyph: "offline" };
  return { name: stats.kind ? kinds[stats.kind] : t("connected"), glyph: !stats.kind || stats.kind === "other" ? "globe" : stats.kind };
}

export function renderNetwork(stats: NetworkStats | null, showSsid: boolean): string {
  const { name, glyph } = networkStatus(stats);
  const wifi = stats?.online && stats.kind === "wifi" && showSsid;
  const ssid = wifi && stats.ssid ? '<span class="network-ssid">' +
    escape(stats.ssid) + '</span>' : "";
  const signal = wifi && stats.signalPct !== null ? `<span aria-label="${th("signal", { value: percent(stats.signalPct) })}">` +
    percent(stats.signalPct) + '</span>' : "";
  return `<section class="network"><div class="network-heading"><h2>${th("network")}</h2>
    <div class="network-rates">
      <span><span aria-hidden="true">↓</span> <span class="sr-only">${th("download")}</span> <strong>${transferRate(stats?.online ? stats.downBps : undefined)}</strong></span>
      <span><span aria-hidden="true">↑</span> <span class="sr-only">${th("upload")}</span> <strong>${transferRate(stats?.online ? stats.upBps : undefined)}</strong></span>
    </div></div>
    <div class="network-status">${icon(glyph)}<span>${name}</span>${ssid}${signal}</div></section>`;
}
