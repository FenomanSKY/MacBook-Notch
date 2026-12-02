import { t } from "./i18n";
import { solarCoordinates } from "./astronomy";

const rad = Math.PI / 180;
const minute = 60_000;
export const day = 86_400_000;
const sin = (x: number) => Math.sin(x * rad);
const cos = (x: number) => Math.cos(x * rad);
const wrap = (x: number) => ((x + 180) % 360 + 360) % 360 - 180;
const names = ["fajr", "dhuhr", "asr", "maghrib", "isha"] as const;
export type Prayer = { name: string; time: number | null };

export function prayerTimes(date: number, lat: number, lon: number, elevationM = 0): Prayer[] {
  const midnight = Math.floor(date / day) * day;
  const meanNoon = midnight + (720 - 4 * lon) * minute;
  const dip = Math.acos(6_371_000 / (6_371_000 + Math.max(0, elevationM))) / rad;

  // Kemenag, 99 Tanya Jawab Masalah Hisab Rukyat, §§27–28.
  // https://simbi.kemenag.go.id/eliterasi/storage/perpustakaan/slims/repository/a5f2ab57a51eee8abdc3f1466819dbfe.pdf
  return names.map((name, i) => {
    let time = meanNoon + [-7, 0, 3, 6, 7][i] * 60 * minute;
    for (let pass = 0; pass < 3; pass++) {
      const { meanLongitude, ascension, declination } = solarCoordinates(time);
      const noon = meanNoon - 4 * wrap(meanLongitude - ascension) * minute;
      const asrAltitude = Math.atan(1 / (1 + Math.tan(Math.abs(lat - declination) * rad))) / rad;
      const altitude = [-20, 0, asrAltitude, -1 - dip, -18][i];
      const ratio = (sin(altitude) - sin(lat) * sin(declination)) / (cos(lat) * cos(declination));
      if (i !== 1 && Math.abs(ratio) > 1) return { get name() { return t(name); }, time: null };
      time = i === 1 ? noon : noon + (i === 0 ? -1 : 1) * Math.acos(ratio) / rad * 4 * minute;
    }
    return { get name() { return t(name); }, time: Math.ceil(time / minute) * minute + 2 * minute };
  });
}
