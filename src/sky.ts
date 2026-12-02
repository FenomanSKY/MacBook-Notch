import { t } from "./i18n";
import { celestial, dot, HOUR, phaseName, type Point } from "./astronomy";
import type { Weather } from "./contract";
import { clamp } from "./format";

const DAY = 24 * HOUR;
const modDay = (time: number) => (time % DAY + DAY) % DAY;
let fallback: { key: string; rise: number | null; set: number | null } | undefined;

function daylight(now: number, weather: Weather | null, lat: number, lon: number): number | null {
  let rise = weather?.sunrise;
  let set = weather?.sunset;
  if (rise == null || set == null || rise === set) {
    const noon = Math.floor((now + lon * DAY / 360) / DAY) * DAY + DAY / 2 - lon * DAY / 360;
    const key = `${noon}/${lat}/${lon}`;
    if (fallback?.key !== key) {
      const above = (time: number) => celestial(time, lat, lon).sun[1] >= -.0145;
      fallback = { key, rise: null, set: null };
      let wasAbove = above(noon - DAY / 2);
      for (let end = noon - DAY / 2 + HOUR; end <= noon + DAY / 2; end += HOUR) {
        const isAbove = above(end);
        if (isAbove === wasAbove) continue;
        let left = end - HOUR;
        let right = end;
        for (let i = 0; i < 10; i++) {
          const mid = (left + right) / 2;
          if (above(mid) === wasAbove) left = mid;
          else right = mid;
        }
        fallback[isAbove ? "rise" : "set"] = right;
        wasAbove = isAbove;
      }
    }
    ({ rise, set } = fallback);
  }
  if (rise == null || set == null) {
    return celestial(now, lat, lon).sun[1] >= -.0145 ? modDay(now + lon * DAY / 360) / DAY : null;
  }
  const passed = modDay(now - rise);
  const duration = modDay(set - rise);
  return passed <= duration ? passed / duration : null;
}

function moonAngle(sun: Point, moon: Point): number {
  const [east, up, south] = moon;
  const screenRight: Point = [-south, 0, east];
  const screenUp: Point = [-up * east, east ** 2 + south ** 2, -up * south];
  const horizontal = dot(sun, screenRight);
  const vertical = dot(sun, screenUp);
  return Math.atan2(-vertical, horizontal) * 180 / Math.PI;
}

const stars = [[21,29],[39,17],[53,30],[73,11],[94,24],[118,13],[140,22],[160,14],[168,31]];
const craters = [[-4,-4,3.2],[4,1,3],[-2,5,2.1],[3,-5,1.4],[-5,1,1.3],[5,5,.9]];

export function renderSky(now: number, weather: Weather | null, coordinates: { lat: number | null; lon: number | null }): string {
  const lat = weather?.lat ?? coordinates.lat ?? 0;
  const lon = weather?.lon ?? coordinates.lon ?? -new Date(now).getTimezoneOffset() / 4;
  const { sun, moon, phase, illuminated } = celestial(now, lat, lon);
  const day = daylight(now, weather, lat, lon);
  const night = day === null;
  const progress = day ?? clamp((1 - moon[0]) / 2, 0, 1);
  const x = 94 - 74 * Math.cos(Math.PI * progress);
  const y = 15 + 33 * Math.sin(Math.PI * progress);
  const edge = 8.5 * (1 - 2 * illuminated);
  const moonLight = `M0 -8.5 A8.5 8.5 0 0 1 0 8.5 A${Math.max(.001, Math.abs(edge))} 8.5 0 0 ${edge > 0 ? 0 : 1} 0 -8.5Z`;
  const caption = night ? t("moon_lit", { phase: phaseName(phase), value: Math.round(illuminated * 100) + "%" }) : t("todays_sun_path");
  return `<svg viewBox="0 0 188 70" class="sky-arc" role="img" aria-label="${caption}" data-night="${night}">
    <title>${caption}</title>
    <defs>
      <linearGradient id="sky-track"><stop stop-color="currentColor" stop-opacity=".19"/><stop offset=".5" stop-color="currentColor" stop-opacity=".85"/><stop offset="1" stop-color="currentColor" stop-opacity=".19"/></linearGradient>
      <radialGradient id="sun-face" cx=".34" cy=".25" r=".76"><stop stop-color="#fffdec"/><stop offset=".46" stop-color="#ffe5a0"/><stop offset="1" stop-color="#ec963e"/></radialGradient>
      <radialGradient id="moon-face" cx=".72" cy=".3" r=".81"><stop stop-color="#f5f7ff"/><stop offset=".69" stop-color="#d0d9ed"/><stop offset="1" stop-color="#8395b6"/></radialGradient>
      <radialGradient id="moon-crater"><stop stop-color="#52688c" stop-opacity=".63"/><stop offset="1" stop-color="#52688c" stop-opacity="0"/></radialGradient>
      <clipPath id="moon-phase"><path d="${moonLight}"/></clipPath>
    </defs>
    ${night ? `<g class="sky-stars" fill="#dceaff">${stars.map(([sx, sy], i) => `<circle cx="${sx}" cy="${sy}" r="${i % 3 ? .65 : 1}" opacity="${i % 3 ? .34 : .63}"/>`).join("")}</g>` : ""}
    <path d="M20 15A74 33 0 0 0 168 15" fill="none" stroke="url(#sky-track)" stroke-width="1.15"/>
    <path d="M20 15A74 9 0 0 0 168 15" fill="none" stroke="currentColor" stroke-opacity=".21" stroke-dasharray="1 3"/>
    <circle cx="20" cy="15" r="1.8" fill="currentColor"/><circle cx="168" cy="15" r="1.8" fill="currentColor"/>
    <g transform="translate(${x.toFixed(2)} ${y.toFixed(2)})">
      ${night ? `<circle r="12" fill="#a2b9ed" opacity=".09"/>
        <circle r="8.5" fill="#283752" stroke="#91a8d4" stroke-opacity=".32" stroke-width=".65"/>
        <g transform="rotate(${moonAngle(sun, moon).toFixed(1)})" clip-path="url(#moon-phase)">
          <circle r="8.6" fill="url(#moon-face)"/>
          ${craters.map(([cx, cy, r]) => `<circle cx="${cx}" cy="${cy}" r="${r}" fill="url(#moon-crater)"/>`).join("")}
        </g>` : `<circle r="8.2" fill="url(#sun-face)" stroke="#fff1bf" stroke-width=".6"/>`}
    </g>
  </svg>`;
}
