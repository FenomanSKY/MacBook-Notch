import assert from "node:assert/strict";
import { test } from "node:test";
import { setLanguage } from "../src/i18n/index.ts";
setLanguage("id");
import { visibleScreenSites } from "../src/screen-summary.ts";
import { plantGrowth, plantMarkup } from "../src/streak-plant.ts";
import { mergeNoteText } from "../src/note-overlay-sync.ts";

test("riwayat menyaring daftar saat ini dan penanda tersimpan dengan batas label domain", () => {
  const result = visibleScreenSites(
    ["X.Example.com", "WWW.example.COM.", "notexample.com", "old.test", "unknown.com", "www.com"]
      .map(domain => ({ domain, sec: 5, blocked: domain === "old.test" })),
    ["WWW.Example.com", "www.com"],
  );
  assert.deepEqual(result.map(site => site.domain), ["notexample.com", "unknown.com"]);
});

test("tanaman mengikuti batas tahap, tumbuh di antaranya, dan dirender deterministik", () => {
  const days = [0, 1, 3, 7, 14, 30, 60, 90, 180, 400];
  assert.deepEqual(days.map(day => plantGrowth(day).name), [
    "Bibit", "Kecambah", "Tunas berdaun", "Tanaman muda", "Pohon kecil",
    "Pohon", "Pohon rimbun", "Pohon berbunga", "Pohon berbuah", "Pohon berbuah",
  ]);
  for (let day = 1; day < 400; day++) {
    assert.ok(plantGrowth(day + 1).height > plantGrowth(day).height);
    assert.ok(plantGrowth(day + 1).leaves >= plantGrowth(day).leaves);
  }
  assert.equal(plantGrowth(29).remaining, 1);
  assert.equal(plantGrowth(181).next, undefined);
  assert.equal(plantMarkup(180, 180, false, false), plantMarkup(180, 180, false, false));
  assert.match(plantMarkup(0, 181, true, true), /Pohon terbaikmu: Pohon berbuah/);
});

test("edit panel dan overlay menyatukan perubahan terpisah pada kolom yang sama", () => {
  assert.equal(mergeNoteText("tengah", "tengah kanan", "kiri tengah"), "kiri tengah kanan");
  assert.equal(mergeNoteText("tengah", "kiri tengah", "tengah kanan"), "kiri tengah kanan");
  assert.equal(mergeNoteText("kucing merah", "kucing hijau", "kucing biru"), "kucing hijau");
  assert.equal(mergeNoteText("catatan", "catatan", "baru"), "baru");
});
