// Jalankan dari root: node <folder-qa>/browser-v7.mjs [driver] [Chromium] [dist-v7] [dist-v6] [shots]
import assert from "node:assert/strict";
import { mkdir, mkdtemp, readFile, readdir, rm, writeFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { setTimeout as sleep } from "node:timers/promises";

const [driver = process.env.GI_PLAYWRIGHT || "playwright-core", executablePath = process.env.GI_CHROME || undefined, current = "dist", baseline = "", shots = join(dirname(fileURLToPath(import.meta.url)), "shots")] = process.argv.slice(2);
const { chromium } = createRequire(import.meta.url)(driver);
const origin = "http://glass-island.test";
const viewport = { width: 760, height: 460 };
const report = { viewport, checks: {}, density: {}, layouts: {}, pageErrors: [] };
const tabs = ["music", "device", "control", "weather", "tokens", "focus", "file", "notes", "settings", "streak"];
const settings = ["behavior", "appearance", "launcher", "media", "weather", "tokens", "network",
  "notifications", "bloom", "timer", "reminders", "notes", "shelf", "guard"];

await mkdir(join(shots, "density"), { recursive: true });
const profile = await mkdtemp(resolve(shots, ".chromium-"));
const assets = new Map();
for (const [version, dist] of [["v7", current], ["v6", baseline]]) {
  if (!dist) continue;
  assets.set(version + "/", (await readFile(join(dist, "index.html"), "utf8")).replace("<head>", '<head><link rel="icon" href="data:,">'));
  for (const name of await readdir(join(dist, "assets"))) {
    assets.set(version + "/assets/" + name, await readFile(join(dist, "assets", name)));
  }
}
let browser;
try {
  browser = await chromium.launchPersistentContext(profile, {
    executablePath, viewport, timezoneId: "Asia/Jakarta", timeout: 20_000,
    args: ["--disable-gpu", "--disable-crash-reporter", "--disable-background-networking", "--no-first-run"],
    env: { ...process.env, TEMP: profile, TMP: profile, LOCALAPPDATA: profile },
  });
  await browser.route("**/*", route => {
    const url = new URL(route.request().url());
    const version = url.hostname === "v6.glass-island.test" ? "v6" : url.origin === origin ? "v7" : null;
    if (!version) return route.abort();
    const body = assets.get(version + url.pathname);
    const contentType = url.pathname === "/" ? "text/html" : url.pathname.endsWith(".css") ? "text/css" : "text/javascript";
    return body ? route.fulfill({ body, contentType }) : route.fulfill({ status: 204 });
  });
  await browser.addInitScript(language => {
    window.__GI_QA_LANGUAGE__ = language;
    window.__GI_QA_LAYOUT__ = "bowl";
    window.qa = { depth: 0, width: 0, mutations: 0 };
    const debug = console.debug.bind(console);
    console.debug = (command, payload, ...rest) => {
      if (command === "island_shape") Object.assign(window.qa, { width: payload.w, depth: payload.h });
      debug(command, payload, ...rest);
    };
    document.addEventListener("DOMContentLoaded", () => new MutationObserver(records => {
      window.qa.mutations += records.length;
    }).observe(document.querySelector("#app"), { subtree: true, childList: true, attributes: true, characterData: true }));
  }, process.env.GI_LANGUAGE || "id");
  const page = browser.pages()[0];
  page.setDefaultTimeout(9000);
  page.on("pageerror", error => report.pageErrors.push(String(error)));
  page.on("console", message => { if (message.type() === "error") report.pageErrors.push(message.text() + " " + message.location().url); });
  const $ = selector => page.locator(selector);
  const click = selector => $(selector).click();
  const tab = key => click(`[data-panel-tab=${key}]`);
  const setting = key => click(`[data-tab=${key}]`);
  const action = key => click(`[data-guard-action=${key}]`);
  const fire = (name, detail) => page.evaluate(([name, detail]) => {
    window.dispatchEvent(new CustomEvent("glass-island:mock-" + name, { detail }));
  }, [name, detail]);
  async function scene(scenario, options = {}, theme = "dark", scale = 1, version = "v7") {
    await page.mouse.move(10, 450);
    await page.emulateMedia({ colorScheme: theme, reducedMotion: "reduce" });
    const params = new URLSearchParams({ scenario, diagnostics: "", wallpaper: theme, scale, ...options });
    await page.goto((version === "v6" ? "http://v6.glass-island.test" : origin) + "/?" + params, { waitUntil: "domcontentloaded" });
    await $("#island[data-view]").waitFor({ state: "attached" });
    if (await $("[data-dismiss-tip]").isVisible()) await click("[data-dismiss-tip]");
    await settle();
  }
  async function settle() {
    await page.evaluate(async () => {
      await document.fonts.ready;
      await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    });
  }
  async function shot(name) {
    await settle();
    await page.screenshot({ path: join(shots, name + ".png") });
  }
  async function check(name, task) {
    try { await task(); report.checks[name] = "Lulus"; }
    catch (e) { report.checks[name] = e.message; console.error(name, e.message); }
  }
  async function measure(name, verify = true) {
    await settle();
    const result = await page.evaluate(measurePanel);
    report.layouts[name] = result;
    if (verify) {
      assert.deepEqual(result.scrollable, [], name + " dapat digulir");
      assert.deepEqual(result.outside, [], name + " melampaui jendela");
      assert.deepEqual(result.clipped, [], name + " teks meluap");
      assert.deepEqual(result.contrast, [], name + " kontras di bawah 4,5");
      assert.deepEqual(result.smallControls, [], name + " target klik di bawah 24 px");
      assert.ok(result.height <= result.shapeHeight + 1 && result.width <= result.shapeWidth + 1, name + " di luar island_shape");
    }
    return result;
  }
  const sample = { apps: 4, tasks: 2, noteCount: 5 };
  for (const version of baseline ? ["v6", "v7"] : ["v7"]) {
    await scene("hover", sample, "dark", 1, version);
    for (const key of ["hover", ...tabs.filter(key => key !== "streak" || version === "v7")]) {
      if (key === "music") await scene("detail-music", sample, "dark", 1, version);
      else if (key !== "hover") await tab(key);
      if (key === "notes") await $(".note-row").first().waitFor();
      if (key === "streak") await $(".streak-plant").waitFor();
      const name = "density/" + key + "-" + version;
      const result = await measure(name, false);
      await shot(name);
      (report.density[key] ??= {})[version] = result;
    }
  }
  if (baseline) {
    const comparison = await browser.newPage({ viewport: { width: 1520, height: 460 } });
    for (const key of Object.keys(report.density)) {
      if (!report.density[key].v6) continue;
      const images = await Promise.all(["v6", "v7"].map(version => readFile(join(shots, `density/${key}-${version}.png`), "base64")));
      await comparison.setContent(`<body style="margin:0;display:flex">${images.map(image => `<img width="760" height="460" src="data:image/png;base64,${image}">`).join("")}</body>`);
      await comparison.screenshot({ path: join(shots, `density/${key}-compare.png`) });
    }
    await comparison.close();
  }
  await check("Target luas dan ruang kosong", () => {
    const misses = [];
    for (const [key, { v7 }] of Object.entries(report.density)) {
      // [Claude 2026-11-30] Hover = mangkuk setengah lingkaran v6 yang diperkecil (keputusan user), bukan kotak 440x150;
      // ruang di tepi lengkung disengaja sehingga rasio kosong hover tidak dinilai.
      // v11 gives the artwork, icon rail, timer ring and Screen Time cards their own space.
      const [width, height] = key === "hover" ? [440, 290]
        : ["streak", "settings"].includes(key) ? [600, 415] : key === "focus" ? [560, 380] : [560, 340];
      const maxEmpty = key === "focus" ? .72 : .60;
      if (v7.width > width || v7.height > height || (key !== "hover" && v7.empty > maxEmpty)) misses.push([key, v7.width, v7.height, v7.empty]);
    }
    assert.deepEqual(misses, []);
  });
  for (const theme of ["dark", "light"]) for (const scale of [1, 1.5]) {
    const tag = theme + "-" + scale;
    await check("Alur Streak " + tag, async () => {
      await scene("detail-device", sample, theme, scale);
      await tab("streak");
      await $(".streak-plant").waitFor();
      assert.equal(await $(".guard-achievements li").count(), 15);
      assert.equal(await $(".guard-screentime").count(), 0);
      await shot("streak-" + tag);
      await page.getByRole("button", { name: "Lihat waktu layar" }).click();
      await $(".guard-hour-chart").waitFor();
      assert.equal(await $(".guard-time-lists li").count(), 6);
      assert.equal(await $(".guard-hour-chart i").count(), 24);
      assert.equal(await $(".guard-time-lists").getByText("example.com", { exact: true }).count(), 0);
      await action("screen-page");
      assert.equal(await $(".guard-week li").count(), 7);
      assert.ok(await $(".guard-time-lists li").count() > 6);
      await shot("streak-riwayat-" + tag);
      await tab("streak");
      await action("support");
      await $("[data-guard-support]").waitFor();
      await shot("tergoda-" + tag);
      await action("breath");
      assert.equal(await $(".guard-orb[data-breathing]").count(), 0);
      await action("back");
      await action("ask-reset");
      assert.equal(await $(".guard-streak-count").count(), 0);
      await action("reset");
      await page.getByText("Pohon terbaikmu: Pohon").waitFor();
      assert.equal(await $(".guard-streak-count > strong").innerText(), "0");
      assert.equal(await $(".guard-streak-count b").innerText(), "40 hari");
    });
    await check("Peringatan dan pengingat " + tag, async () => {
      const alert = { kind: "site", app: "chrome.exe", match: "dom***.example", at: Date.now() };
      await scene("idle", {}, theme, scale);
      await fire("guard-alert", alert);
      await $("[data-guard-alert]").waitFor();
      assert.equal(await $(".guard-masked").innerText(), alert.match);
      await shot("alert-" + tag);
      await page.keyboard.press("Escape");
      assert.equal(await $("[data-guard-alert]").count(), 0);
      await fire("guard-alert", alert);
      await action("alert-close");
      await fire("guard-alert", alert);
      await action("close-tab");
      await $("#island:not([data-view=detail])").waitFor({ state: "attached" });
      await fire("guard-alert", alert);
      await action("resisted");
      await $("#island:not([data-view=detail])").waitFor({ state: "attached" });
      await scene("idle", { guardPending: "" }, theme, scale);
      await fire("guard-clock", 168_000);
      await $(".guard-nudge-card").waitFor();
      assert.match(await $("[data-nudge-time]").innerText(), /^7:1[0-2]$/);
      await shot("pending-" + tag);
      await action("nudge-cancel");
      assert.equal(await $("[data-guard-nudge]").isVisible(), false);
    });
    await check("Musik " + tag, async () => {
      await scene("hover-music", {}, theme, scale);
      await $(".vinyl-disc").waitFor();
      await shot("musik-" + tag);
      await click(".music-dismiss");
      await $(".music-open").waitFor();
      assert.equal(await $(".vinyl-disc").count(), 0);
      await shot("musik-ditutup-" + tag);
      await page.reload();
      await $(".music-open").waitFor();
      await click(".music-open");
      await $(".vinyl-disc").waitFor();
      await click(".music-dismiss");
      await fire("next-track");
      await $(".vinyl-disc").waitFor();
      await click(".bowl-clock");
      await tab("music");
      await click(".music-dismiss");
      await $("#island[data-view=hover]").waitFor({ state: "attached" });
      await scene("settings", {}, theme, scale);
      await setting("media");
      await $("select[name=musicMode]").selectOption("off");
      await click(".save-button");
      await scene("hover-music", {}, theme, scale);
      assert.equal(await $(".vinyl-disc").count(), 0);
      assert.equal(await $(".music-open").isVisible(), false);
      await click(".bowl-clock");
      await tab("music");
      await $(".music-dismiss").waitFor();
      await tab("settings");
      await setting("media");
      await $("select[name=musicMode]").selectOption("auto");
      await click(".save-button");
    });
    await check("Pengaturan Streak dan pemblokir " + tag, async () => {
      await scene("settings", { doh: "" }, theme, scale);
      await setting("guard");
      await $("[data-blocker-settings] .blocker-tabs").waitFor();
      await shot("settings-streak-" + tag);
      await page.getByText(/Firefox memakai DNS aman/).waitFor();
      await $("input[name=guardTokoh]").uncheck();
      await click(".save-button");
      await tab("streak");
      // Ayat tampil tanpa teks Arab (permintaan user 2026-11-30): terjemahan + "QS. Surah [n]: ayat".
      await page.locator(".guard-quote cite", { hasText: /^QS\. / }).first().waitFor();
      assert.equal(await page.locator("[lang=ar], .guard-arabic").count(), 0, "teks Arab tidak boleh tampil");
      const quote = await $(".guard-quote").innerText();
      await action("quote-next");
      assert.notEqual(await $(".guard-quote").innerText(), quote);
      await tab("settings");
      await setting("guard");
      await $("input[name=guardTokoh]").check();
      await $("input[name=guardEnabled]").uncheck();
      await click(".save-button");
      assert.equal(await $("[data-panel-tab=streak]").isVisible(), false);
      await setting("guard");
      await $("input[name=guardEnabled]").check();
      await click(".save-button");
    });
    const problems = [];
    await scene("detail-music", { ...sample, apps: 8, noteCount: 50, longTitle: "" }, theme, scale);
    for (const key of tabs) {
      await tab(key);
      if (key === "notes") await $(".note-row").first().waitFor();
      if (key === "streak") await $(".streak-plant").waitFor();
      try { await measure(tag + "-" + key); } catch (error) { problems.push(error.message); }
    }
    await tab("settings");
    for (const section of settings) {
      await setting(section);
      try { await measure(tag + "-settings-" + section); } catch (error) { problems.push(error.message); }
    }
    for (const scenario of ["hover", "hover-music"]) {
      await scene(scenario, { ...sample, apps: 8 }, theme, scale);
      try { await measure(tag + "-" + scenario); } catch (error) { problems.push(error.message); }
    }
    await check("Layout " + tag, () => assert.deepEqual(problems, []));
  }
  await check("Pemblokir, izin admin dan pembatalan penghapusan", async () => {
    await scene("settings", { guardUninstalled: "", uacDenied: "" });
    await setting("guard");
    await click("[data-blocker-action=install]");
    await page.getByText(/Izin admin ditolak/).waitFor();
    await scene("settings", { guardUninstalled: "" });
    await setting("guard");
    await click("[data-blocker-action=install]");
    await $("[data-blocker-action=enabled][aria-checked=false]").waitFor();
    await click("[data-blocker-action=enabled]");
    await $("[data-blocker-action=enabled][aria-checked=true]").waitFor();
    await click("[data-blocker-tab=domains]");
    await $("[data-blocker-input]").fill("tes.example");
    await click("[data-blocker-action=add]");
    await click('button[aria-label="Hapus tes.example"]');
    await page.getByText(/setelah 10 menit/).waitFor();
    await click("[data-blocker-action=confirm]");
    await page.getByText("Hapus domain tes.example", { exact: true }).waitFor();
    await click("[data-blocker-action=cancel]");
    await page.getByText("Tidak ada perubahan tertunda.", { exact: true }).waitFor();
    await click("[data-blocker-tab=domains]");
    await $('button[aria-label="Hapus tes.example"]').waitFor();
    await click("[data-blocker-tab=keywords]");
    await $("[data-blocker-input]").fill("contoh baru");
    await $("[data-blocker-input]").press("Enter");
    await $('button[aria-label="Hapus contoh baru"]').waitFor();
  });
  await check("Hanya Kembali Fokus menambah hitungan", async () => {
    const alert = { kind: "keyword", app: "chrome.exe", match: "co***", at: Date.now() };
    await scene("detail-device");
    await fire("guard-alert", alert);
    await page.keyboard.press("Escape");
    await fire("guard-alert", alert);
    await action("alert-close");
    await fire("guard-alert", alert);
    await action("close-tab");
    for (let count = 1; count <= 5; count++) {
      await fire("guard-alert", alert);
      await action("resisted");
      if (count < 5) assert.equal(await $(".guard-celebration").count(), 0);
    }
    await scene("detail-device", { guard: "new" });
    await tab("streak");
    await $("[data-guard-start] [name=days]").fill("7");
    await click("[data-guard-start] button");
    await $('.guard-achievements li[title^="Satu Minggu"][data-unlocked]').waitFor();
    assert.match(await $(".guard-celebration").innerText(), /Satu Minggu/);
    await $(".guard-celebration").waitFor({ state: "detached", timeout: 2050 });
  });
  await check("Mulai streak untuk pertama kali", async () => {
    await scene("detail-device");
    await page.evaluate(() => localStorage.removeItem("gi.guard.started"));
    await scene("detail-device", { guard: "new" });
    await tab("streak");
    await $("[data-guard-start]").waitFor();
    await $("[data-guard-start] [name=days]").fill("5");
    await click("[data-guard-start] button");
    await page.getByText("hari bersih", { exact: true }).waitFor();
    assert.equal(await $(".guard-streak-count > strong").innerText(), "5");
  });
  await check("Idle tertutup tanpa mutasi dan animasi", async () => {
    await scene("idle");
    await sleep(500);
    const count = () => page.evaluate(() => window.qa.mutations);
    const before = await count();
    await sleep(2300);
    const after = await count();
    assert.equal(after - before, 0);
    assert.equal(await page.evaluate(() => document.getAnimations().filter(animation => animation.playState === "running").length), 0);
  });
  await check("Konsol browser", () => assert.deepEqual(report.pageErrors, []));
} finally {
  await browser?.close();
  await rm(profile, { recursive: true, force: true, maxRetries: 3 });
  await writeFile(join(shots, "verification.json"), JSON.stringify(report, null, 2) + "\n");
}
console.log(Object.fromEntries(Object.entries(report.checks).map(([name, result]) => [name, result === "Lulus" ? result : "Gagal"])));
if (Object.values(report.checks).some(result => result !== "Lulus")) process.exitCode = 1;

function measurePanel() {
  const host = document.querySelector("#island");
  const panel = host.querySelector(".panel, .bowl");
  const rect = panel.getBoundingClientRect();
  const result = { width: rect.width, height: rect.height, area: rect.width * rect.height,
    shapeWidth: host.clientWidth, shapeHeight: host.clientHeight, outside: [], scrollable: [],
    clipped: [], contrast: [], minContrast: null, smallControls: [] };
  const occupied = [];
  const styles = new Map();
  const style = el => {
    if (!styles.has(el)) styles.set(el, getComputedStyle(el));
    return styles.get(el);
  };
  const visible = el => el.getClientRects().length && style(el).visibility === "visible" && !el.closest(".sr-only");
  const name = el => (el.id || [...el.classList].join(".") || el.tagName) + ": " +
    (el.getAttribute("aria-label") ?? el.textContent.trim()).replace(/\s+/g, " ").slice(0, 45);
  function add(box) {
    const x1 = Math.max(rect.left, box.left), x2 = Math.min(rect.right, box.right);
    const y1 = Math.max(rect.top, box.top), y2 = Math.min(rect.bottom, box.bottom);
    if (x2 > x1 && y2 > y1) occupied.push({ x1, x2, y1, y2 });
  }
  const outside = (box, bounds) => box.left < bounds.left - 1 || box.right > bounds.right + 1 ||
    box.top < bounds.top - 1 || box.bottom > bounds.bottom + 1;
  const viewport = { left: 0, top: 0, right: innerWidth, bottom: innerHeight };
  const components = "button, summary, a, input, select, textarea, svg, img, progress, .guard-hour-chart, .limit-track, .media-progress, .meter";
  for (const el of [panel, ...panel.querySelectorAll("*")]) {
    if (!visible(el) || (el instanceof SVGElement && el.tagName !== "svg")) continue;
    const box = el.getBoundingClientRect();
    if (box.width === 0 || box.height === 0) continue;
    const css = style(el);
    // [Claude 2026-11-30] Piringan vinyl sengaja lebih besar dari mangkuk lalu dipotong clip-path mangkuk.
    if (outside(box, viewport) && !el.closest(".vinyl-stage, .bowl-launcher .launcher-grid, .detail-tabs, .settings-nav")) result.outside.push(name(el));
    if (el instanceof HTMLElement && (/^(auto|scroll)$/.test(css.overflowY) && el.scrollHeight > el.clientHeight ||
        /^(auto|scroll)$/.test(css.overflowX) && el.scrollWidth > el.clientWidth)
        // [Claude 2026-11-30] Scroll kini diizinkan user, hanya pada wadah yang memang untuk digulir.
        && !el.matches(".panel-scroll, .settings-scroll, .settings-nav, .detail-tabs, .launcher-grid, .forecast-hours")) result.scrollable.push(name(el));
    if (el.matches(components)) add(box);
    if (el.matches(".metric, .forecast-hour, .prayer-hours > div, .token-totals > div, .token-limit, .hardware-level, .mixer-row, .setting-row, .track-identity .media-text, .guard-achievements li, .guard-time-lists li, .bowl-weather, .bowl-device > div, .hover-rates, .bowl-battery") && el.textContent.trim()) add(box);
    if (el.matches("p, time, h2, h3, small, cite, output") && el.textContent.trim() && !el.querySelector("button, input, svg")) add(box);
    const hit = el.matches("input[type=checkbox], input[type=radio]") ? el.closest("label") ?? el : el;
    const target = hit.getBoundingClientRect();
    if (el.matches("button, summary, a, input:not([type=range]), select, textarea") &&
        !el.matches("[disabled]") && (target.width < 23.9 || target.height < 23.9)) {
      result.smallControls.push([name(el), Math.round(target.width), Math.round(target.height)]);
    }
  }
  const walker = document.createTreeWalker(panel, NodeFilter.SHOW_TEXT);
  const range = document.createRange();
  const colors = new Map();
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 1;
  const ctx = canvas.getContext("2d", { willReadFrequently: true });
  function color(value) {
    if (!colors.has(value)) {
      ctx.clearRect(0, 0, 1, 1);
      ctx.fillStyle = value;
      ctx.fillRect(0, 0, 1, 1);
      colors.set(value, [...ctx.getImageData(0, 0, 1, 1).data]);
    }
    return colors.get(value);
  }
  const blend = (fg, bg) => bg.map((sample, i) => i === 3 ? 255 : fg[i] * fg[3] / 255 + sample * (1 - fg[3] / 255));
  const luminance = rgba => rgba.slice(0, 3).map(value => value / 255)
    .map(value => value <= .04045 ? value / 12.92 : ((value + .055) / 1.055) ** 2.4)
    .reduce((total, value, i) => total + value * [.2126, .7152, .0722][i], 0);
  function textContrast(el) {
    const chain = [];
    for (let item = el; item && item !== host; item = item.parentElement) chain.unshift(item);
    let bg = color(host.dataset.theme === "light" ? "#f5f5f7" : "#202125");
    for (const layer of chain) bg = blend(color(style(layer).backgroundColor), bg);
    const value = blend(color(style(el).color), bg);
    const a = luminance(value), b = luminance(bg);
    return (Math.max(a, b) + .05) / (Math.min(a, b) + .05);
  }
  for (let textNode = walker.nextNode(); textNode; textNode = walker.nextNode()) {
    const el = textNode.parentElement;
    if (!textNode.textContent.trim() || !visible(el) || el.closest("select, svg, script, style")) continue;
    const ellipsis = (() => {
      for (let item = el; item && item !== panel; item = item.parentElement) {
        if (style(item).textOverflow === "ellipsis" || style(item).webkitLineClamp !== "none") return item;
      }
      return null;
    })();
    if (el.clientWidth && el.scrollWidth > el.clientWidth + 1 && !ellipsis && !el.closest("[data-marquee]")) result.clipped.push(name(el));
    range.selectNodeContents(textNode);
    for (const box of range.getClientRects()) {
      if (ellipsis) {
        const clip = ellipsis.getBoundingClientRect();
        add({ left: Math.max(box.left, clip.left), top: Math.max(box.top, clip.top),
          right: Math.min(box.right, clip.right), bottom: Math.min(box.bottom, clip.bottom) });
      } else add(box);
    }
    if (!el.closest(":disabled")) {
      const ratio = textContrast(el);
      result.minContrast = Math.min(result.minContrast ?? Infinity, ratio);
      if (ratio < 4.5) result.contrast.push([name(el), Number(ratio.toFixed(2))]);
    }
  }
  for (const el of panel.querySelectorAll("select, input:not([type]), textarea")) {
    if (!visible(el) || el.disabled) continue;
    const ratio = textContrast(el);
    result.minContrast = Math.min(result.minContrast ?? Infinity, ratio);
    if (ratio < 4.5) result.contrast.push([name(el), Number(ratio.toFixed(2))]);
  }
  const stops = [...new Set(occupied.flatMap(({ x1, x2 }) => [x1, x2]))].sort((a, b) => a - b);
  let area = 0;
  for (let index = 1; index < stops.length; index++) {
    const from = stops[index - 1], to = stops[index];
    const intervals = occupied.filter(box => box.x1 < to && box.x2 > from)
      .sort((a, b) => a.y1 - b.y1);
    let last = rect.top;
    for (const box of intervals) {
      area += (to - from) * Math.max(0, box.y2 - Math.max(last, box.y1));
      last = Math.max(last, box.y2);
    }
  }
  if (result.minContrast !== null) result.minContrast = Number(result.minContrast.toFixed(2));
  result.contentArea = Math.round(area);
  result.empty = Number((1 - area / result.area).toFixed(3));
  for (const key of ["outside", "scrollable", "clipped"]) result[key] = [...new Set(result[key])];
  return result;
}
