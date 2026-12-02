// node pulltest.mjs <distDir>  — uji gesture tarik di Chromium headless (mock), bukan kursor sungguhan
import { launch, serveDist } from "../lib/launch.mjs";
import assert from "node:assert/strict";
const [dist = "dist"] = process.argv.slice(2);
const browser = await launch();
const page = await browser.newPage({ viewport: { width: 760, height: 460 } });
await serveDist(page, dist);
const errs = []; page.on("pageerror", e => errs.push(String(e)));
const viewOf = () => page.evaluate(() => document.querySelector("#island").dataset.view);
async function drag(x, y0, y1) { await page.mouse.move(x, y0); await page.mouse.down(); for (let i = 1; i <= 12; i++) { await page.mouse.move(x, y0 + (y1 - y0) * i / 12); await page.waitForTimeout(20); } await page.mouse.up(); await page.waitForTimeout(500); }
const results = {};
for (const music of [false, true]) {
  await page.goto("http://gi.test/?scenario=" + (music ? "idle-media" : "idle") + "&apps=4");
  await page.waitForTimeout(900);
  // pastikan mulai idle (mock bisa memulai hover); tarik dari garis jauh ke bawah (250 px)
  await page.mouse.move(380, 420); await page.waitForTimeout(400);
  const start = await viewOf();
  await drag(380, 3, 260);
  const afterLine = await viewOf();
  const disc = await page.locator(".vinyl-disc").count();
  await drag(380, 60, 140);
  const afterBowl = await viewOf();
  results[music ? "musik" : "biasa"] = { start, afterLine, disc, afterBowl };
}
console.log(JSON.stringify(results), errs.join(" | "));
assert.equal(results.biasa.afterLine, "hover"); assert.equal(results.biasa.afterBowl, "detail");
assert.equal(results.musik.afterLine, "hover"); assert.equal(results.musik.disc, 1); assert.equal(results.musik.afterBowl, "detail");
console.log("LULUS");
await browser.close();
