import assert from "node:assert/strict";
import { launch, serveDist } from "./lib/launch.mjs";

function luminance(rgb) {
  return rgb.slice(0, 3).reduce((sum, value, i) => {
    const channel = value / 255;
    const linear = channel <= .04045 ? channel / 12.92 : ((channel + .055) / 1.055) ** 2.4;
    return sum + linear * [.2126, .7152, .0722][i];
  }, 0);
}
function contrast([ink, fill]) {
  const [low, high] = [luminance(ink), luminance(fill)].sort((a, b) => a - b);
  return (high + .05) / (low + .05);
}

const browser = await launch();
const failures = [];
try {
  for (const palette of ["solid", "glass", "classic", "mono"]) {
    for (const theme of ["dark", "light"]) {
      const page = await browser.newPage({ viewport: { width: 760, height: 460 }, reducedMotion: "reduce" });
      await serveDist(page);
      await page.addInitScript(({ theme, palette }) => {
        localStorage.setItem("glass-island:opening-tip", "seen");
        localStorage.setItem("glass-island:mock-settings", JSON.stringify({ appearance: { theme, palette } }));
      }, { theme, palette });
      await page.goto("http://gi.test/?scenario=detail-music&theme=" + theme);
      assert.equal(await page.locator("#island").getAttribute("data-palette"), palette);
      const active = page.locator("#tab-music");
      const other = page.locator("#tab-home");
      await active.waitFor();
      const check = async (label, button, focus = false) => {
        const colors = await button.evaluate((node, focus) => {
          const canvas = document.createElement("canvas");
          canvas.width = canvas.height = 1;
          const ctx = canvas.getContext("2d");
          const pixel = (...layers) => {
            ctx.clearRect(0, 0, 1, 1);
            for (const color of layers) {
              ctx.fillStyle = color;
              ctx.fillRect(0, 0, 1, 1);
            }
            return [...ctx.getImageData(0, 0, 1, 1).data];
          };
          const fill = element => {
            const island = element.closest("#island");
            const layers = [];
            for (let layer = element; layer !== island; layer = layer.parentElement) layers.unshift(getComputedStyle(layer).backgroundColor);
            return pixel(getComputedStyle(island.querySelector(".body-glass")).fill, ...layers);
          };
          const stroke = getComputedStyle(node.querySelector("svg path, svg circle, svg rect, svg polyline, svg line")).stroke;
          const title = node.closest(".panel-header").querySelector("[data-tab-title]");
          const samples = { icon: [pixel(stroke), fill(node)], text: [pixel(getComputedStyle(title).color), fill(title)] };
          if (focus) {
            const style = getComputedStyle(node);
            if (!node.matches(":focus-visible") || style.outlineStyle === "none" || parseFloat(style.outlineWidth) < 2)
              throw new Error("Missing keyboard focus outline");
            samples.ring = [pixel(style.outlineColor), fill(node)];
          }
          return samples;
        }, focus);
        const name = [palette, theme, label].join("/");
        const scores = Object.entries(colors).map(([part, sample]) => [part, contrast(sample)]);
        console.log(name, scores.map(([part, value]) => part + "=" + value.toFixed(2)).join(" "));
        for (const [part, value] of scores) if (value < 4.5) failures.push(name + " " + part + ": " + value.toFixed(2));
      };
      await check("active", active);
      await active.hover();
      await check("active-hover", active);
      await other.hover();
      await check("hover", other);
      await page.mouse.move(0, 450);
      await page.keyboard.press("Tab");
      await active.focus();
      await check("active-focus", active, true);
      await other.focus();
      await check("focus", other, true);
      await page.close();
    }
  }
  assert.deepEqual(failures, []);
} finally {
  await browser.close();
}
