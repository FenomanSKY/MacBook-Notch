// [Diubah oleh Gemini - 2026-12-01] Skrip verifikasi otomatis & visual V18 (aplikasi nyata dist/):
// 1) Garis bloom idle reaktif (7 kondisi) + equalizer musik
// 2) 3 material mangkok pilihan (Notch Liquid Glass bawaan, Apple Notch, Notch Titanium) x tema gelap/terang
// 3) Mode Bersih & Padat nol-tumpuk (termasuk mode musik vinyl)
// 4) Detail 5 pilar + sub-pil + Ctrl+K + kisi Streak 3x5 tanpa luap
// 5) Pengaturan Tampilan V18 (EN & ID) + persistensi & live preview
import assert from "node:assert/strict";
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { launch, serveDist } from "../lib/launch.mjs";

const rootDir = dirname(fileURLToPath(import.meta.url));
const shotsDir = join(rootDir, "shots");
const [dist = "dist"] = process.argv.slice(2);
await mkdir(shotsDir, { recursive: true });

const browser = await launch();
const report = { checks: {}, contrast: [], overlaps: [], pageErrors: [], shots: [] };

async function composeGrid(page, tiles, cols, outName) {
  const html = `<!doctype html><html><body style="margin:0;padding:16px;background:#121418;font:600 13px/1.3 'Segoe UI',sans-serif;color:#f4f2ee;display:grid;grid-template-columns:repeat(${cols},auto);gap:14px;width:fit-content;">
    ${tiles.map(({ label, base64, width, height }) =>
      `<figure style="margin:0;display:grid;gap:6px;background:#1b1e24;padding:8px;border:1px solid #ffffff20;border-radius:10px;">
        <figcaption style="color:#d6d4ce">${label}</figcaption>
        <img src="data:image/png;base64,${base64}" width="${width}" height="${height}" style="display:block;border-radius:6px;border:1px solid #ffffff14"/>
      </figure>`).join("")}
  </body></html>`;
  const grid = await browser.newPage({ viewport: { width: 1600, height: 1200 } });
  await grid.setContent(html);
  const box = await grid.locator("body").boundingBox();
  await grid.setViewportSize({ width: Math.ceil(box.width), height: Math.ceil(box.height) });
  const outPath = join(shotsDir, outName);
  await grid.screenshot({ path: outPath });
  await grid.close();
  report.shots.push(outName);
}

async function openPage(opts = {}) {
  const { width = 760, height = 460, theme = "dark", reducedMotion = "no-preference", language = "id", settings = {} } = opts;
  const page = await browser.newPage({ viewport: { width, height }, colorScheme: theme, reducedMotion });
  process.env.GI_LANGUAGE = language;
  await serveDist(page, dist);
  page.on("pageerror", err => report.pageErrors.push(String(err)));
  page.on("console", msg => { if (msg.type() === "error") report.pageErrors.push(msg.text()); });
  await page.addInitScript(({ theme, language, settings }) => {
    localStorage.setItem("glass-island:opening-tip", "seen");
    localStorage.setItem("glass-island:mock-settings", JSON.stringify({
      ...settings,
      appearance: { theme, language, ...(settings.appearance ?? {}) },
    }));
  }, { theme, language, settings });
  return page;
}

async function settle(page, ms = 350) {
  await page.waitForTimeout(ms);
  await page.evaluate(async () => {
    await document.fonts.ready;
    await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));
  });
}

async function measureContrast(page) {
  return page.evaluate(() => {
    const host = document.querySelector("#island");
    const panel = host.querySelector(".panel, .bowl");
    if (!panel) return { min: 21, fails: [] };
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 1;
    const ctx = canvas.getContext("2d", { willReadFrequently: true });
    const parse = val => {
      ctx.clearRect(0, 0, 1, 1);
      ctx.fillStyle = val;
      ctx.fillRect(0, 0, 1, 1);
      return [...ctx.getImageData(0, 0, 1, 1).data];
    };
    const blend = (fg, bg) => bg.map((v, i) => i === 3 ? 255 : fg[i] * fg[3] / 255 + v * (1 - fg[3] / 255));
    const lum = c => c.slice(0, 3).map(v => v / 255).map(v => v <= .04045 ? v / 12.92 : ((v + .055) / 1.055) ** 2.4).reduce((s, v, i) => s + v * [.2126, .7152, .0722][i], 0);
    const bodyFill = parse(getComputedStyle(host.querySelector(".body-glass")).fill);
    let min = Infinity;
    const fails = [];
    const walker = document.createTreeWalker(panel, NodeFilter.SHOW_TEXT);
    for (let n = walker.nextNode(); n; n = walker.nextNode()) {
      const el = n.parentElement;
      if (!n.textContent.trim() || !el.getClientRects().length || el.closest(".sr-only, select, svg, :disabled") || getComputedStyle(el).visibility !== "visible") continue;
      const chain = [];
      for (let cur = el; cur && cur !== host; cur = cur.parentElement) chain.unshift(cur);
      let bg = bodyFill;
      for (const layer of chain) bg = blend(parse(getComputedStyle(layer).backgroundColor), bg);
      const fg = blend(parse(getComputedStyle(el).color), bg);
      const a = lum(fg), b = lum(bg);
      const ratio = (Math.max(a, b) + .05) / (Math.min(a, b) + .05);
      min = Math.min(min, ratio);
      if (ratio < 4.5) fails.push([n.textContent.trim().slice(0, 32), Number(ratio.toFixed(2))]);
    }
    return { min: Number(min.toFixed(2)), fails };
  });
}

async function checkBowlOverlaps(page) {
  return page.evaluate(() => {
    const bowl = document.querySelector(".bowl");
    const items = [
      ["position-handle", ".position-handle"],
      ["vinyl-cover", ".bowl[data-vinyl] .compact-track .cover"],
      ["media-text", ".bowl[data-vinyl] .compact-track .media-text"],
      ["transport", ".bowl[data-vinyl] .compact-transport"],
      ["weather", ".bowl-weather"],
      ["sky", "[data-hover-sky]"],
      ["device", ".bowl-device"],
      ["time-row", ".bowl-time-row"],
      ["launcher", ".bowl-launcher"],
      ["agenda", ".bowl-agenda"],
    ].map(([name, sel]) => {
      const el = bowl.querySelector(sel);
      if (!el || !el.getClientRects().length || getComputedStyle(el).display === "none") return null;
      const r = el.getBoundingClientRect();
      return r.width > 1 && r.height > 1 ? { name, left: r.left, right: r.right, top: r.top, bottom: r.bottom } : null;
    }).filter(Boolean);
    const overlaps = [];
    for (let i = 0; i < items.length; i++) {
      for (let j = i + 1; j < items.length; j++) {
        const a = items[i], b = items[j];
        const ox = Math.min(a.right, b.right) - Math.max(a.left, b.left);
        const oy = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
        if (ox > 1 && oy > 1) overlaps.push(`${a.name} x ${b.name} (${Math.round(ox)}x${Math.round(oy)}px)`);
      }
    }
    const rect = bowl.getBoundingClientRect();
    let vinylCheck = null;
    const disc = bowl.querySelector(".vinyl-disc");
    const cov = bowl.querySelector(".compact-track .cover");
    if (disc && cov && getComputedStyle(disc).display !== "none") {
      const dr = disc.getBoundingClientRect();
      const cr = cov.getBoundingClientRect();
      const hostRect = document.querySelector("#island").getBoundingClientRect();
      const dx = Math.abs((dr.left + dr.width / 2) - (cr.left + cr.width / 2));
      const dy = Math.abs((dr.top + dr.height / 2) - (cr.top + cr.height / 2));
      const discCenterY = dr.top + dr.height / 2;
      const discRadius = disc.offsetWidth / 2;
      const ds = getComputedStyle(disc);
      const cs = getComputedStyle(cov);
      vinylCheck = {
        dx: Number(dx.toFixed(2)),
        dy: Number(dy.toFixed(2)),
        discTopInside: (discCenterY - discRadius) >= hostRect.top + 4,
        discAnim: ds.animationName,
        discPlay: ds.animationPlayState,
        coverAnim: cs.animationName,
        coverPlay: cs.animationPlayState,
      };
    }
    return { width: Math.round(rect.width), height: Math.round(rect.height), overlaps, vinylCheck };
  });
}

function assertVinylConcentric(label, box) {
  if (!box.vinylCheck) return;
  const v = box.vinylCheck;
  assert.ok(v.dx <= 0.6 && v.dy <= 0.6, `${label}: vinyl & cover tidak konsentris (dx=${v.dx}, dy=${v.dy})`);
  assert.equal(v.discTopInside, true, `${label}: piringan vinyl terpotong di tepi atas`);
  assert.equal(v.discAnim, "v18-vinyl-spin", `${label}: vinyl tidak punya animasi putar`);
  assert.equal(v.discPlay, "running", `${label}: vinyl tidak berputar saat musik main`);
  assert.equal(v.coverAnim, "v18-vinyl-spin", `${label}: sampul album tidak ikut berputar`);
  assert.equal(v.coverPlay, "running", `${label}: sampul album tidak berputar saat musik main`);
}

try {
  // === 1. IDLE BLOOM STATES (TANPA SPEKTRUM EQUALIZER — GARIS MEMANJANG BEAT) ===
  const bloomTiles = [];
  const bloomSpecs = [
    { name: "Idle (Normal)", url: "scenario=idle", expectState: "idle", expectBeat: "false" },
    { name: "Musik (Beat Memanjang + Warna Lagu)", url: "scenario=idle-media", expectState: "music", expectBeat: "true" },
    { name: "Fokus Timer Aktif", url: "scenario=focus-running", expectState: "focus", expectBeat: "false" },
    { name: "Tugas Tertunda", url: "scenario=idle&tasks=3", expectState: "task", expectBeat: "false", prep: async p => { await p.waitForTimeout(400); } },
    { name: "Notifikasi Masuk", url: "scenario=notif-bloom-whatsapp", expectState: "notif", expectBeat: "false" },
    { name: "Pengingat Mata", url: "scenario=reminder-eye", expectState: "reminder", expectBeat: "false", prep: async p => { await p.waitForFunction(() => document.querySelector("#island")?.dataset.glowState === "reminder", null, { timeout: 3000 }); } },
  ];
  for (const spec of bloomSpecs) {
    const page = await openPage({ width: 520, height: 110, theme: "dark", reducedMotion: "no-preference" });
    await page.goto(`http://gi.test/?${spec.url}&wallpaper=dark&diagnostics`);
    await settle(page, 450);
    if (spec.prep) await spec.prep(page);
    await page.mouse.move(10, 100);
    await settle(page, 250);
    const info = await page.evaluate(() => {
      const h = document.querySelector("#island");
      return {
        view: h.dataset.view,
        state: h.dataset.glowState,
        beatActive: h.dataset.beatActive,
        glow: h.style.getPropertyValue("--glow"),
        hasEqBars: Boolean(h.querySelector(".bloom-eq")),
      };
    });
    assert.equal(info.state, spec.expectState, `${spec.name}: glowState ${info.state} != ${spec.expectState}`);
    assert.equal(info.beatActive, spec.expectBeat, `${spec.name}: beatActive ${info.beatActive} != ${spec.expectBeat}`);
    assert.equal(info.hasEqBars, false, `${spec.name}: spektrum equalizer vertikal harus dihapus`);
    const buf = await page.screenshot();
    bloomTiles.push({ label: `${spec.name} · ${info.state} (${info.glow})`, base64: buf.toString("base64"), width: 520, height: 110 });
    await page.close();
  }
  // Tambah kondisi pelanggaran (violation)
  {
    const page = await openPage({ width: 520, height: 110, theme: "dark" });
    await page.goto("http://gi.test/?scenario=idle&wallpaper=dark&diagnostics");
    await settle(page, 400);
    await page.evaluate(() => window.dispatchEvent(new CustomEvent("glass-island:mock-guard-alert", { detail: { kind: "site", app: "chrome.exe", match: "ex***.com", at: Date.now() } })));
    await settle(page, 300);
    const info = await page.evaluate(() => {
      const h = document.querySelector("#island");
      return { state: h.dataset.glowState, glow: h.style.getPropertyValue("--glow") };
    });
    assert.equal(info.state, "violation");
    assert.equal(info.glow.toUpperCase(), "#FF453A");
    const buf = await page.screenshot();
    bloomTiles.push({ label: `Pelanggaran Guard · ${info.state} (${info.glow})`, base64: buf.toString("base64"), width: 520, height: 110 });
    await page.close();
  }
  await composeGrid(null, bloomTiles, 2, "01-idle-bloom-states.png");
  report.checks.idleBloomStates = "LULUS (7 kondisi, warna sampul lagu, beat memanjang tanpa spektrum)";

  // === 2. NOTCH LIQUID GLASS (DEFAULT) — CLEAN + MUSIC CLEAN + MUSIC DENSE ===
  const glassTiles = [];
  for (const [label, scenario, density, theme] of [
    ["Notch Liquid Glass · Bersih (Gelap)", "hover", "clean", "dark"],
    ["Notch Liquid Glass · Musik Bersih (Vinyl Konsentris)", "hover-music", "clean", "dark"],
    ["Notch Liquid Glass · Musik Padat (0 overlap)", "hover-music", "dense", "dark"],
    ["Notch Liquid Glass · Bersih (Terang)", "hover", "clean", "light"],
  ]) {
    const page = await openPage({ width: 560, height: 270, theme, settings: { appearance: { bowlStyle: "liquid-glass", bowlDensity: density } } });
    await page.goto(`http://gi.test/?scenario=${scenario}&apps=4&tasks=2&wallpaper=${theme}`);
    await settle(page, 450);
    const box = await checkBowlOverlaps(page);
    const c = await measureContrast(page);
    report.contrast.push({ name: label, ...c });
    assert.deepEqual(box.overlaps, [], `${label} overlap: ${box.overlaps.join(", ")}`);
    assertVinylConcentric(label, box);
    assert.deepEqual(c.fails, [], `${label} contrast < 4.5: ${JSON.stringify(c.fails)}`);
    const buf = await page.screenshot();
    glassTiles.push({ label: `${label} (${box.width}×${box.height}, min ${c.min}:1)`, base64: buf.toString("base64"), width: 560, height: 270 });
    await page.close();
  }
  await composeGrid(null, glassTiles, 2, "02-bowl-liquid-glass.png");
  report.checks.bowlLiquidGlass = "LULUS (0 overlap, vinyl konsentris & berputar, kontras >= 4.5:1)";

  // === 3. APPLE NOTCH OLED ===
  const appleTiles = [];
  for (const [label, scenario, density, theme] of [
    ["Apple Notch · Bersih (OLED Gelap)", "hover", "clean", "dark"],
    ["Apple Notch · Musik Padat", "hover-music", "dense", "dark"],
    ["Apple Notch · Bersih (Terang)", "hover", "clean", "light"],
  ]) {
    const page = await openPage({ width: 560, height: 270, theme, settings: { appearance: { bowlStyle: "apple-notch", bowlDensity: density } } });
    await page.goto(`http://gi.test/?scenario=${scenario}&apps=4&tasks=2&wallpaper=${theme}`);
    await settle(page, 450);
    const box = await checkBowlOverlaps(page);
    const c = await measureContrast(page);
    report.contrast.push({ name: label, ...c });
    assert.deepEqual(box.overlaps, [], `${label} overlap: ${box.overlaps.join(", ")}`);
    assertVinylConcentric(label, box);
    assert.deepEqual(c.fails, [], `${label} contrast < 4.5: ${JSON.stringify(c.fails)}`);
    const buf = await page.screenshot();
    appleTiles.push({ label: `${label} (${box.width}×${box.height}, min ${c.min}:1)`, base64: buf.toString("base64"), width: 560, height: 270 });
    await page.close();
  }
  await composeGrid(null, appleTiles, 2, "03-bowl-apple-notch.png");
  report.checks.bowlAppleNotch = "LULUS (0 overlap, vinyl konsentris & berputar, kontras >= 4.5:1)";

  // === 4. NOTCH TITANIUM + SKALA RADIAL ===
  const titaniumTiles = [];
  for (const [label, scenario, density, theme] of [
    ["Notch Titanium · Bersih + Skala Radial", "hover", "clean", "dark"],
    ["Notch Titanium · Musik + Progres Bibir Paralel", "hover-music", "dense", "dark"],
    ["Notch Titanium · Terang", "hover", "clean", "light"],
  ]) {
    const page = await openPage({ width: 560, height: 270, theme, settings: { appearance: { bowlStyle: "titanium", bowlDensity: density } } });
    await page.goto(`http://gi.test/?scenario=${scenario}&apps=4&tasks=2&wallpaper=${theme}`);
    await settle(page, 450);
    const ticksVisible = await page.evaluate(() => getComputedStyle(document.querySelector(".bowl-ticks")).display !== "none");
    assert.equal(ticksVisible, true, `${label}: skala radial Titanium harus tampil`);
    const box = await checkBowlOverlaps(page);
    const c = await measureContrast(page);
    report.contrast.push({ name: label, ...c });
    assert.deepEqual(box.overlaps, [], `${label} overlap: ${box.overlaps.join(", ")}`);
    assertVinylConcentric(label, box);
    assert.deepEqual(c.fails, [], `${label} contrast < 4.5: ${JSON.stringify(c.fails)}`);
    const buf = await page.screenshot();
    titaniumTiles.push({ label: `${label} (${box.width}×${box.height}, min ${c.min}:1)`, base64: buf.toString("base64"), width: 560, height: 270 });
    await page.close();
  }
  await composeGrid(null, titaniumTiles, 2, "04-bowl-titanium.png");
  report.checks.bowlTitanium = "LULUS (skala radial aktif, 0 overlap, kontras >= 4.5:1)";

  // === 5. DETAIL 5 PILAR + STREAK 3x5 + CTRL+K ===
  const detailTiles = [];
  {
    const page = await openPage({ width: 700, height: 450, theme: "dark", language: "en", settings: { appearance: { bowlStyle: "liquid-glass" } } });
    await page.goto("http://gi.test/?scenario=detail-music&wallpaper=dark&apps=4&tasks=2");
    await settle(page, 450);
    const pillarCount = await page.locator("[data-pillar-nav] button").count();
    assert.equal(pillarCount, 5, "Harus ada 5 pilar di header detail");
    const cNow = await measureContrast(page);
    assert.deepEqual(cNow.fails, [], `Detail Now contrast < 4.5: ${JSON.stringify(cNow.fails)}`);
    detailTiles.push({ label: `Detail · Pilar Now + Sub-Pil (min ${cNow.min}:1)`, base64: (await page.screenshot()).toString("base64"), width: 700, height: 450 });

    // Klik pilar Focus -> pindah ke Streak -> verifikasi kisi 3x5 tanpa luap ("100 refocuses")
    await page.locator('[data-pillar="focus"]').click();
    await settle(page, 250);
    await page.locator('[data-panel-tab="streak"]').click();
    await page.locator(".streak-plant").waitFor();
    await settle(page, 300);
    const streakAudit = await page.evaluate(() => {
      const ul = document.querySelector(".guard-achievements ul");
      const cols = getComputedStyle(ul).gridTemplateColumns.trim().split(/\s+/).length;
      const overflow = [...ul.querySelectorAll("li span")].filter(s => s.scrollWidth > s.clientWidth + 1).map(s => s.textContent);
      return { cols, count: ul.children.length, overflow };
    });
    assert.equal(streakAudit.cols, 3, `Kisi pencapaian Streak harus 3 kolom, terbaca ${streakAudit.cols}`);
    assert.equal(streakAudit.count, 15);
    assert.deepEqual(streakAudit.overflow, [], `Teks pencapaian meluap: ${streakAudit.overflow.join(", ")}`);
    const cStreak = await measureContrast(page);
    assert.deepEqual(cStreak.fails, [], `Streak contrast < 4.5: ${JSON.stringify(cStreak.fails)}`);
    detailTiles.push({ label: `Detail · Pilar Focus → Streak 3×5 (0 overflow, min ${cStreak.min}:1)`, base64: (await page.screenshot()).toString("base64"), width: 700, height: 450 });

    // Uji Ctrl+K Quick Jump
    await page.keyboard.press("Control+k");
    await settle(page, 200);
    assert.equal(await page.locator("[data-quick-jump]").isVisible(), true, "Ctrl+K harus membuka bilah cari cepat");
    await page.locator("[data-quick-jump-input]").fill("weather");
    await settle(page, 150);
    await page.keyboard.press("Enter");
    await settle(page, 300);
    assert.equal(await page.locator("[data-active-tab]").getAttribute("data-active-tab"), "weather");
    detailTiles.push({ label: "Detail · Hasil Lompat Cepat Ctrl+K → Weather", base64: (await page.screenshot()).toString("base64"), width: 700, height: 450 });
    await page.close();
  }
  await composeGrid(null, detailTiles, 2, "05-detail-pillars-streak.png");
  report.checks.detailPillarsAndStreak = "LULUS (5 pilar, kisi 3x5 nol luap, Ctrl+K aktif)";

  // === 6. SETTINGS APPEARANCE V18 (EN & ID) + LIVE SWITCHING ===
  const settingsTiles = [];
  for (const [lang, label] of [["id", "Pengaturan Tampilan (ID)"], ["en", "Settings Appearance (EN)"]]) {
    const page = await openPage({ width: 680, height: 450, theme: "dark", language: lang, settings: { appearance: { bowlStyle: "liquid-glass", bowlDensity: "clean" } } });
    await page.goto("http://gi.test/?scenario=settings&wallpaper=dark");
    await settle(page, 450);
    await page.locator('[data-tab="appearance"]').click();
    await settle(page, 250);
    assert.equal(await page.locator('select[name="bowlStyle"]').inputValue(), "liquid-glass");
    assert.equal(await page.locator('select[name="bowlDensity"]').inputValue(), "clean");
    // Live preview ke titanium + dense
    await page.locator('select[name="bowlStyle"]').selectOption("titanium");
    await page.locator('select[name="bowlDensity"]').selectOption("dense");
    await settle(page, 200);
    assert.equal(await page.locator("#island").getAttribute("data-bowl-style"), "titanium");
    assert.equal(await page.locator("#island").getAttribute("data-bowl-density"), "dense");
    await page.locator('select[name="bowlStyle"]').selectOption("liquid-glass");
    await page.locator('select[name="bowlDensity"]').selectOption("clean");
    await settle(page, 200);
    const c = await measureContrast(page);
    assert.deepEqual(c.fails, [], `${label} contrast < 4.5: ${JSON.stringify(c.fails)}`);
    settingsTiles.push({ label: `${label} (min ${c.min}:1)`, base64: (await page.screenshot()).toString("base64"), width: 680, height: 450 });
    await page.close();
  }
  await composeGrid(null, settingsTiles, 2, "06-settings-v18-appearance.png");
  report.checks.settingsAppearanceV18 = "LULUS (3 material + Clean/Dense live preview & EN/ID)";

  assert.deepEqual(report.pageErrors, [], `Page errors: ${report.pageErrors.join(" | ")}`);
  report.checks.consoleErrors = "LULUS (0 error)";
  await writeFile(join(rootDir, "verification.json"), JSON.stringify(report, null, 2) + "\n");
  console.log(JSON.stringify(report.checks, null, 2));
  console.log("LULUS V18");
} finally {
  await browser.close();
}
