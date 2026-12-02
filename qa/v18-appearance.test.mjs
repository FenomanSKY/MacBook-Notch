// [Diubah oleh Gemini - 2026-12-01] Uji unit kontrak V18 + regresi bug user:
// 1) 3 material mangkok, kepadatan, 5 pilar detail
// 2) Warna garis bloom mengikuti warna sampul lagu (accentColor), tidak ditimpa unread pasif, tanpa spektrum equalizer vertikal
// 3) Lengkungan garis durasi mangkok paralel konstan terhadap tepi luar mangkok dari ujung kiri ke ujung kanan
import assert from "node:assert/strict";
import { test } from "node:test";
import { build } from "esbuild";
import { glowColor, normalizeAppearance, normalizeBowlDensity, normalizeBowlStyle, resolveBloomSignal } from "../src/appearance.ts";
import { defaultSettings } from "../src/default-settings.ts";

const { outputFiles: [panelBundle] } = await build({
  stdin: { contents: "export { pillarFor, pillars, pillarTabs, tabs } from './src/panel';", resolveDir: process.cwd() },
  bundle: true, format: "esm", platform: "node", write: false,
});
const { pillarFor, pillars, pillarTabs, tabs } = await import(
  "data:text/javascript;base64," + Buffer.from(panelBundle.contents).toString("base64")
);

const { outputFiles: [shapeBundle] } = await build({
  stdin: { contents: "export * as shape from './src/shape';", resolveDir: process.cwd() },
  bundle: true, format: "esm", platform: "node", write: false,
});
// `shape.ts` membaca matchMedia di tingkat modul saat dimuat di Node.
globalThis.matchMedia ??= () => ({ matches: false, addEventListener() {}, removeEventListener() {} });
const { shape } = await import(
  "data:text/javascript;base64," + Buffer.from(shapeBundle.contents).toString("base64")
);

const spotifyPlaying = {
  sourceAppId: "Spotify.exe",
  sourceName: "Spotify",
  sourceKind: "spotify",
  title: "Track",
  artist: "Artist",
  album: "Album",
  thumbnail: null,
  accentColor: null,
  status: "playing",
  positionMs: 30_000,
  durationMs: 180_000,
  updatedAt: 0,
  canPlayPause: true,
  canNext: true,
  canPrev: true,
  canSeek: true,
  shuffle: null,
  repeat: null,
  canShuffle: false,
  canRepeat: false,
};

test("defaultSettings memilih Notch Liquid Glass + Clean + garis bloom glowline", () => {
  const { appearance } = defaultSettings();
  assert.equal(appearance.bowlStyle, "liquid-glass");
  assert.equal(appearance.bowlDensity, "clean");
  assert.equal(appearance.idleStyle, "glowline");
});

test("normalizeBowlStyle dan normalizeBowlDensity fallback aman untuk nilai lama/asing", () => {
  assert.equal(normalizeBowlStyle("liquid-glass"), "liquid-glass");
  assert.equal(normalizeBowlStyle("apple-notch"), "apple-notch");
  assert.equal(normalizeBowlStyle("titanium"), "titanium");
  assert.equal(normalizeBowlStyle("unknown"), "liquid-glass");
  assert.equal(normalizeBowlStyle(undefined), "liquid-glass");

  assert.equal(normalizeBowlDensity("clean"), "clean");
  assert.equal(normalizeBowlDensity("dense"), "dense");
  assert.equal(normalizeBowlDensity("full"), "clean");
  assert.equal(normalizeBowlDensity(undefined), "clean");

  const normalized = normalizeAppearance({ ...defaultSettings().appearance, bowlStyle: "titanium", bowlDensity: "dense" });
  assert.equal(normalized.bowlStyle, "titanium");
  assert.equal(normalized.bowlDensity, "dense");
});

test("warna garis bloom dan glowColor memprioritaskan warna sampul lagu (accentColor) sebelum warna aplikasi", () => {
  const goldenTrack = { ...spotifyPlaying, sourceKind: "youtube", accentColor: "#E8A63A" };
  assert.equal(glowColor(null, goldenTrack, null), "#E8A63A");

  const base = { custom: null, media: goldenTrack, system: { batteryPct: 80, charging: true } };
  const sig = resolveBloomSignal(base);
  assert.equal(sig.state, "music");
  assert.equal(sig.color, "#E8A63A");
  assert.equal(sig.beatReactive, true);

  // Cover gelap keabu-abuan jatuh balik ke warna sumber aplikasi (Spotify hijau), bukan hitam tak terlihat.
  const darkGrayCover = { ...spotifyPlaying, accentColor: "#302F35" };
  assert.equal(glowColor(null, darkGrayCover, null), "#1DB954");
});

test("resolveBloomSignal memprioritaskan musik aktif di atas unread notifikasi pasif, sementara toast langsung & pelanggaran tetap menang", () => {
  const base = { custom: null, media: null, system: { batteryPct: 80, charging: true } };

  assert.deepEqual(resolveBloomSignal(base), { state: "idle", color: "#c5ddfa", beatReactive: false });

  const lowBat = resolveBloomSignal({ ...base, system: { batteryPct: 12, charging: false } });
  assert.deepEqual(lowBat, { state: "low-battery", color: "#FFC06C", beatReactive: false });

  const task = resolveBloomSignal({ ...base, system: { batteryPct: 12, charging: false }, pendingTasks: 3 });
  assert.deepEqual(task, { state: "task", color: "#34D399", beatReactive: false });

  const focus = resolveBloomSignal({ ...base, pendingTasks: 3, focusActive: true });
  assert.deepEqual(focus, { state: "focus", color: "#F59E0B", beatReactive: false });

  // Unread notifikasi pasif tampil saat tidak ada musik diputar.
  const unreadOnly = resolveBloomSignal({ ...base, focusActive: true, unreadNotificationColor: "#38BDF8" });
  assert.deepEqual(unreadOnly, { state: "notif", color: "#38BDF8", beatReactive: false });

  // Saat musik aktif diputar, warna sampul lagu menang atas unread pasif (mis. 12 notif belum dibaca).
  const playingTrack = { ...spotifyPlaying, accentColor: "#E8A63A" };
  const musicOverUnread = resolveBloomSignal({ ...base, unreadNotificationColor: "#38BDF8", media: playingTrack });
  assert.deepEqual(musicOverUnread, { state: "music", color: "#E8A63A", beatReactive: true });

  // Musik dijeda tanpa unread tetap pakai warna sampul lagu, beatReactive=false.
  const musicPause = resolveBloomSignal({ ...base, media: { ...playingTrack, status: "paused" } });
  assert.deepEqual(musicPause, { state: "music", color: "#E8A63A", beatReactive: false });

  // Toast notifikasi langsung atau pengingat aktif tetap tampil di atas musik.
  const reminder = resolveBloomSignal({ ...base, media: playingTrack, reminderColor: "#38BDF8" });
  assert.deepEqual(reminder, { state: "reminder", color: "#38BDF8", beatReactive: true });

  const liveNotif = resolveBloomSignal({ ...base, reminderColor: "#38BDF8", notificationColor: "#25D366" });
  assert.deepEqual(liveNotif, { state: "notif", color: "#25D366", beatReactive: false });

  const violation = resolveBloomSignal({ ...base, notificationColor: "#25D366", violation: true, media: playingTrack });
  assert.deepEqual(violation, { state: "violation", color: "#FF453A", beatReactive: true });

  const custom = resolveBloomSignal({ ...base, custom: "#00AAFF", media: playingTrack });
  assert.deepEqual(custom, { state: "music", color: "#00AAFF", beatReactive: true });
});

test("lengkung garis durasi mangkok sejajar dengan jarak konstan dari tepi luar mangkok dari ujung ke ujung", () => {
  assert.equal(typeof shape.bowlArcGeometry, "function", "shape.ts harus mengekspor bowlArcGeometry untuk lengkung paralel");
  for (const [w, h] of [[440, 178], [440, 214], [520, 220]]) {
    const inset = 8;
    const { rimSamples, arcSamples } = shape.bowlArcGeometry(w, h, inset);
    assert.ok(arcSamples.length >= 40, "sampel lengkung durasi terlalu sedikit");
    // Simetri kiri-kanan sempurna.
    const first = arcSamples[0];
    const last = arcSamples[arcSamples.length - 1];
    assert.ok(Math.abs(first[0] + last[0] - w) < 0.05, `ujung kiri/kanan tidak simetris: ${first[0]} vs ${last[0]}`);
    assert.ok(Math.abs(first[1] - last[1]) < 0.05, `tinggi ujung kiri/kanan tidak sama: ${first[1]} vs ${last[1]}`);
    // Titik tengah bawah tepat berada di x = w/2 dan jarak = inset dari dasar mangkok.
    const mid = arcSamples[Math.floor(arcSamples.length / 2)];
    const bottom = Math.max(1.4, h - 1.5);
    assert.ok(Math.abs(mid[0] - w / 2) < 0.25, `tengah bawah melenceng: ${mid[0]} != ${w / 2}`);
    assert.ok(Math.abs((bottom - mid[1]) - inset) < 0.35, `jarak bawah tidak sama dengan inset: ${bottom - mid[1]} vs ${inset}`);
    // Jarak minimum setiap titik lengkung ke tepi luar mangkok harus konstan = inset (±0.45 px) dari ujung ke ujung.
    const gaps = arcSamples.map(([ax, ay]) =>
      Math.min(...rimSamples.map(([rx, ry]) => Math.hypot(ax - rx, ay - ry)))
    );
    const minGap = Math.min(...gaps);
    const maxGap = Math.max(...gaps);
    assert.ok(Math.abs(minGap - inset) < 0.45 && Math.abs(maxGap - inset) < 0.45,
      `jarak garis durasi ke bibir mangkok tidak seragam pada ${w}x${h}: min=${minGap.toFixed(2)} max=${maxGap.toFixed(2)} (target ${inset})`);
  }
});

test("navigasi 5 pilar mencakup seluruh 17 fitur detail non-pengaturan", () => {
  assert.equal(pillars.length, 5);
  const nonSettings = tabs.map(t => t.key).filter(k => k !== "settings");
  for (const key of nonSettings) {
    assert.ok(pillarFor(key), `tab ${key} harus masuk salah satu dari 5 pilar`);
  }
  assert.deepEqual(pillarTabs("now", ["home", "music", "control", "device"]), ["home", "music", "control"]);
  assert.deepEqual(pillarTabs("files", ["file", "convert", "compress"]), ["file", "convert", "compress"]);
});
