import assert from "node:assert/strict";
import test from "node:test";
import { build } from "esbuild";

const { outputFiles: [bundle] } = await build({
  stdin: {
    contents: "export * from './src/music-mode'; export * from './src/guard-content';",
    resolveDir: process.cwd(),
  },
  bundle: true, format: "esm", platform: "node", write: false,
});
const { MusicMode, dailyQuote, countdown } = await import(
  "data:text/javascript;base64," + Buffer.from(bundle.contents).toString("base64")
);

const first = { sourceAppId: "test", title: "Lagu pertama", artist: "Penyanyi" };
const second = { ...first, title: "Lagu kedua" };

test("dismiss menyimpan identitas lagu dan lagu baru menghapusnya", () => {
  const store = new Map();
  const storage = { getItem: key => store.get(key), setItem: (key, value) => store.set(key, value), removeItem: key => store.delete(key) };
  new MusicMode(storage).dismiss(first);
  assert.equal(store.get("gi.media.dismissed"), "test|Lagu pertama|Penyanyi");
  const music = new MusicMode(storage);
  music.observe(null);
  music.observe(first);
  assert.equal(music.shows(first, "auto"), false);
  music.observe(second);
  assert.equal(music.shows(second, "auto"), true);
  assert.equal(store.has("gi.media.dismissed"), false);
});

test("membuka kembali memakai memori sesi saat storage gagal", () => {
  const denied = () => { throw new Error("storage denied"); };
  const music = new MusicMode({ getItem: denied, setItem: denied, removeItem: denied });
  music.dismiss(first);
  assert.equal(music.shows(first, "auto"), false);
  music.reopen();
  assert.equal(music.shows(first, "auto"), true);
  assert.equal(music.shows(first, "off"), false);
});

test("kutipan berganti dengan hari setempat dan mengikuti pilihan jenis", () => {
  const at = new Date(2026, 0, 1, 23, 59).getTime();
  assert.equal(dailyQuote(at, ["ayat"]).id, "q001");
  assert.equal(dailyQuote(at + 60_000, ["ayat"]).id, "q002");
  assert.equal(dailyQuote(at, ["ayat"], 1).id, "q002");
  assert.equal(dailyQuote(at, ["tokoh"]).kind, "tokoh");
  assert.equal(dailyQuote(at, []), undefined);
});

test("hitung mundur membulatkan sisa detik dan tidak negatif", () => {
  assert.equal(countdown(432_400, 400), "7:12");
  assert.equal(countdown(432_400, 432_399), "0:01");
  assert.equal(countdown(432_400, 433_000), "0:00");
});
