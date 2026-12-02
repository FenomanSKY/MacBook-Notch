// node qa/ui-v7/alert-focus.mjs <distDir>
// [Claude 2026-11-30] Judul kartu alert diberi fokus lewat skrip (untuk pembaca layar). Tanpa klik sebelumnya,
// Chromium menggambar outline :focus-visible berupa kotak hitam di sekitar judul. Judul tetap harus terfokus,
// tetapi tanpa outline. Tombol tetap wajib punya outline fokus.
import { launch, serveDist } from "../lib/launch.mjs";
import assert from "node:assert/strict";
const [dist = "dist"] = process.argv.slice(2);
const browser = await launch();
const page = await browser.newPage({ viewport: { width: 760, height: 460 } });
await serveDist(page, dist);
await page.goto("http://gi.test/?scenario=idle&diagnostics");
await page.waitForTimeout(900);
await page.evaluate(() => window.dispatchEvent(new CustomEvent("glass-island:mock-guard-alert",
  { detail: { kind: "site", app: "chrome.exe", match: "e*****e.com", at: Date.now() } })));
const title = page.locator("#guard-support-title");
await title.waitFor();
await page.waitForTimeout(400);
const state = await title.evaluate(el => ({
  focused: document.activeElement === el,
  outline: getComputedStyle(el).outlineStyle,
  width: getComputedStyle(el).outlineWidth,
}));
console.log(JSON.stringify(state));
assert.equal(state.focused, true, "judul alert harus menerima fokus (pembaca layar)");
assert.ok(state.outline === "none" || state.width === "0px", "judul alert tidak boleh bergaris fokus: " + state.outline + " " + state.width);
await page.keyboard.press("Tab");
const button = await page.evaluate(() => {
  const el = document.activeElement;
  return { tag: el?.tagName, outline: el ? getComputedStyle(el).outlineStyle : "" };
});
assert.equal(button.tag, "BUTTON", "Tab dari judul harus ke tombol");
assert.notEqual(button.outline, "none", "tombol tetap wajib punya outline fokus");
console.log("LULUS");
await browser.close();
