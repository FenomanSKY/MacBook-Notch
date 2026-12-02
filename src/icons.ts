const glyphs = {
  camera: '<rect x="2.8" y="6" width="13.5" height="12" rx="2.5"/><path d="m16.3 10 4.9-2.3v8.6l-4.9-2.3"/>',
  capslock: '<path d="M5 11.5 12 4l7 7.5h-4v4H9v-4Zm4 7h6"/>',
  bluetooth: '<path d="M7 6l10 12-5 4V2l5 4L7 18"/>',
  usb: '<path d="M12 21V3m-3 3 3-3 3 3M12 17l-6-5V9m6 5 6-5V7"/><circle cx="12" cy="21" r="1.3"/><circle cx="6" cy="8" r="1.2"/><path d="M17 5h2v2h-2z"/>',
  headphones: '<path d="M4 14v-2a8 8 0 0 1 16 0v2"/><rect x="3.5" y="12.5" width="4.5" height="7" rx="2"/><rect x="16" y="12.5" width="4.5" height="7" rx="2"/>',
  download: '<path d="M12 3v12m-4-4 4 4 4-4M4 16v4h16v-4"/>',
  microphone: '<rect x="9" y="3" width="6" height="12" rx="3"/><path d="M6 11v1a6 6 0 0 0 12 0v-1m-6 7v3m-3 0h6"/>',
  panels: '<path d="M3.5 6h17v6a6 6 0 0 1-6 6h-5a6 6 0 0 1-6-6Z"/><path d="M8 11h8m-6 3h4"/>',
  calendar: '<rect x="3.5" y="5.5" width="17" height="15" rx="3"/><path d="M7.5 3v5m9-5v5M4 10h16m-12 4h2m4 0h2m-8 3h2"/>',
  tasks: '<path d="M10 6h10m-10 6h10m-10 6h10M3 6l1.5 1.5L7 5m-4 7 1.5 1.5L7 11m-4 7 1.5 1.5L7 17"/>',
  chart: '<path d="M4 4v16h16M8 16v-3m4 3V8m4 8v-5m4 5V5"/>',
  grip: '<path d="M9 5h.01M15 5h.01M9 12h.01M15 12h.01M9 19h.01M15 19h.01" stroke-width="3.3"/>',
  reset: '<path d="M4 10a8 8 0 1 1 1.6 7M4 5v5h5"/>',
  equalizer: '<path d="M3 10v4m3-7v10m3-8v6m3-11v16m3-12v8m3-10v12m3-8v4"/>',
  sun: '<circle cx="12" cy="12" r="4"/><path d="M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 5"/>',
  moon: '<path d="M20.8 15a8.5 8.5 0 0 1-11.9-11A8.5 8.5 0 1 0 20.8 15Z"/>',
  cloud: '<path d="M7 18a4 4 0 0 1-.3-8 5.5 5.5 0 0 1 10.4 1.4A3.3 3.3 0 0 1 17 18Z"/>',
  partly: '<path d="M8.3 7a4.1 4.1 0 0 1 7.3 2.4M12 1.5v2m-6.7 1 1.4 1.4M19.5 5 18 6.5M5.8 18a3.5 3.5 0 0 1-.3-7 4.9 4.9 0 0 1 9.3 1.4A2.8 2.8 0 1 1 17 18Z"/>',
  moonCloud: '<path d="M18 10a6 6 0 0 1-5.5-7.5 6 6 0 0 0-4 4.2M6 19a3.5 3.5 0 0 1-.3-7 4.9 4.9 0 0 1 9.3 1.4A2.8 2.8 0 1 1 17 19Z"/>',
  fog: '<path d="M4 9h16M2 13h16M6 17h15"/>',
  rain: '<path d="M7 15a3.5 3.5 0 0 1-.3-7 5 5 0 0 1 9.5 1.5A2.8 2.8 0 1 1 17 15ZM9 18l-1 3m5-3-1 3m5-3-1 3"/>',
  snow: '<path d="M12 3v18m-8-13.5 16 9m-16 0 16-9M9 5l3 2 3-2m-6 14 3-2 3 2"/>',
  storm: '<path d="M8 15a4 4 0 0 1-.3-8 5 5 0 0 1 9.4 2A3 3 0 0 1 17 15m-4-3-3 5h4l-3 5"/>',
  pin: '<path d="M19 10c0 5-7 10-7 10S5 15 5 10a7 7 0 1 1 14 0Z"/><circle cx="12" cy="10" r="2"/>',
  chip: '<rect x="6" y="6" width="12" height="12" rx="2"/><path d="M9 3v3m6-3v3M3 9h3m-3 6h3m12-6h3m-3 6h3m-12 3v3m6-3v3"/><rect x="9" y="9" width="6" height="6" rx="1"/>',
  spark: '<path d="M12 2c.7 6 3.9 9.3 10 10-6.1.7-9.3 4-10 10-.7-6-3.9-9.3-10-10 6.1-.7 9.3-4 10-10Z"/>',
  gear: '<path d="m9 3-.7 2.2-2 .9-2.2-.8-1.8 3 1.7 1.6v2.2l-1.7 1.6 1.8 3 2.2-.8 2 .9L9 19h3.6l.7-2.2 2-.9 2.2.8 1.8-3-1.7-1.6V10l1.7-1.6-1.8-3-2.2.8-2-.9-.7-2.3Z" transform="translate(1.2 1)"/><circle cx="12" cy="12" r="2.8"/>',
  collapse: '<path d="m6 15 6-6 6 6"/>',
  token: '<path d="M12 3.5 19.5 7.8v8.4L12 20.5l-7.5-4.3V7.8Z"/><path d="M9 10h6m-6 4h6"/>',
  expand: '<path d="M14 4h6v6M10 20H4v-6M20 4l-7 7M4 20l7-7"/>',
  shrink: '<path d="M4 14h6v6m10-10h-6V4M3 21l7-7m11-11-7 7"/>',
  back: '<path d="m14 6-6 6 6 6"/>',
  next: '<path d="m9 6 6 6-6 6"/>',
  play: '<path d="m8 5 12 7-12 7Z" fill="currentColor" stroke="none"/>',
  pause: '<path d="M9 5v14m6-14v14" stroke-width="2.8"/>',
  skipNext: '<path d="m5 6 10 6-10 6Z" fill="currentColor" stroke="none"/><path d="M18 6v12" stroke-width="2.4"/>',
  skipPrev: '<path d="m19 6-10 6 10 6Z" fill="currentColor" stroke="none"/><path d="M6 6v12" stroke-width="2.4"/>',
  shuffle: '<path d="M3 6h3c4.5 0 6.5 12 11 12h4m-4-3 4 3-4 3M3 18h3c1.2 0 2.2-.9 3-2m5-8c.8-1.2 1.8-2 3-2h4m-4-3 4 3-4 3"/>',
  repeat: '<path d="m17 2 4 4-4 4M3 11V9a3 3 0 0 1 3-3h15M7 22l-4-4 4-4m14-1v2a3 3 0 0 1-3 3H3"/>',
  repeatOne: '<path d="m17 2 4 4-4 4M3 11V9a3 3 0 0 1 3-3h15M7 22l-4-4 4-4m14-1v2a3 3 0 0 1-3 3H3m7-7 2-1v5"/>',
  repeatOff: '<path d="m17 2 4 4-4 4m-7-4h11M3 11V9a3 3 0 0 1 1-2M7 22l-4-4 4-4m8 4H3m18-5v2a3 3 0 0 1-1 2M3 3l18 18"/>',
  volume: '<path d="M3 9h4l5-4v14l-5-4H3Zm13 0a4 4 0 0 1 0 6m3-9a8 8 0 0 1 0 12"/>',
  mute: '<path d="M3 9h4l5-4v14l-5-4H3Zm13 0 5 6m0-6-5 6"/>',
  spotify: '<circle cx="12" cy="12" r="9"/><path d="M7 9.3c3.4-.9 7.2-.3 10 1.4m-9.3 1.6c2.8-.6 5.8-.1 8 1.2m-7.1 1.8c2-.5 4.5-.1 6 .8"/>',
  disc: '<circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="5.5"/><path d="m11 9.5 4 2.5-4 2.5Z" fill="currentColor" stroke="none"/>',
  video: '<rect x="2" y="5" width="20" height="14" rx="4"/><path d="m10 9 6 3-6 3Z" fill="currentColor" stroke="none"/>',
  mediaPlayer: '<rect x="3" y="3" width="18" height="18" rx="6"/><path d="m10 8 6 4-6 4Z"/>',
  music: '<path d="M9 17V6l11-2v11M9 9l11-2"/><ellipse cx="6.5" cy="17" rx="2.5" ry="2"/><ellipse cx="17.5" cy="15" rx="2.5" ry="2"/>',
  wave: '<path d="M3 12h3l3-7 4 14 3-8h5"/>',
  chat: '<path d="M4 5h16v11H9l-5 4Z"/><path d="M8 10h8m-8 3h5"/>',
  globe: '<circle cx="12" cy="12" r="8"/><ellipse cx="12" cy="12" rx="3.7" ry="8"/><path d="M4 12h16"/>',
  game: '<path d="M8 7h8a5 5 0 0 1 4.6 4l.8 4a2 2 0 0 1-3.4 1.7l-2-2H8l-2 2a2 2 0 0 1-3.4-1.7l.8-4A5 5 0 0 1 8 7Z"/><path d="M6 11h4m-2-2v4m7-1h.1m2-2h.1"/>',
  eye: '<path d="M2 12s4-7 10-7 10 7 10 7-4 7-10 7S2 12 2 12Z"/><circle cx="12" cy="12" r="2.7"/>',
  wind: '<path d="M3 8h13a2 2 0 1 0-2-2M2 12h17a2 2 0 1 1-2 2M5 16h8a2 2 0 1 1-2 2"/>',
  water: '<path d="M12 3c2 4 6 7.5 6 11a6 6 0 1 1-12 0c0-3.5 4-7 6-11Z"/>',
  check: '<path d="m5 12 4 4L19 6"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  wifi: '<path d="M3 9a14 14 0 0 1 18 0M6 12a9 9 0 0 1 12 0m-9 3a4 4 0 0 1 6 0"/><circle cx="12" cy="18.5" r=".8" fill="currentColor"/>',
  offline: '<path d="M3 9a14 14 0 0 1 6-3m5-.3A14 14 0 0 1 21 9M6 12a9 9 0 0 1 6-2m5 1 1 1m-9 3a4 4 0 0 1 5-.6M3 3l18 18"/><circle cx="12" cy="18.5" r=".8" fill="currentColor"/>',
  ethernet: '<rect x="3" y="5" width="18" height="12" rx="2"/><path d="M8 17v-4h8v4m-6-8v1m4-1v1"/>',
  cellular: '<path d="M5 19v-3m4 3v-6m4 6v-9m4 9V7m4 12V4"/>',
  note: '<path d="M5 3h14v13l-5 5H5zM14 21v-5h5M8 8h8m-8 4h8"/>',
  clipboard: '<rect x="8" y="2" width="8" height="5" rx="1.5"/><path d="M8 5H5v16h14V5h-3M8 12h8m-8 4h5"/>',
  sticky: '<rect x="3" y="5" width="18" height="14" rx="2"/><path d="M3 9h18m-14 4h6m-6 3h4"/>',
  pushpin: '<path d="m9 3 9 3-2 2-1 5 2 4-11-4 4-2 1-5zM11 15l-3 6"/>',
  trash: '<path d="M4 6h16M9 6V3h6v3M6 6l1 15h10l1-15M10 10v7m4-7v7"/>',
  bell: '<path d="M18 9a6 6 0 1 0-12 0c0 6-2 6-2 8h16c0-2-2-2-2-8m-8 11a2 2 0 0 0 4 0"/>',
  timer: '<circle cx="12" cy="13" r="8"/><path d="M12 9v4l2 1M9 2h6m2.5 4.5L19 5"/>',
  file: '<path d="M6 3h8l4 4v14H6Zm8 0v5h4M9 13h6m-6 4h6"/>',
  folder: '<path d="M3 7a2 2 0 0 1 2-2h5l2 2h7a2 2 0 0 1 2 2v9a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1Z"/>',
  inbox: '<path d="m3 13 3-8h12l3 8v6H3Zm0 0h6l1 2h4l1-2h6"/>',
  bolt: '<path d="m13 2-8 12h6l-1 8 9-12h-6Z"/>',
  unplug: '<path d="M8 3v5m8-5v5M6 8h12v3a6 6 0 0 1-12 0Zm6 9v4"/>',
  remove: '<path d="m6 6 12 12M18 6 6 18"/>',
  // [Diubah oleh Gemini - 2026-12-01] Ikon pencarian cepat (Ctrl+K) untuk navigasi detail V18.
  search: '<circle cx="11" cy="11" r="7"/><path d="m20 20-3.8-3.8"/>',
} as const;

export type Glyph = keyof typeof glyphs;

export function icon(name: Glyph, size = 16): string {
  return `<svg aria-hidden="true" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.55" stroke-linecap="round" stroke-linejoin="round">${glyphs[name]}</svg>`;
}

export function weatherIcon(code: number, day: boolean, size = 15): string {
  let name: Glyph;
  if (code === 0) name = day ? "sun" : "moon";
  else if (code <= 2) name = day ? "partly" : "moonCloud";
  else if (code === 3) name = "cloud";
  else if (code <= 48) name = "fog";
  else if ([71, 73, 75, 77, 85, 86].includes(code)) name = "snow";
  else if (code < 95) name = "rain";
  else name = "storm";
  return icon(name, size);
}

export function batteryIcon(percent: number | null, charging = false): string {
  const width = percent === null ? 0 : Math.min(14, Math.max(0, percent * .14));
  return `<svg class="battery-icon" aria-hidden="true" width="23" height="13" viewBox="0 0 24 14">
    <rect x=".8" y="2" width="19" height="10" rx="2.5" fill="none" stroke="currentColor" stroke-opacity=".72"/>
    <path d="M21.5 5v4" stroke="currentColor" stroke-linecap="round"/>
    <rect x="3.3" y="4.4" width="${width}" height="5.2" rx="1.1" fill="currentColor"/>${charging ? '<path d="m11 1-4 7h3l-1 5 5-7h-3z" fill="#fff" stroke="#24624f" stroke-width=".65"/>' : ""}</svg>`;
}
