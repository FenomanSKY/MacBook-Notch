// node qa/ui-v7/notes-long-body.mjs <distDir>
// [Claude 2026-12-01] Bug user: catatan panjang tidak terlihat dan tidak bisa digulir. Akar: `.note-body-input`
// tinggi tetap 53 px + `overflow: hidden` (v6.css), jadi teks di bawah baris kedua tidak tercapai.
// Harapan, di skala 1 dan 1,5:
// - kotak isi tumbuh mengikuti teks dan panel ikut memanjang sampai batas tinggi panel;
// - bila teks lebih panjang dari ruang itu, kotak isi bisa digulir sampai baris terakhir;
// - panel tidak terpotong: daftar tugas dan baris status tetap di dalam panel.
import { launch, serveDist } from "../lib/launch.mjs";
import assert from "node:assert/strict";
const [dist = "dist"] = process.argv.slice(2);
const browser = await launch();
const page = await browser.newPage({ viewport: { width: 760, height: 460 } });
await serveDist(page, dist);
const failures = [];
const lines = Array.from({ length: 30 }, (_, i) => `${i + 1}. Baris catatan panjang nomor ${i + 1}`).join("\n");
for (const scale of [1, 1.5]) {
  await page.goto("http://gi.test/?scenario=notes-image");
  await page.evaluate(scale => localStorage.setItem("glass-island:mock-settings", JSON.stringify({
    appearance: { scale, position: "top-center" }, notes: { enabled: true } })), scale);
  await page.reload();
  await page.locator(".panel-header [data-panel-tab=notes]").click();
  const body = page.locator(".note-body-input");
  await body.waitFor();
  const toolsClip = await page.evaluate(() => {
    const tools = document.querySelector(".note-tools").getBoundingClientRect();
    return [...document.querySelectorAll(".note-tools button")].filter(b => {
      const r = b.getBoundingClientRect(); return r.left < tools.left - .5 || r.right > tools.right + .5; }).length;
  });
  if (toolsClip) failures.push(`skala ${scale}: ${toolsClip} tombol baris alat terpotong`);
  const before = await page.evaluate(() => ({
    panel: document.querySelector(".panel").getBoundingClientRect().height,
    body: document.querySelector(".note-body-input").clientHeight,
  }));
  await body.fill("");
  await body.pressSequentially("Satu\nDua\nTiga\nEmpat\nLima\nEnam", { delay: 0 });
  await page.waitForTimeout(500);
  const grown = await page.evaluate(() => ({
    panel: document.querySelector(".panel").getBoundingClientRect().height,
    body: document.querySelector(".note-body-input").clientHeight,
    content: document.querySelector(".note-body-input").scrollHeight,
  }));
  const maxPanel = await page.evaluate(() => parseFloat(getComputedStyle(document.querySelector(".panel")).maxHeight));
  // Tumbuh: kotak isi membesar, atau panel sudah memanjang sampai batasnya.
  if (grown.body <= before.body && grown.panel < maxPanel - 1) failures.push(`skala ${scale}: kotak isi/panel tidak tumbuh (${before.body} -> ${grown.body}, panel ${grown.panel}/${maxPanel})`);
  await body.fill(lines);
  await body.press("End");
  await page.waitForTimeout(500);
  const long = await page.evaluate(() => {
    const area = document.querySelector(".note-body-input");
    const panel = document.querySelector(".panel").getBoundingClientRect();
    const max = parseFloat(getComputedStyle(document.querySelector(".panel")).maxHeight);
    area.scrollTop = area.scrollHeight;
    const outside = [...document.querySelectorAll(".note-task-add, .notes-panel > :last-child")]
      .filter(e => e.getClientRects().length)
      .filter(e => { const r = e.getBoundingClientRect(); return r.bottom > panel.bottom + 1 || r.top < panel.top - 1; })
      .map(e => e.className);
    return { overflowY: getComputedStyle(area).overflowY, scrollTop: area.scrollTop, scrollHeight: area.scrollHeight,
      clientHeight: area.clientHeight, panel: panel.height, max, outside };
  });
  if (!["auto", "scroll"].includes(long.overflowY)) failures.push(`skala ${scale}: kotak isi tidak bisa digulir (overflow-y ${long.overflowY})`);
  if (long.scrollTop + long.clientHeight < long.scrollHeight - 2) failures.push(`skala ${scale}: baris terakhir tidak tercapai`);
  if (long.panel > long.max + 1) failures.push(`skala ${scale}: panel melewati batas ${long.max} (${long.panel})`);
  if (long.outside.length) failures.push(`skala ${scale}: terpotong ${long.outside.join(", ")}`);
  // Mode perbesar: daftar catatan dan tugas disembunyikan, kotak isi memakai hampir seluruh tinggi panel.
  await page.locator('[data-note-action="expand"]').click();
  await page.waitForTimeout(300);
  const expanded = await page.evaluate(() => {
    const area = document.querySelector(".note-body-input");
    const panel = document.querySelector(".panel").getBoundingClientRect();
    const r = area.getBoundingClientRect();
    return { ratio: r.height / panel.height, inside: r.bottom <= panel.bottom + 1,
      sidebar: !!document.querySelector(".notes-sidebar")?.getClientRects().length,
      tasks: !!document.querySelector(".note-task-area")?.getClientRects().length,
      pressed: document.querySelector('[data-note-action="expand"]').getAttribute("aria-pressed") };
  });
  if (expanded.ratio < .5 || !expanded.inside || expanded.sidebar || expanded.tasks || expanded.pressed !== "true")
    failures.push(`skala ${scale}: mode perbesar ${JSON.stringify(expanded)}`);
  await page.locator('[data-note-action="expand"]').click();
  await page.waitForTimeout(200);
  if (!await page.locator(".notes-sidebar").isVisible()) failures.push(`skala ${scale}: daftar catatan tidak kembali`);
}
await browser.close();
assert.deepEqual(failures, []);
console.log("LULUS catatan panjang: kotak isi tumbuh, sisa teks bisa digulir, mode perbesar");
