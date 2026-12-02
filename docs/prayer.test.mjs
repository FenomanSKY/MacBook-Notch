import assert from "node:assert/strict";
import { registerHooks } from "node:module";

registerHooks({ resolve(specifier, context, next) {
  return next(specifier === "./astronomy" ? "./astronomy.ts" : specifier, context);
} });
const { setLanguage } = await import("../src/i18n/index.ts");
setLanguage("id");
const { prayerTimes } = await import("../src/prayer.ts");

// Bimas Islam Kemenag, jadwal 29 November 2026 (WIB).
// Salinan Jakarta: https://jadwal-sholat.tirto.id/kota-jakarta/2026-11
// Salinan Bandung: https://www.detik.com/jabar/berita/d-8773762/jadwal-sholat-di-bandung-minggu-29-november-2026
// Bandung memakai ketinggian markaz. Lihat https://persis.or.id/news/read/mengapa-waktu-magrib-dan-subuh-berbeda-beda
const cases = [
  { city: "Jakarta", lat: -6.2, lon: 106.8, elevation: 8, expected: ["04:06", "11:44", "15:09", "17:58", "19:12"] },
  { city: "Bandung", lat: -6.92, lon: 107.61, elevation: 750, expected: ["04:01", "11:41", "15:05", "18:00", "19:10"] },
];
const date = Date.UTC(2026, 10, 29);
for (const { city, lat, lon, elevation, expected } of cases) {
  const result = prayerTimes(date, lat, lon, elevation);
  assert.deepEqual(result.map(item => item.name), ["Subuh", "Zuhur", "Asar", "Magrib", "Isya"]);
  for (const [i, { name, time }] of result.entries()) {
    assert.ok(time !== null);
    const reference = Date.parse("2026-11-29T" + expected[i] + ":00+07:00");
    const actual = new Date(time + 7 * 3600000).toISOString().slice(11, 16);
    assert.ok(Math.abs(time - reference) <= 120000, city + " " + name + " " + actual + " vs " + expected[i]);
  }
  console.log(city + ": 5 waktu dalam toleransi ±2 menit.");
}
assert.equal(prayerTimes(date, 89, 0)[0].time, null);
