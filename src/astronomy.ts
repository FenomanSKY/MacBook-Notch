import { t } from "./i18n";
// Model ringkas Matahari dan Bulan menggunakan elemen ekliptika J2000.
const DEG = Math.PI / 180;
const DAY = 86_400_000;
export const HOUR = DAY / 24;
export type Point = [east: number, up: number, south: number];

const sin = (degrees: number) => Math.sin(degrees * DEG);
const cos = (degrees: number) => Math.cos(degrees * DEG);
const unit = ([x, y, z]: Point): Point => {
  const magnitude = Math.hypot(x, y, z);
  return [x / magnitude, y / magnitude, z / magnitude];
};
export const dot = (a: Point, b: Point): number => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];

function localDirection(lon: number, lat: number, range: number, sidereal: number, observerLat: number): Point {
  const obliquity = 23.43928;
  const x = cos(lon) * cos(lat);
  const y = sin(lon) * cos(lat);
  const z = sin(lat);
  const equatorY = y * cos(obliquity) - z * sin(obliquity);
  const polar = y * sin(obliquity) + z * cos(obliquity);
  const meridian = x * cos(sidereal) + equatorY * sin(sidereal);
  const east = equatorY * cos(sidereal) - x * sin(sidereal);
  const sinLat = sin(observerLat);
  const cosLat = cos(observerLat);
  // Koreksi paralaks pengamat dengan pendekatan radius bumi 6.371 km.
  return unit([east, meridian * cosLat + polar * sinLat - 6371 / range, meridian * sinLat - polar * cosLat]);
}

function solarOrbit(time: number) {
  const days = (time - Date.UTC(2000, 0, 1, 12)) / DAY;
  const anomaly = (357.52911 + .98560028 * days) % 360;
  const meanLongitude = (280.46646 + .98564736 * days) % 360;
  const longitude = meanLongitude + 1.914602 * sin(anomaly)
    + .019993 * sin(2 * anomaly) + .000289 * sin(3 * anomaly);
  return { days, anomaly, meanLongitude, longitude };
}

export function solarCoordinates(time: number) {
  const { meanLongitude, longitude } = solarOrbit(time);
  return {
    meanLongitude, ascension: Math.atan2(sin(longitude) * cos(23.43928), cos(longitude)) / DEG,
    declination: Math.asin(sin(longitude) * sin(23.43928)) / DEG,
  };
}

export function celestial(time: number, latitude: number, longitude: number) {
  const { days, longitude: solarLongitude, anomaly: solarAnomaly } = solarOrbit(time);
  const sidereal = (280.46061837 + 360.98564736629 * days + longitude) % 360;
  const meanMoon = 218.3164477 + 13.17639648 * days;
  const anomaly = 134.9633964 + 13.06499295 * days;
  const elongation = 297.8501921 + 12.19074912 * days;
  const latitudeArg = 93.272095 + 13.22935024 * days;
  const lunarLongitude = meanMoon + 6.289 * sin(anomaly) + 1.274 * sin(2 * elongation - anomaly)
    + .658 * sin(2 * elongation) + .214 * sin(2 * anomaly) - .186 * sin(solarAnomaly) - .114 * sin(2 * latitudeArg);
  const lunarLatitude = 5.128 * sin(latitudeArg) + .28 * sin(anomaly + latitudeArg)
    + .277 * sin(anomaly - latitudeArg) + .173 * sin(2 * elongation - latitudeArg);
  const lunarDistance = 385001 - 20905 * cos(anomaly) - 3699 * cos(2 * elongation - anomaly) - 2956 * cos(2 * elongation);

  const sun = localDirection(solarLongitude, 0, 149_597_870, sidereal, latitude);
  const moon = localDirection(lunarLongitude, lunarLatitude, lunarDistance, sidereal, latitude);
  const phase = (((lunarLongitude - solarLongitude) % 360) + 360) % 360 / 360;
  const elongationCos = cos(lunarLatitude) * cos(lunarLongitude - solarLongitude);
  const illuminated = (1 - elongationCos) / 2;
  return { sun, moon, phase, illuminated };
}

const phases = ["new_moon", "waxing_crescent", "first_quarter", "waxing_gibbous", "full_moon", "waning_gibbous", "last_quarter", "waning_crescent"] as const;
export const phaseName = (phase: number): string => t(phases[Math.round(phase * 8) % phases.length]);
