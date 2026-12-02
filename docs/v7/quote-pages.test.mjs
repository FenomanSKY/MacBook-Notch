import { build } from "esbuild";
import assert from "node:assert/strict";
const out = await build({ entryPoints: ["src/streak.ts"], bundle: true, write: false, format: "esm", platform: "neutral", loader: { ".json": "json" }, logLevel: "silent" });
const mod = await import("data:text/javascript;base64," + Buffer.from(out.outputFiles[0].text).toString("base64"));
const quotes = (await import("../../src/data/quotes.json", { with: { type: "json" } })).default;
let midSentence = 0;
for (const q of quotes) {
  const pages = mod.textPages(q.text, 119);
  // rekonstruksi tanpa penanda harus sama dengan teks asli
  assert.equal(pages.map(p => p.replace(/^… /, "").replace(/ …$/, "")).join(" "), q.text.trim().replace(/\s+/g, " "), q.id);
  for (const p of pages.slice(0, -1)) if (!/[.!?;:,،]["”’)\]]* …$/u.test(p)) midSentence++;
}
console.log("kutipan", quotes.length, "halaman putus di tengah klausa:", midSentence);
