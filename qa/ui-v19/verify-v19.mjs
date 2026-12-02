import assert from "node:assert/strict";
import { mkdir, readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { launch, serveDist } from "../lib/launch.mjs";
import { auditNotch } from "./notch-audit.mjs";

const [dist = "dist"] = process.argv.slice(2);
const browser = await launch();
let passed = 0;
const hud = page => page.locator(".status-hud");
const device = page => page.locator(".status-device");
const send = (page, key, value) => page.evaluate(({ key, value }) => {
  window.dispatchEvent(new CustomEvent("glass-island:mock-v19", { detail: { key, value } }));
}, { key, value });

async function openPage(scenario, { theme = "dark", language = "id", reducedMotion = "no-preference", voice = "", appearance = {} } = {}) {
  process.env.GI_LANGUAGE = language;
  const page = await browser.newPage({ viewport: { width: 760, height: 460 }, colorScheme: theme, reducedMotion });
  await serveDist(page, dist);
  const errors = [];
  page.on("pageerror", error => errors.push(String(error)));
  page.on("console", message => { if (message.type() === "error") errors.push(message.text()); });
  await page.addInitScript(({ theme, language, appearance }) => {
    localStorage.setItem("glass-island:opening-tip", "seen");
    if (!localStorage.getItem("glass-island:mock-settings")) {
      localStorage.setItem("glass-island:mock-settings", JSON.stringify({ appearance: { theme, language, layoutMode: "bowl", ...appearance }, behavior: { openMode: "drag" } }));
    }
    window.v19 = { actions: [], camera: [] };
    window.addEventListener("glass-island:mock-download-action", event => window.v19.actions.push(event.detail));
    Object.defineProperty(navigator, "mediaDevices", { value: {
      getUserMedia: options => new Promise(resolve => {
        const canvas = document.createElement("canvas");
        canvas.width = 320;
        canvas.height = 180;
        const paint = canvas.getContext("2d");
        paint.fillStyle = "#214866";
        paint.fillRect(0, 0, 320, 180);
        const stream = canvas.captureStream(1);
        window.v19.camera.push({ options, tracks: stream.getTracks(), grant: () => resolve(stream) });
      }),
    } });
  }, { theme, language, appearance });
  await page.goto("http://gi.test/?diagnostics&scenario=" + scenario + (voice ? "&voice=" + voice : ""));
  await page.waitForFunction(language => document.documentElement.lang === language, language);
  const close = async () => {
    assert.deepEqual(errors, []);
    passed++;
    await page.close();
  };
  return { page, close };
}

const ratios = [];
const contrast = async (locator, container = locator) => {
  const [foreground, background] = await Promise.all([
    locator.evaluate(node => getComputedStyle(node).color),
    container.evaluate(node => getComputedStyle(node).backgroundColor),
  ]);
  const lum = value => value.match(/\d+/g).slice(0, 3).map(component => Number(component) / 255)
    .map(value => value <= .04045 ? value / 12.92 : ((value + .055) / 1.055) ** 2.4)
    .reduce((total, value, index) => total + value * [.2126, .7152, .0722][index], 0);
  const l = [lum(foreground), lum(background)].sort((a, b) => b - a);
  const ratio = (l[0] + .05) / (l[1] + .05);
  ratios.push(ratio);
  assert.ok(ratio >= 4.5, foreground + " / " + background + " = " + ratio);
};

try {
  const preset = JSON.parse(await readFile(new URL("../../edition.json", import.meta.url), "utf8"));
  const expectedLayout = (process.env.VITE_EDITION ?? preset.edition) === "macbook-notch" ? "macbook-notch" : "bowl";
  const cleanProfile = await browser.newPage({ viewport: { width: 760, height: 460 } });
  await serveDist(cleanProfile, dist, { useEditionDefault: true });
  await cleanProfile.goto("http://gi.test/?scenario=idle");
  await cleanProfile.locator(".idle-button").waitFor();
  assert.equal(await cleanProfile.locator("#island").getAttribute("data-layout-mode"), expectedLayout);
  await cleanProfile.close();

  for (const [theme, language, reducedMotion] of [["dark", "id", "no-preference"], ["light", "en", "reduce"]]) {
    const { page, close } = await openPage("idle", { theme, language, reducedMotion });
    await page.locator(".idle-button").focus();
    await send(page, "hud", { kind: "volume", value: 64 });
    await hud(page).waitFor({ state: "visible" });
    assert.match(await hud(page).textContent(), /64\s*%/);
    assert.equal(await page.evaluate(() => document.activeElement.className), "idle-button");
    assert.equal(await hud(page).locator("[data-hud-level]").evaluate(node => getComputedStyle(node).transitionDuration), reducedMotion === "reduce" ? "0s" : "0.13s");
    await contrast(hud(page));
    const [line, pill] = await Promise.all([page.locator(".idle-glow").boundingBox(), hud(page).boundingBox()]);
    assert.ok(pill.y > line.y + line.height && Math.abs((line.x + line.width / 2) - (pill.x + pill.width / 2)) < 2);
    await hud(page).waitFor({ state: "hidden", timeout: 3000 });
    await send(page, "deviceConnection", { name: "Stereo <Test>", kind: "bluetooth", batteryPct: 0, connected: true });
    await device(page).waitFor({ state: "visible" });
    assert.match(await device(page).textContent(), /Stereo <Test>/);
    assert.match(await device(page).textContent(), /0\s*%/);
    assert.equal(await device(page).locator("small").textContent(), language === "id" ? "Tersambung" : "Connected");
    await contrast(device(page).locator("small"), device(page));
    await device(page).waitFor({ state: "hidden", timeout: 3700 });
    await send(page, "deviceConnection", { name: "Audio input", kind: "audio", connected: false });
    assert.equal(await device(page).locator("strong").count(), 0);
    await close();
  }

  {
    // [Diubah oleh Gemini - 2026-12-02] Mode Mangkok (Drop Panels): garis bloom idle tetap bersih tanpa gambar album di bawah garis,
    // dan titik notifikasi berada tepat di tengah horizontal garis bloom.
    const { page, close } = await openPage("hover-music");
    await page.locator(".media-compact").waitFor({ state: "visible" });
    await page.locator("body").press("Escape");
    await page.waitForFunction(() => document.querySelector("#island")?.dataset.view === "idle");
    assert.equal(await page.locator("[data-live-kind=music]").count(), 0, "mode mangkok tidak boleh menampilkan kotak gambar album di bawah garis bloom");
    assert.equal(await page.locator(".status-live").isVisible(), false, ".status-live harus tersembunyi saat hanya musik yang berjalan di mode mangkok");
    await page.evaluate(() => {
      window.dispatchEvent(new CustomEvent("glass-island:mock-notify", {
        detail: { id: "bowl-dot-center", appName: "Chat", title: "Pesan baru", body: "Tes posisi titik", appIcon: null, time: Date.now() },
      }));
    });
    await page.waitForFunction(() => document.querySelector("#island")?.dataset.view === "live");
    await page.keyboard.press("Escape");
    await page.waitForFunction(() => document.querySelector("#island")?.dataset.view === "idle");
    const dot = page.locator(".notification-dot");
    await dot.waitFor({ state: "visible" });
    const [lineBox, dotBox] = await Promise.all([page.locator(".idle-glow").boundingBox(), dot.boundingBox()]);
    const lineCenter = lineBox.x + lineBox.width / 2;
    const dotCenter = dotBox.x + dotBox.width / 2;
    assert.ok(Math.abs(dotCenter - lineCenter) <= 1, `titik notifikasi harus di tengah garis bloom (dotCenter=${dotCenter}, lineCenter=${lineCenter})`);
    const shotsDir = new URL("shots/", import.meta.url);
    await mkdir(shotsDir, { recursive: true });
    await page.evaluate(() => { document.documentElement.dataset.wallpaper = "dark"; });
    await page.screenshot({
      path: fileURLToPath(new URL("bowl-idle-clean.png", shotsDir)),
      clip: { x: 180, y: 0, width: 400, height: 64 },
    });
    await close();
  }

  {
    const { page, close } = await openPage("focus-running", { voice: "listening" });
    const focus = page.locator("[data-live-kind=focus]");
    await focus.waitFor({ state: "visible" });
    await page.locator("[data-live-kind=dictation]").waitFor({ state: "visible" });
    const path = "C:\\Users\\Fixture\\Downloads\\Test 1.pdf";
    const item = { name: "Test 1.pdf", path, bytes: 42000, rateBps: 2000, finished: false };
    await send(page, "privacy", { cameraActive: true, micActive: true, cameraApp: "Meeting", micApp: "Recorder" });
    await send(page, "downloads", { active: [item] });
    assert.match(await page.locator("[data-live-kind=camera]").getAttribute("aria-label"), /Meeting/);
    assert.match(await page.locator("[data-live-kind=microphone]").getAttribute("aria-label"), /Recorder/);
    assert.match(await page.locator("[data-live-kind=download]").textContent(), /2 KB\/s/);
    await send(page, "downloads", { active: [{ ...item, rateBps: 0, finished: true }] });
    await page.locator("[data-live-kind=download-ready]").click();
    const row = page.locator("[data-download-finished=true]");
    await row.waitFor({ state: "visible" });
    await row.locator("[data-download=open]").click();
    await row.locator("[data-download=shelf]").click();
    await page.waitForFunction(path => document.querySelector(".shelf-list li [title]")?.title === path, path);
    const drag = await row.locator("[data-download-drag]").boundingBox();
    await page.mouse.move(drag.x + 12, drag.y + drag.height / 2);
    await page.mouse.down();
    await page.mouse.move(drag.x + 24, drag.y + drag.height / 2);
    await page.mouse.up();
    assert.deepEqual(await page.evaluate(() => window.v19.actions), [{ action: "open", path }, { action: "drag", path }]);
    await close();
  }

  {
    const { page, close } = await openPage("idle");
    await page.locator(".idle-button").press("Enter");
    await page.locator('[data-pillar=system]').click();
    await page.locator("#tab-control").click();
    const button = page.locator("[data-mirror-toggle]");
    await button.click();
    await page.waitForFunction(() => window.v19.camera.length === 1);
    await page.evaluate(() => window.v19.camera[0].grant());
    const preview = page.locator(".quick-mirror video");
    await preview.waitFor({ state: "visible" });
    assert.ok(await preview.evaluate(node => !!node.srcObject));
    await page.locator("[data-live-kind=camera]").waitFor({ state: "visible" });
    await page.locator("body").press("Escape");
    assert.deepEqual(await page.evaluate(() => ({
      options: window.v19.camera[0].options,
      tracks: window.v19.camera[0].tracks.map(track => track.readyState),
    })), { options: { video: true }, tracks: ["ended"] });
    assert.equal(await page.locator("[data-live-kind=camera]").count(), 0);

    await page.locator(".idle-button").press("Enter");
    await page.locator('[data-pillar=system]').click();
    await page.locator("#tab-control").click();
    await button.click();
    await page.waitForFunction(() => window.v19.camera.length === 2);
    await page.locator("body").press("Escape");
    await page.evaluate(() => window.v19.camera[1].grant());
    await page.waitForFunction(() => window.v19.camera[1].tracks.every(track => track.readyState === "ended"));
    assert.equal(await preview.count(), 0);
    await close();
  }

  {
    const { page, close } = await openPage("idle");
    const charge = (charging, batteryPct) => page.evaluate(detail => {
      window.dispatchEvent(new CustomEvent("glass-island:mock-charge", { detail }));
    }, { charging, batteryPct });
    const chip = page.locator(".charge-chip");
    await charge(true, 83);
    await chip.waitFor({ state: "visible" });
    assert.match(await chip.textContent(), /Mengisi daya83\s*%/);
    await charge(true, 89);
    await page.waitForFunction(() => document.querySelector(".charge-chip strong")?.textContent.includes("89"));
    await charge(true, 100);
    assert.match(await chip.textContent(), /Daya penuh100\s*%/);
    await charge(false, 100);
    assert.match(await chip.textContent(), /Baterai tercabut100\s*%/);
    await contrast(chip);
    await close();
  }
  assert.equal(passed, 6);
  const audit = await auditNotch(openPage, send, contrast);
  console.log(JSON.stringify({ scenarios: passed, defaultLayout: expectedLayout, gates: audit, minimumContrast: Number(Math.min(...ratios).toFixed(2)) }, null, 2));
} finally {
  await browser.close();
}
