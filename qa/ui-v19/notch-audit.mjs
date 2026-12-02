import assert from "node:assert/strict";
import { mkdir, writeFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";

const shots = new URL("shots/", import.meta.url);
const overlay = "#island";
const notch = { layoutMode: "macbook-notch" };
const open = (page, state) => page.waitForFunction(state => document.querySelector("#island")?.dataset.view === state, state);

async function size(page, width, height) {
  await page.waitForFunction(([width, height]) => {
    const rect = document.querySelector("#island").getBoundingClientRect();
    return Math.abs(rect.width - width) < .05 && Math.abs(rect.height - height) < .05;
  }, [width, height]);
}

async function capture(page, name, theme) {
  await page.evaluate(async theme => {
    document.documentElement.dataset.wallpaper = theme;
    await document.fonts.ready;
  }, theme);
  const bounds = await page.locator(overlay).boundingBox();
  await page.screenshot({
    path: fileURLToPath(new URL(name + ".png", shots)),
    clip: { x: 0, y: 0, width: 760, height: Math.min(460, Math.ceil(bounds.height) + 44) },
  });
}

async function parallelOffset(page) {
  return page.evaluate(() => {
    const island = document.querySelector("#island");
    const outer = document.createElementNS("http://www.w3.org/2000/svg", "path");
    outer.setAttribute("d", island.querySelector(".body-glass").getAttribute("d").replace(/ Z$/, ""));
    const length = outer.getTotalLength();
    const perimeter = Array.from({ length: 801 }, (_, i) => outer.getPointAtLength(length * i / 800));
    const distance = (point, a, b) => {
      const dx = b.x - a.x;
      const dy = b.y - a.y;
      const t = Math.max(0, Math.min(1, ((point.x - a.x) * dx + (point.y - a.y) * dy) / (dx * dx + dy * dy)));
      return Math.hypot(point.x - (a.x + t * dx), point.y - (a.y + t * dy));
    };
    return [".notch-border", ".notch-highlight", ".notch-accent"].map((selector, index) => {
      const expected = [.8, 2.4, 4.4][index];
      const path = island.querySelector(selector);
      const length = path.getTotalLength();
      let error = 0;
      for (let i = 0; i <= 240; i++) {
        const point = path.getPointAtLength(length * i / 240);
        let nearest = Infinity;
        for (let j = 1; j < perimeter.length; j++) nearest = Math.min(nearest, distance(point, perimeter[j - 1], perimeter[j]));
        error = Math.max(error, Math.abs(nearest - expected));
      }
      return error;
    });
  });
}

async function concentric(page, pair) {
  return page.evaluate(([outer, inner]) => {
    const center = selector => {
      const { x, y, width, height } = document.querySelector(selector).getBoundingClientRect();
      return [x + width / 2, y + height / 2];
    };
    const [x, y] = center(outer);
    const [a, b] = center(inner);
    return Math.hypot(a - x, b - y);
  }, pair);
}

async function auditTargets(page, controls) {
  const result = await page.evaluate(controls => {
    const elements = [...document.querySelectorAll(controls)];
    const tasks = elements.flatMap(element => {
      const rect = element.getBoundingClientRect();
      if (rect.width === 0 || rect.height === 0 || getComputedStyle(element).visibility === "hidden") return [];
      const label = element.getAttribute("aria-label") || element.textContent.trim() || element.className;
      const clipped = { left: rect.left, right: rect.right, top: rect.top, bottom: rect.bottom };
      for (let parent = element.parentElement; parent; parent = parent.parentElement) {
        const style = getComputedStyle(parent);
        const bounds = parent.getBoundingClientRect();
        if (style.overflowX !== "visible") {
          clipped.left = Math.max(bounds.left, clipped.left);
          clipped.right = Math.min(bounds.right, clipped.right);
        }
        if (style.overflowY !== "visible") {
          clipped.top = Math.max(bounds.top, clipped.top);
          clipped.bottom = Math.min(bounds.bottom, clipped.bottom);
        }
      }
      if (clipped.left >= clipped.right || clipped.top >= clipped.bottom) return [];
      return [{ label, rect, clipped, control: element.matches("button, input, select") }];
    });
    const small = tasks.filter(({ control, rect }) => control && (rect.width < 24 - .1 || rect.height < 24 - .1)).map(({ label, rect }) => [label, rect.width, rect.height]);
    const overlaps = [];
    for (const [i, a] of tasks.entries()) for (const b of tasks.slice(i + 1)) {
      if (Math.min(a.clipped.right, b.clipped.right) - Math.max(a.clipped.left, b.clipped.left) > .1
          && Math.min(a.clipped.bottom, b.clipped.bottom) - Math.max(a.clipped.top, b.clipped.top) > .1) {
        overlaps.push([a.label, b.label]);
      }
    }
    const blurry = [...document.querySelectorAll("#island *")].filter(el => getComputedStyle(el).backdropFilter !== "none");
    return { small, overlaps, blurOverContent: blurry.some(el => !el.matches(".notch-backdrop")), count: tasks.length };
  }, controls);
  assert.deepEqual(result.small, [], "24×24 targets");
  assert.deepEqual(result.overlaps, [], "overlapping targets or media text");
  assert.equal(result.blurOverContent, false, "sharp content on a separate layer");
  return result.count;
}

function dispatch(page, name, detail) {
  return page.evaluate(({ name, detail }) => window.dispatchEvent(new CustomEvent("glass-island:mock-" + name, { detail })), { name, detail });
}

export async function auditNotch(openPage, send, contrast) {
  await mkdir(shots, { recursive: true });
  let maxParallel = 0;
  let maxCenter = 0;
  let targets = 0;
  const geometry = async page => {
    const error = Math.max(...await parallelOffset(page));
    assert.ok(error <= .45, "parallel contours: " + error + " px");
    maxParallel = Math.max(maxParallel, error);
  };
  const centered = async (page, ...pairs) => {
    for (const pair of pairs) {
      const error = await concentric(page, pair);
      assert.ok(error <= .5, pair.join(" / ") + ": " + error + " px");
      maxCenter = Math.max(maxCenter, error);
    }
  };
  const accent = (page, color) => page.waitForFunction(color => {
    const value = document.querySelector("#island").style.getPropertyValue("--glow");
    return value.toLowerCase() === color || value.replaceAll(" ", "") === color;
  }, color);

  for (const [theme, language] of [["dark", "id"], ["light", "en"]]) {
    {
      const { page, close } = await openPage("idle", { theme, language, appearance: notch });
      await open(page, "idle");
      await size(page, 184, 30);
      const island = page.locator(overlay);
      assert.equal(await island.getAttribute("data-layout-mode"), "macbook-notch");
      assert.equal(await island.locator(".notch-backdrop").evaluate(el => getComputedStyle(el).backgroundColor), "rgb(0, 0, 0)");
      await geometry(page);
      assert.equal(await page.locator(".notch-camera").count(), 0, "lensa kamera palsu tidak boleh ada");
      await centered(page, [".idle-button", ".notch-indicator"]);
      await contrast(page.locator(".notch-indicator"), page.locator(".notch-backdrop"));
      targets += await auditTargets(page, ".idle-button");
      await capture(page, "idle-" + theme, theme);

      let regionCalls = 0;
      page.on("console", message => { if (message.type() === "debug" && message.text().startsWith("island_shape")) regionCalls++; });
      await page.waitForTimeout(1100);
      assert.equal(regionCalls, 0, "idle region stays stable");
      await send(page, "hud", { kind: "volume", value: 31 });
      await size(page, 280, 72);
      const level = page.locator("[data-hud-level]");
      const scale = locator => locator.evaluate(node => new DOMMatrixReadOnly(getComputedStyle(node).transform).a);
      const before = await scale(level);
      await send(page, "hud", { kind: "brightness", value: 73 });
      await page.waitForFunction(() => new DOMMatrixReadOnly(getComputedStyle(document.querySelector("[data-hud-level]")).transform).a > .71);
      assert.ok(await scale(level) - before > .35);
      assert.match(await level.evaluate(node => getComputedStyle(node).backgroundImage), /gradient/);
      await send(page, "deviceConnection", { name: "Studio headset", kind: "bluetooth", batteryPct: 74, connected: true });
      await size(page, 280, 114);
      await contrast(page.locator(".status-hud"));
      await contrast(page.locator(".status-device small"), page.locator(".status-device"));
      await geometry(page);
      await capture(page, "hud-" + theme, theme);
      await send(page, "hud", { kind: "mute", active: true });
      await page.waitForFunction(() => document.querySelector(".status-hud [data-hud-icon]").dataset.icon === "mute");
      await send(page, "hud", { kind: "capslock", active: true });
      await page.waitForFunction(() => document.querySelector(".status-hud [data-hud-label]").textContent.includes("Caps"));
      await page.locator(".status-device").waitFor({ state: "hidden" });
      await dispatch(page, "charge", { charging: true, batteryPct: 83 });
      await open(page, "charge");
      await size(page, 280, 54);
      await contrast(page.locator(".charge-chip"));
      await page.waitForFunction(() => {
        const chip = document.querySelector(".charge-chip");
        return chip && getComputedStyle(chip).opacity === "1";
      });
      await capture(page, "charging-" + theme, theme);
      await close();
    }

    {
      const density = theme === "dark" ? "clean" : "dense";
      const { page, close } = await openPage("hover", { theme, language, appearance: { ...notch, bowlDensity: density } });
      await size(page, 460, density === "clean" ? 160 : 244);
      const [toolbar, overview, shortcuts] = await Promise.all(
        [".notch-toolbar", ".bowl-overview", ".notch-shortcuts"].map(selector => page.locator(selector).boundingBox()));
      assert.ok(toolbar.y + toolbar.height <= overview.y && overview.y + overview.height <= shortcuts.y,
        "overview sits between the toolbar and shortcut rows");
      assert.equal(shortcuts.height, 28);
      await geometry(page);
      targets += await auditTargets(page, ".notch-overview button");
      assert.equal(await page.locator(".notch-shortcuts button").count(), 5);
      await contrast(page.locator(".notch-shortcuts button").first());
      await capture(page, "hover-" + theme, theme);

      await page.locator(".notch-shortcuts [data-open-downloads]").click();
      await page.locator("[data-downloads]").waitFor();
      await page.waitForTimeout(360);
      await geometry(page);
      targets += await auditTargets(page, ".panel-header button");
      assert.equal(await page.locator(".pillar-nav button").count(), 5);
      await contrast(page.locator(".pillar-nav button[aria-pressed=true]"));
      await capture(page, "detail-" + theme, theme);
      await page.keyboard.press("Control+k");
      await page.locator("[data-quick-jump-input]").waitFor();
      await page.keyboard.press("Escape");
      await page.keyboard.press("Escape");
      await size(page, 184, 30);
      const paths = ["C:\\Fixture\\Sample.png"];
      await dispatch(page, "drop", { type: "enter", paths, position: { x: 380, y: 12 } });
      await open(page, "drop");
      assert.deepEqual(await page.locator("[data-drop-target]").evaluateAll(els => els.map(el => el.dataset.dropTarget)), ["shelf", "convert", "compress"]);
      await geometry(page);
      await capture(page, "drop-" + theme, theme);
      const shelf = await page.locator("[data-drop-target=shelf]").boundingBox();
      await dispatch(page, "drop", { type: "drop", paths, position: { x: shelf.x + 20, y: shelf.y + 20 } });
      await page.waitForFunction(() => document.querySelector(".shelf-list")?.textContent.includes("Sample.png"));
      await close();
    }

    {
      const { page, close } = await openPage("hover-music", { theme, language, appearance: notch });
      await size(page, 460, 160);
      const disc = page.locator(".notch-disc");
      await geometry(page);
      await centered(page, [".notch-record", ".notch-disc .cover"], [".notch-disc .cover", ".notch-spindle"],
        [".notch-media [data-action=play_pause]", ".notch-media [data-action=play_pause] svg"]);
      targets += await auditTargets(page, ".notch-overview button, .notch-media input, .notch-media .track-title");
      await contrast(page.locator(".notch-media .track-title"), page.locator(".bowl-overview"));
      assert.equal(await page.locator(".notch-album img").evaluate(img => getComputedStyle(img).objectFit), "contain");
      const transform = () => disc.evaluate(el => getComputedStyle(el).transform);
      const start = await transform();
      await page.waitForFunction(transform => getComputedStyle(document.querySelector(".notch-disc")).transform !== transform, start);
      assert.match(await page.locator(".notch-reflection").evaluate(el => getComputedStyle(el).backgroundImage), /gradient/);
      await accent(page, "#4ce598");
      assert.equal(await page.locator(".notch-accent").evaluate(el => getComputedStyle(el).stroke), "rgb(76, 229, 152)");
      await capture(page, "music-" + theme, theme);
      await page.locator(".notch-media [data-action=play_pause]").click();
      await page.waitForFunction(() => document.querySelector(".notch-media").dataset.playing === "false");
      assert.equal(await disc.evaluate(el => getComputedStyle(el).animationPlayState), "paused");
      await disc.evaluate(el => el.getAnimations()[0].ready);
      const paused = await transform();
      await page.waitForTimeout(160);
      assert.equal(await transform(), paused, "pause retains the angle");
      await page.locator(".notch-media [data-action=play_pause]").click();
      await page.keyboard.press("Escape");
      await size(page, 316, 32);
      assert.equal(await page.locator(".notch-camera").count(), 0, "lensa kamera palsu tidak boleh ada saat Live Wings");
      await centered(page, [".status-live [data-live-kind=music]", ".status-live img"], [".idle-button", ".notch-indicator"]);
      await page.locator(".status-live img").evaluate(img => { window.v19.wingArt = img; });
      await send(page, "privacy", { cameraActive: true, micActive: true, cameraApp: "Call", micApp: "Call" });
      await send(page, "downloads", { active: [{ name: "Fixture.txt", path: "C:\\Fixture\\Fixture.txt", bytes: 4200, rateBps: 1700, finished: false }] });
      await size(page, 356, 32);
      assert.equal(await page.locator(".status-live img").evaluate(img => img === window.v19.wingArt), true,
        "adding a second activity preserves the spinning artwork");
      await geometry(page);
      targets += await auditTargets(page, ".status-live button, .notch-indicator, .notch-wing-right [data-live-kind]");
      await capture(page, "wings-" + theme, theme);

      await dispatch(page, "notify", { id: "v19-fixture", appName: "Fixture", title: "Incoming message", body: "Cover accent fixture", appIcon: null, time: Date.now() });
      await open(page, "live");
      assert.equal(await page.locator(overlay).getAttribute("data-glow-state"), "notif");
      await page.keyboard.press("Escape");
      await open(page, "idle");
      await accent(page, "#4ce598");
      await dispatch(page, "guard-alert", { kind: "site", app: "browser.exe", match: "blocked.test", at: Date.now() });
      await page.waitForFunction(() => document.querySelector("#island").dataset.glowState === "violation");
      await accent(page, "#ff453a");
      await close();
    }
  }

  {
    const { page, close } = await openPage("hover-music", { reducedMotion: "reduce", appearance: { ...notch, notchStyle: "liquid-glass" } });
    await size(page, 460, 160);
    const view = page.locator(".notch-disc");
    assert.equal(await view.evaluate(el => getComputedStyle(el).animationName), "none");
    assert.notEqual(await page.locator(".notch-backdrop").evaluate(el => getComputedStyle(el).backdropFilter), "none");
    targets += await auditTargets(page, ".notch-overview button, .notch-media input");
    await send(page, "hud", { kind: "volume", value: 45 });
    await size(page, 460, 202);
    assert.equal(await page.locator("[data-hud-level]").evaluate(el => getComputedStyle(el).transitionDuration), "0s");
    await capture(page, "glass-expanded-hud", "dark");
    await close();
  }

  {
    const { page, close } = await openPage("settings", { appearance: { bowlStyle: "titanium", position: "left-center" } });
    await page.locator('[data-tab=appearance]').click();
    const island = page.locator(overlay);
    const mode = page.locator("select[name=layoutMode]");
    const material = page.locator("select[name=notchStyle]");
    const indicator = page.locator("select[name=notchIdleIndicator]");
    assert.equal(await material.isVisible(), false);
    assert.equal(await indicator.isVisible(), false);
    await mode.selectOption("macbook-notch");
    assert.equal(await island.getAttribute("data-bowl-style"), "apple-notch");
    assert.equal(await indicator.isVisible(), true);
    assert.equal(await island.getAttribute("data-position"), "top-left");
    assert.equal(await page.locator("select[name=bowlStyle]").isVisible(), false);
    await material.selectOption("titanium");
    assert.equal(await island.getAttribute("data-bowl-style"), "titanium");
    await indicator.selectOption("system");
    assert.equal(await island.getAttribute("data-notch-indicator"), "system");
    await page.keyboard.press("Escape");
    await open(page, "idle");
    assert.equal(await island.getAttribute("data-layout-mode"), "bowl");
    assert.equal(await island.getAttribute("data-position"), "left-center");
    await page.reload();
    await page.locator('[data-tab=appearance]').click();
    await mode.selectOption("macbook-notch");
    await material.selectOption("liquid-glass");
    await indicator.selectOption("clock-weather");
    await page.locator(".save-button").click();
    await page.waitForFunction(() => JSON.parse(localStorage.getItem("glass-island:mock-settings")).appearance.layoutMode === "macbook-notch");
    await page.reload();
    await page.locator('[data-tab=appearance]').click();
    assert.equal(await mode.inputValue(), "macbook-notch");
    assert.equal(await material.inputValue(), "liquid-glass");
    assert.equal(await indicator.inputValue(), "clock-weather");
    assert.equal(await island.getAttribute("data-bowl-style"), "liquid-glass");
    assert.equal(await island.getAttribute("data-notch-indicator"), "clock-weather");
    await page.waitForFunction(() => {
      const save = document.querySelector(".save-button").getBoundingClientRect();
      return document.elementFromPoint(save.x + save.width / 2, save.bottom - 2)?.closest(".save-button");
    });
    await capture(page, "settings-preview", "dark");
    await close();
  }

  {
    const { page, close } = await openPage("hover-music", { appearance: { layoutMode: "bowl" } });
    await page.locator(".media-compact").waitFor();
    await page.waitForTimeout(360);
    await capture(page, "bowl-reference", "dark");
    await close();
  }

  const results = {
    parallelContoursPx: Number(maxParallel.toFixed(4)),
    concentricCentersPx: Number(maxCenter.toFixed(4)),
    motion: "playing, paused, animated HUD and reduced motion",
    targets: { measured: targets, overlaps: 0, minSizePx: 24, blurOverContent: 0 },
    color: "artwork over app and passive unread, live notification and Guard take priority",
  };
  await writeFile(new URL("verification.json", shots), JSON.stringify(results, null, 2) + "\n");
  return results;
}
