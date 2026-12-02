// Peluncur Chromium bersama untuk test UI headless (mock, tanpa kursor sungguhan).
// - GI_PLAYWRIGHT: modul/path playwright-core lain (bawaan: paket "playwright-core" dari devDependencies).
// - GI_CHROME: path chrome.exe tertentu (bawaan: browser milik Playwright, `npx playwright-core install chromium`).
import { readFile, readdir } from "node:fs/promises";
import { join } from "node:path";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);

export const inLanguage = (en, id) => process.env.GI_LANGUAGE === "en" ? en : id;

export async function launch() {
  const { chromium } = require(process.env.GI_PLAYWRIGHT || "playwright-core");
  return chromium.launch(process.env.GI_CHROME ? { executablePath: process.env.GI_CHROME } : {});
}

/** Layani hasil `npm run build` (folder dist) di http://gi.test/ untuk sebuah page Playwright. */
export async function serveDist(page, dist = "dist", { useEditionDefault = false } = {}) {
  await page.addInitScript(({ language, useEditionDefault }) => {
    window.__GI_QA_LANGUAGE__ = language;
    if (!useEditionDefault) window.__GI_QA_LAYOUT__ = "bowl";
  }, { language: process.env.GI_LANGUAGE || "id", useEditionDefault });
  const assets = new Map([["/", await readFile(join(dist, "index.html"), "utf8")]]);
  for (const name of ["note-overlay.html", "yt-mini.html", "voice-pill.html"]) {
    assets.set("/" + name, await readFile(join(dist, name), "utf8"));
  }
  for (const name of await readdir(join(dist, "assets"))) assets.set("/assets/" + name, await readFile(join(dist, "assets", name)));
  await page.route("**/*", route => {
    const url = new URL(route.request().url());
    const body = assets.get(url.pathname);
    if (url.hostname !== "gi.test") return route.abort();
    if (!body) return route.fulfill({ status: 204 });
    const contentType = url.pathname === "/" || url.pathname.endsWith(".html") ? "text/html" : url.pathname.endsWith(".css") ? "text/css" : "text/javascript";
    return route.fulfill({ body, contentType });
  });
}
