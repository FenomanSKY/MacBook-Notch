import assert from "node:assert/strict";
import { test } from "node:test";
import { acceptTrack, parseYouTubeId, readSoundPrefs } from "../src/focus-sound-prefs.ts";

test("migrasi mempertahankan volume, durasi, dan sambungan sesi", () => {
  for (const type of ["white", "pink", "brown", "rain", "fan", "lain"]) {
    const prefs = readSoundPrefs(JSON.stringify({ type, volume: 0, minutes: 60, linked: true }));
    assert.equal(prefs.track, "musik:lofi");
    assert.equal(prefs.volume, 0);
    assert.equal(prefs.minutes, 60);
    assert.equal(prefs.linked, true);
  }
  assert.equal(readSoundPrefs("{").track, "musik:lofi");
});

// [Claude 2026-11-30] User memilih musik chill offline (tanpa video YouTube) sebagai pilihan utama.
test("pilihan musik dan suara alam tersimpan, id tak dikenal kembali ke bawaan", () => {
  assert.equal(readSoundPrefs(JSON.stringify({ track: "musik:bossa" })).track, "musik:bossa");
  assert.equal(readSoundPrefs(JSON.stringify({ track: "alam:hujan" })).track, "alam:hujan");
  assert.equal(readSoundPrefs(JSON.stringify({ track: "musik:tidakada" })).track, "musik:lofi");
  assert.equal(readSoundPrefs(JSON.stringify({ track: "alam:bossa" })).track, "musik:lofi");
});

test("manifest menerima grup musik dan alam, menolak yang tidak sah", () => {
  const base = { label: "Lofi", file: "lofi.ogg", durationSec: 90, license: "CC0 1.0",
    licenseUrl: "https://creativecommons.org/publicdomain/zero/1.0/", source: "https://x.test", author: "Snabisch", lufs: -20 };
  assert.equal(acceptTrack({ ...base, id: "lofi", group: "musik" })?.group, "musik");
  assert.equal(acceptTrack({ ...base, id: "hujan", file: "hujan.ogg" })?.group, "alam");
  assert.equal(acceptTrack({ ...base, id: "lofi" }), null);              // id musik tanpa grup musik
  assert.equal(acceptTrack({ ...base, id: "hujan", group: "musik" }), null);
  assert.equal(acceptTrack({ ...base, id: "lofi", group: "musik", file: "../x.ogg" }), null);
  assert.equal(acceptTrack({ ...base, id: "lofi", group: "lain" }), null);
});

test("tautan YouTube dinormalisasi menjadi ID video", () => {
  const id = "3fnor9SW55U";
  for (const url of [
    id, " " + id + " ", "youtube.com/watch?v=" + id,
    "https://www.youtube.com/watch?v=" + id + "&list=RD" + id + "&start_radio=1&t=42",
    "https://youtu.be/" + id + "?si=abc&t=10", "https://youtube.com/live/" + id,
    "https://m.youtube.com/shorts/" + id, "https://music.youtube.com/watch?v=" + id,
  ]) assert.equal(parseYouTubeId(url), id, url);

  for (const url of [
    "", "short", "https://youtube.com/watch?list=RD" + id, "https://youtu.be/" + id + "/extra",
    "https://evil.test/watch?v=" + id, "https://youtube.com.evil.test/watch?v=" + id,
    "https://evil.test@youtube.com/watch?v=" + id, "https://youtube.com:8080/watch?v=" + id,
    "javascript:alert(1)", "ftp://youtube.com/watch?v=" + id, "https://youtu.be/3fnor9SW55!",
  ]) assert.equal(parseYouTubeId(url), null, url);
});

test("preferensi baru deduplikasi tautan dan batasi 20", () => {
  const custom = [{ id: "abcdefghijk", title: "" }, { id: "abcdefghijk", title: "duplikat" },
    { id: "3fnor9SW55U", title: "preset" }, ...Array.from({ length: 22 }, (_, i) => ({
      id: "custom" + String(i).padStart(5, "0"), title: "Judul " + i,
    }))];
  const prefs = readSoundPrefs(JSON.stringify({ track: "yt:abcdefghijk", custom, hidden: ["3fnor9SW55U", "invalid"], alwaysOnTop: false }));
  assert.equal(prefs.track, "yt:abcdefghijk");
  assert.deepEqual(prefs.custom[0], { id: "abcdefghijk", title: "abcdefghijk" });
  assert.equal(prefs.custom.length, 20);
  assert.deepEqual(prefs.hidden, ["3fnor9SW55U"]);
  assert.equal(prefs.alwaysOnTop, false);
});
