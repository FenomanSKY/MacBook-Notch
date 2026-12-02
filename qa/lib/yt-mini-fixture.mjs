import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { inLanguage, serveDist } from "./launch.mjs";

function fakeSdk() {
  window.YT = {
    Player: class {
      constructor(frame, { events }) {
        this.frame = frame;
        this.events = events;
        if (location.search === "?timeout") return;
        if (frame.src.includes("youtube-nocookie.com")) {
          // [Claude 2026-11-30] Error setelah iframe termuat: dengan timer 25 ms iframe bisa diganti sebelum
          // permintaannya keluar (flake saat mesin sibuk, host nocookie tidak tercatat).
          frame.addEventListener("load", () => events.onError({ target: this, data: 153 }), { once: true });
        } else {
          setTimeout(() => events.onReady({ target: this }), 25);
        }
      }
      mute() { this.muted = true; }
      isMuted() { return this.muted === true; }
      setVolume(value) { this.volume = value; }
      getVolume() { return this.volume; }
      playVideo() { this.events.onStateChange({ target: this, data: 1 }); }
      pauseVideo() { this.events.onStateChange({ target: this, data: 2 }); }
      destroy() { this.frame.remove(); }
    },
  };
  window.onYouTubeIframeAPIReady();
}

function mockMiniIpc(language) {
  let next = 0;
  const callbacks = new Map();
  const listeners = new Map();
  const reports = [];
  const token = 11;
  window.__FOCUS_YT__ = { id: "3fnor9SW55U", title: "Lofi chill", token, volume: 35, alwaysOnTop: true, mute: true };
  function dispatch(event, payload) {
    callbacks.get(listeners.get(event))?.({ event, id: 1, payload });
  }
  const send = (action, volume) => dispatch("focus-yt-control", { token, action, volume });
  window.__qaMini = { send, reports, dispatch };
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "yt-mini" } },
    transformCallback(handler) { callbacks.set(++next, handler); return next; },
    async invoke(command, args) {
      if (command === "get_language") return language;
      if (command === "plugin:event|listen") {
        listeners.set(args.event, args.handler);
        return args.handler;
      }
      if (command === "plugin:event|emit_to") {
        reports.push(args.payload);
        if (args.payload.state === "connected") queueMicrotask(() => send("start", 35));
      }
      if (command === "plugin:window|close") window.__qaMini.closed = true;
    },
  };
}

export async function verifyMini(context) {
  const page = await context.newPage();
  try {
    await page.setViewportSize({ width: 200, height: 232 });
    await serveDist(page);
    const html = await readFile("dist/yt-mini.html", "utf8");
    await page.route("http://gi.test/yt-mini.html*", route => route.fulfill({ body: html, contentType: "text/html" }));
    await page.route("https://www.youtube.com/iframe_api", route => route.fulfill({
      body: "(" + fakeSdk.toString() + ")()",
      contentType: "text/javascript",
    }));
    const hosts = [];
    await page.route(/https:\/\/www\.youtube(?:-nocookie)?\.com\/embed\//, route => {
      const url = new URL(route.request().url());
      hosts.push(url.hostname);
      assert.equal(url.searchParams.get("enablejsapi"), "1");
      assert.equal(url.searchParams.get("origin"), "http://gi.test");
      return route.fulfill({ body: "<title>Fixture iframe YouTube</title>", contentType: "text/html" });
    });
    await page.addInitScript(mockMiniIpc, process.env.GI_LANGUAGE || "id");
    await page.goto("http://gi.test/yt-mini.html");
    await page.locator('body[data-player-state="1"]').waitFor({ state: "attached" });
    const iframe = page.locator("iframe");
    const { width, height } = await iframe.boundingBox();
    assert.deepEqual([width, height], [200, 200]);
    assert.deepEqual(hosts, ["www.youtube-nocookie.com", "www.youtube.com"]);
    assert.deepEqual(await page.evaluate(() => window.__focusYtQa?.()), { muted: true, volume: 35 });
    await page.evaluate(() => window.__qaMini.send("volume", 17));
    assert.deepEqual(await page.evaluate(() => window.__focusYtQa?.()), { muted: true, volume: 17 });
    await page.getByRole("button", { name: inLanguage("Always on top", "Selalu di atas") }).click();
    assert.equal(await page.getByRole("button", { name: inLanguage("Always on top", "Selalu di atas") }).getAttribute("aria-pressed"), "false");
    await page.evaluate(() => window.__qaMini.dispatch("tauri://move", { x: 210, y: 180 }));
    await page.waitForFunction(() => window.__qaMini.reports.some(event => event.position?.x === 210));
    await page.getByRole("button", { name: inLanguage("Close player", "Tutup pemutar") }).click();
    await page.waitForFunction(() => window.__qaMini.closed === true);
    await page.clock.install();
    await page.goto("http://gi.test/yt-mini.html?timeout");
    await iframe.waitFor();
    await page.clock.runFor(10_010);
    assert.equal(await page.locator("body").getAttribute("data-state"), "error");
  } finally {
    await page.close();
  }
}
