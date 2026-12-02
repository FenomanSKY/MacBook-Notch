// node qa/ui-v7/idle-hitbox.mjs <distDir>
// [Claude 2026-11-30] Bug user: garis idle menutupi tab browser di bawahnya (area klik 48 px fisik).
// Test ini memeriksa bentuk yang dikirim ke backend (island_shape) di mock: garis idle harus tipis tanpa padding,
// sedangkan hover tetap memakai padding bawaan (pad tidak diisi).
import { launch, serveDist } from "../lib/launch.mjs";
import assert from "node:assert/strict";
const [dist = "dist"] = process.argv.slice(2);
const browser = await launch();
const page = await browser.newPage({ viewport: { width: 760, height: 460 } });
await serveDist(page, dist);
const shapes = [];
// [Diubah oleh Gemini - 2026-12-01] Abaikan pesan console in-flight saat page.reload() agar tidak crash unhandled rejection di Node 26.
page.on("console", async msg => {
  if (msg.type() !== "debug" || !msg.text().startsWith("island_shape")) return;
  const val = await msg.args()[1]?.jsonValue().catch(() => null);
  if (val) shapes.push(val);
});
const last = () => shapes.at(-1);
const results = {};
for (const position of ["top-center", "top-left", "top-right"]) {
  shapes.length = 0;
  const context = page.context();
  await context.clearCookies();
  await page.goto("http://gi.test/?scenario=idle&diagnostics");
  await page.evaluate(position => localStorage.setItem("glass-island:mock-settings", JSON.stringify({ appearance: { position } })), position);
  await page.reload();
  await page.waitForTimeout(900);
  await page.mouse.move(380, 420); await page.waitForTimeout(500);
  assert.equal(await page.evaluate(() => document.querySelector("#island").dataset.view), "idle");
  const idle = last();
  // Kunjungi garis lalu buka hover, pastikan hover tetap memakai padding bawaan.
  await page.mouse.move(idle.x + idle.w / 2, 2);
  // Tunggu animasi membuka mangkuk selesai (bentuk terakhir stabil), bukan jeda tetap: di mesin sibuk 700 ms
  // kadang belum cukup dan test mengambil bentuk di tengah animasi.
  for (let waited = 0; waited < 3000 && !last()?.bowl; waited += 100) await page.waitForTimeout(100);
  const view = await page.evaluate(() => document.querySelector("#island").dataset.view);
  const hover = last();
  results[position] = { idle, view, hover };
  const anchored = position === "top-left" ? idle.x < 40 : position === "top-right" ? idle.x + idle.w > 720 : Math.abs(idle.x + idle.w / 2 - 380) < 2;
  assert.ok(anchored, position + ": garis tidak berada di sisi yang benar (x=" + idle.x + ")");
  assert.ok(idle.h <= 8, position + ": tinggi area klik garis idle " + idle.h + " > 8");
  assert.equal(idle.pad, 0, position + ": garis idle harus tanpa padding");
  assert.ok(idle.w <= 224, position + ": lebar area klik garis " + idle.w);
  assert.equal(view, "hover", position + ": menyentuh garis di y=2 harus membuka hover");
  assert.equal(hover.pad, undefined, position + ": hover tetap memakai padding bawaan");
  // [Claude 2026-11-30] Mangkuk hover yang diam dikirim sebagai elips (region mengikuti bentuk mangkuk).
  assert.equal(hover.bowl, true, position + ": hover diam harus dikirim sebagai mangkuk (bowl: true)");
  assert.equal(idle.bowl, undefined, position + ": garis idle bukan mangkuk");
}
console.log(JSON.stringify(results));
console.log("LULUS");
await browser.close();
