import assert from "node:assert/strict";
import { test } from "node:test";
import { CameraSession, chargeStatus, devicePresentation, hudPresentation, placeStatus, resolveLiveStatus } from "../src/live-status.ts";

const privacy = { cameraActive: false, micActive: false };
const idle = { media: null, focus: { running: false, time: "00:00" }, voiceActive: false, reminder: null, downloads: { active: [] }, privacy, mirrorActive: false };
const item = { name: "report.pdf", path: "D:/Downloads/report.pdf", bytes: 10000, rateBps: 500, finished: false };

test("live status includes concurrent activities and merges local camera state", () => {
  assert.deepEqual(resolveLiveStatus({
    ...idle, media: { status: "playing", title: "Track", thumbnail: "data:image/png;base64,AAAA" },
    focus: { running: true, time: "01:00" }, voiceActive: true, reminder: "Break",
    downloads: { active: [item, { ...item, finished: true }] }, mirrorActive: true,
    privacy: { ...privacy, micActive: true, micApp: "Meeting.exe" },
  }), [
    { kind: "music", title: "Track", thumbnail: "data:image/png;base64,AAAA" },
    { kind: "focus", time: "01:00" }, { kind: "dictation" },
    { kind: "reminder", title: "Break" }, { kind: "download", count: 1, rateBps: 500 },
    { kind: "camera" }, { kind: "microphone", app: "Meeting.exe" },
  ]);
  assert.deepEqual(resolveLiveStatus({ ...idle, media: { status: "paused" }, downloads: { active: [{ ...item, finished: true }] } }), []);
});

test("hardware HUD links to localized labels and clamps levels", () => {
  assert.deepEqual(hudPresentation({ kind: "volume", value: 120 }), { label: "master_volume", icon: "volume", percent: 100 });
  assert.deepEqual(hudPresentation({ kind: "brightness", value: 0 }), { label: "brightness", icon: "sun", percent: 0 });
  assert.deepEqual(hudPresentation({ kind: "mute", active: true, value: 44 }), { label: "hud_muted", icon: "mute" });
  assert.deepEqual(hudPresentation({ kind: "capslock", active: false }), { label: "hud_caps_off", icon: "capslock" });
});

test("connection presentation accepts driver battery zero and omits missing battery", () => {
  assert.deepEqual(devicePresentation({ name: "Headset", kind: "bluetooth", batteryPct: 0, connected: true }),
    { icon: "bluetooth", label: "device_connected", battery: 0 });
  assert.deepEqual(devicePresentation({ name: "Mic", kind: "audio", connected: false }),
    { icon: "headphones", label: "device_disconnected" });
});

test("charging, full and unplugged use distinct labels while unknown stays quiet", () => {
  assert.equal(chargeStatus({ charging: true, batteryPct: 100 }), "full");
  assert.equal(chargeStatus({ charging: true, batteryPct: 99 }), "charging");
  assert.equal(chargeStatus({ charging: false, batteryPct: 100 }), "unplugged");
  assert.equal(chargeStatus({ charging: null, batteryPct: null }), null);
});

test("status pills follow the line and stay inside the bottom and side edges", () => {
  const viewport = { w: 760, h: 460 };
  const size = { w: 160, h: 30 };
  assert.deepEqual(placeStatus({ x: 270, y: 0, w: 220, h: 8 }, size, viewport), { x: 300, y: 12, ...size });
  assert.deepEqual(placeStatus({ x: 676, y: 376, w: 84, h: 84, anchor: "bottom-right" }, size, viewport), { x: 600, y: 342, ...size });
  assert.deepEqual(placeStatus({ x: 0, y: 120, w: 8, h: 220, anchor: "left" }, size, viewport), { x: 12, y: 215, ...size });
});

test("closing camera during permission stops every track that arrives late", async () => {
  const stops = [];
  const stream = { getTracks: () => [1, 2].map(i => ({ stop: () => stops.push(i) })) };
  let grant;
  const permission = new Promise(resolve => { grant = resolve; });
  const camera = new CameraSession(() => permission);
  const pending = camera.open();
  camera.close();
  grant(stream);
  assert.equal(await pending, null);
  assert.deepEqual(stops, [1, 2]);
});

test("closing a live camera clears its session and allows a second request", async () => {
  let starts = 0;
  let stops = 0;
  const stream = { getTracks: () => [{ stop: () => { stops++; } }] };
  const camera = new CameraSession(async () => { starts++; return stream; });
  assert.equal(await camera.open(), stream);
  assert.equal(await camera.open(), stream);
  camera.close();
  camera.close();
  assert.equal(stops, 1);
  assert.equal(await camera.open(), stream);
  assert.equal(starts, 2);
  camera.close();
});
