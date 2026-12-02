// node qa/ui-v7/settings-footer.mjs <distDir>
// [Claude 2026-11-30] Bug user: tombol "Simpan pengaturan" menimpa baris pengaturan (Skala pulau, Tema).
// Akar: `.settings-layout { align-items: start }` (v6) membuat `.settings-scroll` setinggi isinya, bukan setinggi
// barisnya, sehingga meluap di bawah footer. Untuk SETIAP kategori, di skala 1 dan 1,5:
// - area gulir tidak boleh melewati batas atas footer;
// - tidak ada kontrol yang terlihat (setelah dipotong area gulir) yang tumpang tindih dengan tombol Simpan;
// - bila isi lebih tinggi dari area, area harus benar-benar bisa digulir dan baris terakhir bisa dicapai.
import { launch, serveDist } from "../lib/launch.mjs";
import assert from "node:assert/strict";
const [dist = "dist"] = process.argv.slice(2);
const browser = await launch();
const page = await browser.newPage({ viewport: { width: 760, height: 460 } });
await serveDist(page, dist);
const failures = [];
let checked = 0;
for (const scale of [1, 1.5]) {
  await page.goto("http://gi.test/?scenario=settings");
  await page.evaluate(scale => localStorage.setItem("glass-island:mock-settings", JSON.stringify({ appearance: { scale } })), scale);
  await page.reload();
  await page.waitForTimeout(1200);
  const names = await page.locator(".settings-nav button").allInnerTexts();
  for (const name of names) {
    await page.locator(".settings-nav button", { hasText: name.trim() }).first().click();
    await page.waitForTimeout(250);
    const check = () => page.evaluate(() => {
      const scroll = document.querySelector(".settings-scroll").getBoundingClientRect();
      const footer = document.querySelector(".settings-footer").getBoundingClientRect();
      const save = document.querySelector(".save-button").getBoundingClientRect();
      const controls = [...document.querySelectorAll(".settings-section:not([hidden]) :is(.setting-row, input, select, button, textarea)")]
        .filter(e => e.getClientRects().length && getComputedStyle(e).visibility !== "hidden");
      const overlaps = controls.map(e => {
        const b = e.getBoundingClientRect();
        const top = Math.max(b.top, scroll.top), bottom = Math.min(b.bottom, scroll.bottom);
        return bottom - top > 1 && bottom > save.top + 1 && top < save.bottom - 1 && b.right > save.left && b.left < save.right
          ? (e.querySelector?.("strong")?.textContent || e.getAttribute("aria-label") || e.tagName) : null;
      }).filter(Boolean);
      const el = document.querySelector(".settings-scroll");
      return { scrollBottom: Math.round(scroll.bottom), footerTop: Math.round(footer.top), overlaps,
        overflow: el.scrollHeight - el.clientHeight, canScroll: getComputedStyle(el).overflowY };
    });
    const r = await check();
    checked++;
    const tag = `skala ${scale} · ${name.trim()}`;
    if (r.scrollBottom > r.footerTop + 1) failures.push(`${tag}: area gulir (${r.scrollBottom}) melewati footer (${r.footerTop})`);
    if (r.overlaps.length) failures.push(`${tag}: Simpan menimpa ${r.overlaps.join(", ")}`);
    if (r.overflow > 1) {
      await page.locator(".settings-scroll").evaluate(e => { e.scrollTop = e.scrollHeight; });
      await page.waitForTimeout(100);
      const end = await page.evaluate(() => {
        const el = document.querySelector(".settings-scroll"); const box = el.getBoundingClientRect();
        // Kontrol terakhir (input/select/tombol) di kategori harus bisa dicapai setelah digulir ke dasar.
        const controls = [...el.querySelectorAll(".settings-section:not([hidden]) :is(input, select, button, textarea)")].filter(e => e.getClientRects().length);
        const last = controls.at(-1)?.getBoundingClientRect();
        return { scrolled: el.scrollTop, lastVisible: !last || (last.bottom <= box.bottom + 1 && last.top >= box.top - 1) };
      });
      if (!end.scrolled) failures.push(`${tag}: isi meluap ${r.overflow}px tetapi tidak bisa digulir`);
      if (!end.lastVisible) failures.push(`${tag}: kontrol terakhir tidak tercapai setelah digulir`);
      const after = await check();
      if (after.overlaps.length) failures.push(`${tag} (setelah gulir): Simpan menimpa ${after.overlaps.join(", ")}`);
    }
  }
}
console.log(`${checked} kategori diperiksa`);
assert.deepEqual(failures, [], failures.join("\n"));
console.log("LULUS");
await browser.close();
