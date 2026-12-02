import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { test } from "node:test";
import ts from "typescript";
import { en } from "../src/i18n/en.ts";
import { id } from "../src/i18n/id.ts";
import { currentLanguage, locale, setLanguage, t, th } from "../src/i18n/index.ts";
import { ambienceLabel } from "../src/i18n/ambience.ts";
import { musicIds, natureIds } from "../src/focus-sound-prefs.ts";

const forms = message => typeof message === "string" ? [message] : Object.values(message);
const placeholders = text => [...new Set(Array.from(text.matchAll(/\{(\w+)\}/g), match => match[1]))].sort();

test("catalogues have identical keys and named placeholders", () => {
  assert.deepEqual(Object.keys(id).sort(), Object.keys(en).sort());
  for (const [key, message] of Object.entries(en)) {
    const params = placeholders(forms(message)[0]);
    for (const form of [...forms(message), ...forms(id[key])]) {
      assert.deepEqual(placeholders(form), params, key);
    }
    if (typeof message !== "string" || typeof id[key] !== "string") assert.ok(params.includes("count"), key);
  }
  for (const track of [...musicIds, ...natureIds]) {
    setLanguage("en");
    assert.ok(ambienceLabel(track));
    setLanguage("id");
    assert.ok(ambienceLabel(track));
  }
});

test("English is the fallback and locale drives formatting, escaping and plural selection", () => {
  for (const value of [undefined, null, "", "unknown"]) {
    setLanguage(value);
    assert.equal(currentLanguage(), "en");
  }
  assert.equal(locale(), "en-US");
  assert.equal(t("days", { count: 1 }), "1 day");
  assert.equal(t("days", { count: 1200 }), "1,200 days");
  assert.equal(th("youtube_player", { title: "<A & B>" }), "YouTube player — &lt;A &amp; B&gt;");
  setLanguage("id");
  assert.equal(locale(), "id-ID");
  assert.equal(t("days", { count: 1200 }), "1.200 hari");
  assert.equal(t("language"), "Language / Bahasa");
});

const samples = new Map(Object.entries({
  "mock.ts": true,
  "mock-v7.ts": true,
  "note-overlay.ts": new Set(["Rencana studio", "Cek revisi desain, siapkan berkas untuk rapat, dan tulis catatan tindak lanjut.",
    "Bawa perlengkapan ke studio.\nSimpan referensi rute di sini.", "Periksa daftar tugas"]),
  "main.ts": new Set(["Skenario mock", "Buka dari tray"]),
  "focus-sound-prefs.ts": true,
  "notes-store.ts": new Set(["Catatan terlalu besar"]), // Legacy Rust error mapped to note_is_too_large
}));
const fingerprint = /(?:\b(?:belum|tersedia|tersimpan|terlampir|berikutnya|selesai|sebelumnya|perangkat|pengaturan|sembunyikan|tampilkan|pengingat|jam|mnt|menit|detik|buka|lokasi|hapus|simpan|tutup|dan|yang|untuk|tidak|gagal|sedang|lihat|kembali)\b|\b(?:unavailable|try again|something went wrong|could not|not found|save settings|sign in)\b)/i;
const attributes = /\b(?:aria-label|title|placeholder|alt)="([^"]+)(?:"|$)/g; // juga atribut yang disambung variabel
const words = text => text.trim().replace(/^[-—•\d\s]+/, "");
const uiMessages = new Set(Object.values(en).concat(Object.values(id)).flatMap(forms).filter(text => /^[A-ZÀ-Ü].*[\s.!?…]/u.test(text) && !text.includes("{")));
test("production UI templates source their copy from the catalogue", () => {
  const root = new URL("../src/", import.meta.url);
  const findings = [];
  for (const name of readdirSync(root).filter(name => name.endsWith(".ts") && !name.endsWith(".d.ts"))) {
    if (samples.get(name) === true) continue;
    const source = ts.createSourceFile(name, readFileSync(new URL(name, root), "utf8"), ts.ScriptTarget.Latest, true);
    function visit(node) {
      if (ts.isStringLiteral(node) || ts.isTemplateLiteralToken(node)) {
        const value = node.text;
        const parts = value.includes("<")
          ? [...value.matchAll(attributes)].map(match => match[1]).concat(value.split(/<[^>]*>/g).filter(text => !/[<>=]/.test(text)))
          : [value];
        const argument = node.parent;
        const log = ts.isCallExpression(argument) && /^(console[.]|t$|th$)/.test(argument.expression.getText(source));
        for (const part of parts.map(words)) {
          if (log || !part || samples.get(name)?.has(part) || /^(?:https?:|[.#]|\[)/.test(part)) continue;
          if (uiMessages.has(part) || fingerprint.test(part) && !/[=<>]/.test(part)) {
            findings.push(name + ":" + (source.getLineAndCharacterOfPosition(node.getStart(source)).line + 1) + " " + part);
          }
        }
      }
      ts.forEachChild(node, visit);
    }
    visit(source);
  }
  for (const name of ["index.html", "note-overlay.html", "yt-mini.html", "voice-pill.html"]) {
    const html = readFileSync(new URL("../" + name, import.meta.url), "utf8");
    const copy = html.replace(/<!--[\s\S]*?-->/g, "").replace(/<[^>]*>/g, " ").trim();
    // [Diubah oleh Gemini - 2026-12-02] Terima nama merek kedua edisi (Drop Panels & MacBook Notch).
    assert.match(copy, /^(?:Drop Panels|MacBook Notch)[\s↑×]*$/, name); // Brand and icon glyphs
    assert.deepEqual([...html.matchAll(attributes)].map(match => match[1]), [], name);
  }
  assert.deepEqual(findings, []);
});

// [Claude 2026-11-30] Laporan user: kutipan ayat tetap berbahasa Indonesia di mode English.
test("every quote, ayat included, follows the interface language", async () => {
  const { dailyQuote, quoteMarkup } = await import("../src/guard-content.ts");
  const quotes = JSON.parse(readFileSync(new URL("../src/data/quotes.json", import.meta.url), "utf8"));
  for (const quote of quotes) {
    assert.ok(en["quote_" + quote.id], "en " + quote.id);
    assert.ok(id["quote_" + quote.id], "id " + quote.id);
    if (quote.kind === "ayat") assert.equal(id["quote_" + quote.id], quote.text, "id ayat = Kemenag " + quote.id);
  }
  const day = Date.parse("2026-11-30T05:00:00Z");
  for (let offset = 0; offset < 40; offset++) {
    setLanguage("en");
    const english = dailyQuote(day, ["ayat"], offset);
    assert.doesNotMatch(english.text, /\b(dan|yang|kepada|Sesungguhnya)\b/, english.id);
    assert.match(english.source, /^Qur'an \d+:\d+(-\d+)? \(/, english.id);
    assert.doesNotMatch(quoteMarkup(english), /lang="id"/);
    setLanguage("id");
    const indonesian = dailyQuote(day, ["ayat"], offset);
    assert.match(indonesian.source, /^QS\. /);
    assert.equal(indonesian.id, english.id);
  }
  setLanguage("en");
});

// [Claude 2026-12-01] Polish v17 sempat memberi AI Tokens ikon grafik yang sama dengan Waktu layar.
test("every panel tab has its own icon", async () => {
  const source = readFileSync(new URL("../src/panel.ts", import.meta.url), "utf8");
  const tabs = [...source.matchAll(/\{ key: "(\w+)",[^\n]*glyph: "(\w+)" \}/g)].map(([, key, glyph]) => ({ key, glyph }));
  assert.ok(tabs.length >= 18, "daftar tab terbaca");
  const seen = new Map();
  for (const tab of tabs) {
    assert.ok(!seen.has(tab.glyph), `${tab.key} memakai ikon yang sama dengan ${seen.get(tab.glyph)}`);
    seen.set(tab.glyph, tab.key);
  }
});
