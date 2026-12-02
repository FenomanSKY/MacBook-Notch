import assert from "node:assert/strict";
import { test } from "node:test";
import { eligible, routeDrop } from "../src/file-drop.ts";
import { conversionBatches, FileTools } from "../src/file-tools.ts";

test("routes each release once, or cancels outside and on an incompatible target", () => {
  const calls = [];
  const routes = Object.fromEntries(["shelf", "convert", "compress"].map(key => [key, paths => calls.push([key, paths])]));
  const mixed = ["C:\\Photo.JPG", "C:\\file.docx", "C:\\no.txt", "C:\\a.pdf", "C:\\Other.png"];
  assert.ok(eligible("convert", mixed));
  routeDrop("convert", mixed, routes);
  routeDrop("shelf", ["C:\\quick.txt"], routes);
  routeDrop("compress", ["C:\\other.rar"], routes);
  routeDrop("convert", ["C:\\unsupported.txt"], routes);
  routeDrop(undefined, mixed, routes);
  assert.deepEqual(calls, [["convert", mixed], ["shelf", ["C:\\quick.txt"]], ["compress", ["C:\\other.rar"]]]);
  assert.deepEqual(conversionBatches(mixed, "pdf-word"), [
    ["image-pdf", [mixed[0], mixed[4]]], ["word-pdf", [mixed[1]]], ["pdf-word", [mixed[3]]],
  ]);
});

test("drops during a conversion queue behind the active job", async () => {
  const pending = [];
  const starts = [];
  const tools = new FileTools({ fileRun(id, op, paths) {
    starts.push([op, paths]);
    return new Promise(resolve => pending.push(resolve));
  } }, () => {});
  const result = { path: "fixture", before: 100, after: 50, kept: false };
  tools.add("convert", ["one.jpg", "two.png", "three.docx"]);
  tools.add("compress", ["archive.zip"]);
  assert.deepEqual(starts, [["image-pdf", ["one.jpg", "two.png"]]]);
  pending.shift()(result);
  await Promise.resolve();
  assert.deepEqual(starts[1], ["word-pdf", ["three.docx"]]);
  pending.shift()(result);
  await Promise.resolve();
  assert.deepEqual(starts[2], ["compress", ["archive.zip"]]);
  pending.shift()(result);
  await Promise.resolve();
});
