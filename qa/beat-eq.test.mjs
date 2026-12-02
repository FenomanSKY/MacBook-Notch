import assert from "node:assert/strict";
import { test } from "node:test";
import { liftAccent } from "../src/glow-lift.ts";

const luminance = hex => {
  const [r, g, b] = [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16) / 255)
    .map(c => c <= .04045 ? c / 12.92 : ((c + .055) / 1.055) ** 2.4);
  return .2126 * r + .7152 * g + .0722 * b;
};
const hue = hex => {
  const [r, g, b] = [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16) / 255);
  const max = Math.max(r, g, b), d = max - Math.min(r, g, b);
  const h = max === r ? ((g - b) / d) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return (h * 60 + 360) % 360;
};

test("aksen cover gelap keabu-abuan (#302F35) diganti glow netral terang", () => {
  assert.equal(liftAccent("#302F35", "#C5DDFA"), "#C5DDFA");
});

test("aksen berwarna tapi gelap dicerahkan dengan hue tetap", () => {
  const lifted = liftAccent("#5A0F1E", "#C5DDFA");
  assert.ok(luminance(lifted) >= .2, `${lifted} masih gelap`);
  assert.ok(Math.abs(hue(lifted) - hue("#5A0F1E")) < 6, `${lifted} hue bergeser`);
});

test("aksen yang sudah cerah dibiarkan", () => {
  assert.equal(liftAccent("#FF3939", "#C5DDFA"), "#FF3939");
  assert.equal(liftAccent("#1DB954", "#C5DDFA"), "#1DB954");
});

test("nilai tidak valid memakai cadangan", () => {
  assert.equal(liftAccent("ungu", "#C5DDFA"), "#C5DDFA");
  assert.equal(liftAccent(null, "#C5DDFA"), "#C5DDFA");
});
