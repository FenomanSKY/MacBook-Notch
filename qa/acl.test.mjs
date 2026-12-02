// Setiap command di `generate_handler!` harus diizinkan oleh salah satu berkas `src-tauri/permissions/*.toml`.
// Mock UI tidak punya ACL, jadi command baru yang lupa diizinkan lolos semua test lain tetapi gagal di exe asli
// ("Command X not allowed by ACL"), seperti mixer_list/lyrics_get di v10 (2026-11-30).
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";

const root = new URL("../src-tauri/", import.meta.url);

function handlers() {
  const main = readFileSync(new URL("src/main.rs", root), "utf8").replace(/\/\/.*$/gm, "");
  const start = main.indexOf("generate_handler![");
  assert.ok(start >= 0, "generate_handler! tidak ditemukan");
  const body = main.slice(start + "generate_handler![".length, main.indexOf("]", start));
  return body
    .split(",")
    .map(item => item.trim())
    .filter(Boolean)
    .map(item => item.split("::").pop().trim());
}

function allowed() {
  const dir = new URL("permissions/", root);
  const names = new Set();
  for (const file of readdirSync(dir).filter(name => name.endsWith(".toml"))) {
    const text = readFileSync(new URL(file, dir), "utf8");
    for (const block of text.matchAll(/commands\.allow\s*=\s*\[([^\]]*)\]/g)) {
      for (const name of block[1].matchAll(/"([^"]+)"/g)) names.add(name[1]);
    }
  }
  return names;
}

test("semua command terdaftar diizinkan ACL", () => {
  const list = handlers();
  assert.ok(list.length > 20, `daftar handler terlalu pendek (${list.length})`);
  const allow = allowed();
  const missing = list.filter(name => !allow.has(name));
  assert.deepEqual(missing, [], `command belum diizinkan di src-tauri/permissions/*.toml: ${missing.join(", ")}`);
});
