// [Diubah oleh Gemini - 2026-12-02] Uji unit indikator tengah Apple MacBook Notch (pengganti lensa kamera palsu).
import assert from "node:assert/strict";
import { test } from "node:test";
import { normalizeAppearance, normalizeNotchIdleIndicator } from "../src/appearance.ts";
import { defaultSettings } from "../src/default-settings.ts";
import { notchWingsWidth, renderNotchIndicator } from "../src/notch.ts";

test("defaultSettings dan normalizeNotchIdleIndicator memakai clock secara bawaan & fallback aman", () => {
  assert.equal(defaultSettings().appearance.notchIdleIndicator, "clock");
  for (const mode of ["clock", "clock-weather", "weather", "system", "notifications", "none"]) {
    assert.equal(normalizeNotchIdleIndicator(mode), mode);
  }
  assert.equal(normalizeNotchIdleIndicator("camera"), "clock");
  assert.equal(normalizeNotchIdleIndicator(undefined), "clock");
  const normalized = normalizeAppearance({ ...defaultSettings().appearance, notchIdleIndicator: "system" });
  assert.equal(normalized.notchIdleIndicator, "system");
});

test("renderNotchIndicator merender seluruh mode tanpa lensa kamera palsu dan meringkas saat Live Wings aktif", () => {
  const base = {
    timeText: "14:36",
    weather: { code: 0, isDay: true, tempText: "29°" },
    system: { cpuPct: 22.4, ramPct: 58.6 },
    unreadCount: 3,
    compact: false,
  };

  const clockHtml = renderNotchIndicator({ ...base, mode: "clock" });
  assert.match(clockHtml, /data-notch-indicator="clock"/);
  assert.match(clockHtml, /14:36/);
  assert.doesNotMatch(clockHtml, /notch-camera/);

  const cwIdle = renderNotchIndicator({ ...base, mode: "clock-weather" });
  assert.match(cwIdle, /14:36/);
  assert.match(cwIdle, /29°/);
  const cwCompact = renderNotchIndicator({ ...base, mode: "clock-weather", compact: true });
  assert.match(cwCompact, /14:36/);
  assert.doesNotMatch(cwCompact, /29°/);

  const weatherHtml = renderNotchIndicator({ ...base, mode: "weather" });
  assert.match(weatherHtml, /29°/);

  const sysIdle = renderNotchIndicator({ ...base, mode: "system" });
  assert.match(sysIdle, /CPU/);
  assert.match(sysIdle, /22%/);
  assert.match(sysIdle, /RAM/);
  assert.match(sysIdle, /59%/);
  const sysCompact = renderNotchIndicator({ ...base, mode: "system", compact: true });
  assert.doesNotMatch(sysCompact, /CPU/);
  assert.match(sysCompact, /22%.*59%/);

  const notifUnread = renderNotchIndicator({ ...base, mode: "notifications" });
  assert.match(notifUnread, /data-has-unread="true"/);
  assert.match(notifUnread, />3</);
  const notifZero = renderNotchIndicator({ ...base, mode: "notifications", unreadCount: 0 });
  assert.doesNotMatch(notifZero, /data-has-unread/);
  assert.match(notifZero, />0</);

  assert.equal(renderNotchIndicator({ ...base, mode: "none" }), "");
});

test("notchWingsWidth memberi ruang aman untuk indikator tengah aktif vs polos", () => {
  assert.equal(notchWingsWidth(0, "clock"), 0);
  assert.equal(notchWingsWidth(2, "clock"), 316);
  assert.equal(notchWingsWidth(4, "clock"), 356);
  assert.equal(notchWingsWidth(2, "none"), 280);
  assert.equal(notchWingsWidth(4, "none"), 316);
});
