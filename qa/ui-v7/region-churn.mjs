// node qa/ui-v7/region-churn.mjs <distDir>
// [Claude 2026-11-30] Bug user: tarik garis dan pindah menu terasa lag/macet. Ukuran di app asli: setiap frame animasi
// mengirim island_shape -> SetWindowRgn (rata 6,7 ms, maks 53 ms di thread utama; 188x untuk 9 pindah tab), sehingga
// region jendela tertinggal dari animasi. Aturan baru: selama animasi/tarik, region dikirim sekali seluas bentuk
// terbesar (amplop), lalu sekali bentuk pas di akhir. Test ini menghitung island_shape per transisi di mock.
import { launch, serveDist } from "../lib/launch.mjs";
import assert from "node:assert/strict";
const [dist = "dist"] = process.argv.slice(2);
const browser = await launch();
const page = await browser.newPage({ viewport: { width: 760, height: 460 } });
await serveDist(page, dist);
const shapes = [];
// [Diubah oleh Gemini - 2026-12-01] Abaikan pesan console in-flight yang execution context-nya hancur tepat saat page.reload().
page.on("console", async msg => {
  if (msg.type() !== "debug" || !msg.text().startsWith("island_shape")) return;
  const val = await msg.args()[1]?.jsonValue().catch(() => null);
  if (val) shapes.push(val);
});
const view = () => page.evaluate(() => document.querySelector("#island").dataset.view);
const settle = async () => { let n = -1; while (n !== shapes.length) { n = shapes.length; await page.waitForTimeout(450); } };
const covers = (outer, inner) => outer.x <= inner.x + .5 && outer.x + outer.w >= inner.x + inner.w - .5 && outer.h >= inner.h - .5;
const report = {};
for (const position of ["top-center", "left-center", "corner-top-right"]) {
  await page.goto("http://gi.test/?scenario=idle&diagnostics");
  await page.evaluate(position => localStorage.setItem("glass-island:mock-settings", JSON.stringify({ appearance: { position } })), position);
  await page.reload();
  await page.waitForTimeout(900);
  await page.mouse.move(380, 440); await settle();
  assert.equal(await view(), "idle", position);
  // 1) Tarik garis ke dalam pelan-pelan sampai detail.
  const idle = shapes.at(-1);
  const start = position === "left-center" ? [2, 230] : position === "corner-top-right" ? [760 - 59, 59] : [idle.x + idle.w / 2, 3];
  const dir = position === "left-center" ? [1, 0] : position === "corner-top-right" ? [-.7071, .7071] : [0, 1];
  shapes.length = 0;
  await page.mouse.move(start[0], start[1]); await page.waitForTimeout(150);
  const hoverShapes = shapes.length; // menyentuh garis boleh membuka hover dulu
  await settle();
  const before = shapes.length;
  await page.mouse.down();
  for (let d = 4; d <= 200; d += 4) { await page.mouse.move(start[0] + dir[0] * d, start[1] + dir[1] * d); await page.waitForTimeout(16); }
  const duringPull = shapes.length - before;
  await page.mouse.up(); await settle();
  const pullTotal = shapes.length - before;
  // 2) Buka detail (klik mangkuk bila tarikan berhenti di hover), lalu pindah tab beberapa kali.
  if (await view() !== "detail") {
    await page.evaluate(() => document.querySelector("#island .bowl")?.click());
    await settle();
  }
  assert.equal(await view(), "detail", position + ": detail tidak terbuka");
  const tabs = await page.$$(".detail-tabs button");
  const perTab = [];
  for (const tab of tabs.slice(0, 5)) {
    const n = shapes.length;
    await tab.click({ force: true }).catch(() => {});
    await settle();
    perTab.push(shapes.length - n);
  }
  report[position] = { hoverShapes, duringPull, pullTotal, finalView: await view(), tabs: tabs.length, perTab };
  // Jumlah region tidak boleh ikut banyaknya gerakan kursor (50 langkah): paling banyak satu per transisi bentuk.
  assert.ok(duringPull <= 4, `${position}: tarik mengirim ${duringPull} region (maks 4)`);
  assert.ok(!shapes.some(s => s.bowl && s.h <= 8), `${position}: garis idle dikirim sebagai mangkuk`);
  assert.ok(pullTotal <= 6, `${position}: tarik + lepas mengirim ${pullTotal} region (maks 6)`);
  assert.ok(perTab.length >= 4, position + ": tab detail tidak ditemukan");
  for (const n of perTab) assert.ok(n <= 3, `${position}: pindah tab mengirim ${n} region (maks 3)`);
  // Region terakhir harus pas dengan bentuk akhir (bukan amplop yang tertinggal).
  const final = shapes.at(-1);
  const box = await page.evaluate(() => { const r = document.querySelector("#island").getBoundingClientRect(); return { x: r.x, w: r.width, h: r.height }; });
  assert.ok(covers(final, box) && Math.abs(final.w - box.w) < 2 && Math.abs(final.h - box.h) < 2,
    `${position}: region akhir ${JSON.stringify(final)} tidak pas dengan pulau ${JSON.stringify(box)}`);
}

const positionEvents = [];
const targets = [
  "corner-top-left", "top-left", "top-center", "top-right", "corner-top-right",
  "left-center", "right-center", "corner-bottom-left", "corner-bottom-right",
];
await page.addInitScript(() => {
  if (!new URLSearchParams(location.search).has("snap")) return;
  localStorage.setItem("glass-island:mock-settings", JSON.stringify({
    appearance: { position: "top-center" }, behavior: { openMode: "both" },
    reminders: { prayerEnabled: false, eyeEnabled: false },
  }));
  window.v10PositionEvents = [];
  window.addEventListener("glass-island:mock-position-drag", event => window.v10PositionEvents.push(event.detail));
});
for (const target of targets) {
  await page.goto("http://gi.test/?scenario=hover&diagnostics&snap");
  await page.locator("[data-position-handle]").waitFor();
  await settle();
  const handle = await page.locator("[data-position-handle]").boundingBox();
  const x = handle.x + handle.width / 2;
  const y = handle.y + handle.height / 2;
  assert.equal(await page.evaluate(([x, y]) => !!document.elementFromPoint(x, y)?.closest("[data-position-handle]"), [x, y]), true);
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + 9, y + 2);
  await page.locator(".position-snap:not([hidden])").waitFor();
  assert.equal(await page.locator("[data-snap-position]:visible").count(), 9);
  const box = await page.locator('[data-snap-position="' + target + '"]').boundingBox();
  const before = shapes.length;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2, { steps: 45 });
  assert.equal(shapes.length - before, 0, target + ": pengiriman region saat kursor bergerak");
  assert.equal(await page.locator("[data-snapped]").getAttribute("data-snap-position"), target);
  await page.mouse.up();
  await page.locator(".position-snap").waitFor({ state: "hidden" });
  await page.waitForFunction(target => document.querySelector("#island").dataset.position === target, target);
  const callbacks = await page.evaluate(() => window.v10PositionEvents);
  assert.deepEqual(callbacks, [true, false], target);
  const saved = await page.evaluate(() => JSON.parse(localStorage.getItem("glass-island:mock-settings")).appearance.position);
  assert.equal(saved, target);
  positionEvents.push({ target, envelope: 1, updatesDuringDrag: 0 });
}
report.positionDrag = positionEvents;

console.log(JSON.stringify(report));
console.log("LULUS");
await browser.close();
