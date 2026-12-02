// [Diubah oleh Gemini - 2026-11-29] Dipindahkan dari src/v6/shape.ts untuk menyatukan satu sumber kebenaran di src/.
import type { IslandAnchor, IslandShape } from "./contract";
import { clamp } from "./format";
import { easeInteraction, motionDuration } from "./interaction-motion";
import { notchHover, notchIdle, notchOutline } from "./notch";

export type View = "idle" | "hover" | "detail" | "hidden" | "live" | "charge" | "drop";
export const pullThresholds = { hover: 40, detail: 120 };
export const edgeGap = 12;
/** Tinggi area klik garis idle (px CSS): sama dengan tinggi glow `.idle-glow`. */
export const idleLineHit = 8;
const idleLength = 220;
const cornerRadius = 84;
const dropLength = 224;
const dropDepth = 44;
const cornerDrop = 120;

export function anchorFor(position?: string): IslandAnchor {
  switch (position) {
    case "left-center": return "left";
    case "right-center": return "right";
    case "corner-top-left": return "top-left";
    case "corner-top-right": return "top-right";
    case "corner-bottom-left": return "bottom-left";
    case "corner-bottom-right": return "bottom-right";
    default: return "top";
  }
}

const isSide = (anchor: IslandAnchor) => anchor === "left" || anchor === "right";
const isRight = (anchor: IslandAnchor) => anchor.endsWith("right");
const isBottom = (anchor: IslandAnchor) => anchor.startsWith("bottom");

function anchoredBounds(anchor: IslandAnchor, w: number, h: number, width = innerWidth, height = innerHeight) {
  return { x: isRight(anchor) ? width - w : 0,
    y: isSide(anchor) ? (height - h) / 2 : isBottom(anchor) ? height - h : 0, w, h };
}

export function dropZone(anchor: IslandAnchor, centerX: number, expanded: boolean) {
  // The resting hitbox wakes the target before the visible chooser expands.
  if (expanded && anchor !== "top") {
    const side = isSide(anchor);
    return anchoredBounds(anchor, Math.min(innerWidth, side ? 262 : 300), Math.min(innerHeight, side ? 284 : 198));
  }
  if (anchor === "top") {
    const w = expanded ? Math.min(innerWidth, 374) : dropLength;
    return { x: centerX - w / 2, y: 0, w, h: expanded ? 123 : dropDepth };
  }
  const [w, h] = isSide(anchor) ? [dropDepth, dropLength] : [cornerDrop, cornerDrop];
  return anchoredBounds(anchor, w, h);
}

export function inwardDistance(anchor: IslandAnchor, dx: number, dy: number): number {
  if (anchor === "top") return dy;
  const x = isRight(anchor) ? -dx : dx;
  return isSide(anchor) ? x : (x + (isBottom(anchor) ? -dy : dy)) * Math.SQRT1_2;
}

export function onIdleLine(anchor: IslandAnchor, x: number, y: number): boolean {
  if (isSide(anchor)) {
    const depth = isRight(anchor) ? innerWidth - x : x;
    return depth >= 0 && depth <= idleLineHit && Math.abs(y - innerHeight / 2) <= idleLength / 2;
  }
  const dx = isRight(anchor) ? innerWidth - x : x;
  const dy = isBottom(anchor) ? innerHeight - y : y;
  const radius = Math.hypot(dx, dy);
  return dx >= 0 && dy >= 0 && radius >= cornerRadius - idleLineHit && radius <= cornerRadius;
}

export function anchoredHoverSize(anchor: IslandAnchor, scale: number): [number, number] {
  const factor = clamp(Number.isFinite(scale) ? scale : 1, .85, 1.5);
  return isSide(anchor)
    ? [Math.min(innerWidth, 228 * factor), Math.min(innerHeight, 440 * factor)]
    : [Math.min(innerWidth, 300 * factor), Math.min(innerHeight, 300 * factor)];
}
export const frameInterval = 1000 / 60 - .5; // Allow for rounding of frame timestamps.

type Profile = { w: number; h: number; radius: number; line: number; drop: number; bowl: number; shoulder: number };
const motion = matchMedia("(prefers-reduced-motion: reduce)");

// [Diubah oleh Gemini - 2026-12-01] Tambah lekuk meniskus cekung V18 pada mangkok & panel detail + lintasan skala radial Titanium & progres lengkung bawah.
export const glass = `<svg class="glass-outline" aria-hidden="true">
  <defs>
    <linearGradient id="glow-rim" gradientUnits="userSpaceOnUse" x2="220">
      <stop offset="0" stop-opacity="0"/><stop offset=".085" stop-opacity=".07"/>
      <stop offset=".24" stop-opacity=".7"/><stop offset=".5"/><stop offset=".76" stop-opacity=".7"/>
      <stop offset=".915" stop-opacity=".07"/><stop offset="1" stop-opacity="0"/>
    </linearGradient>
  </defs>
  <path class="body-glass"/>
  <path class="corner-glow" fill="none"/>
  <path class="rim-light" fill="none" stroke="currentColor" stroke-width="1"/>
  <g class="glow-rim" fill="none" stroke="url(#glow-rim)">
    <path class="glow-halo"/><path class="glow-core"/>
  </g>
</svg>`;

/** Lapisan SVG di atas .island-surface agar garis durasi & skala radial Titanium tetap tajam (tidak kabur oleh backdrop-filter Liquid Glass). */
export const bowlArcOverlay = `<svg class="bowl-arc-overlay" aria-hidden="true">
  <path class="bowl-ticks" fill="none"/>
  <path class="bowl-progress" fill="none" pathLength="100"/>
</svg>`;

export const mockBeatArc = `<svg class="beat-arc" aria-hidden="true" fill="none"><path class="beat-corner"/><path class="beat-rim"/></svg>`;

type Point = [number, number];
type Cubic = [Point, Point, Point, Point];

function cubicPoint([a, b, c, d]: Cubic, t: number): Point {
  const u = 1 - t;
  return [
    u * u * u * a[0] + 3 * u * u * t * b[0] + 3 * u * t * t * c[0] + t * t * t * d[0],
    u * u * u * a[1] + 3 * u * u * t * b[1] + 3 * u * t * t * c[1] + t * t * t * d[1],
  ];
}

function cubicTangent([a, b, c, d]: Cubic, t: number): Point {
  const u = 1 - t;
  return [
    3 * u * u * (b[0] - a[0]) + 6 * u * t * (c[0] - b[0]) + 3 * t * t * (d[0] - c[0]),
    3 * u * u * (b[1] - a[1]) + 6 * u * t * (c[1] - b[1]) + 3 * t * t * (d[1] - c[1]),
  ];
}

function bowlRightPoints(w: number, bottom: number): Point[] {
  const mid = w / 2;
  const bowlEar = Math.min(w * .035, 15);
  const bowlWall = w - bowlEar;
  const bowlSpan = Math.max(1, mid - bowlEar);
  const bowlShoulder = Math.min(bottom * .14, 18);
  const p6: Point = [bowlWall - bowlSpan * .30, bottom * .75];
  // Vektor singgung bersama di p6 menjamin kelengkungan mulus G1 antara sisi atas & dasar mangkok.
  const tx = -bowlSpan * .20;
  const ty = bottom * .20;
  const p5: Point = [p6[0] - tx * .9, p6[1] - ty * .9];
  const p7: Point = [p6[0] + tx, p6[1] + ty];
  return [
    [w, .5],
    [w - bowlEar * .65, .5], [bowlWall, .5 + bowlShoulder * .38], [bowlWall, bowlShoulder],
    [bowlWall, bowlShoulder + (bottom - bowlShoulder) * .24], p5, p6,
    p7, [mid + bowlSpan * .32, bottom], [mid, bottom],
    [mid, bottom], [mid, bottom], [mid, bottom],
  ];
}

/** Menghitung lengkung paralel berjarak konstan `inset` px ke dalam dari bibir mangkok (ujung kiri -> dasar -> ujung kanan). */
export function bowlArcGeometry(w: number, h: number, inset = 8): { rimSamples: Point[]; arcSamples: Point[]; path: string } {
  const bottom = Math.max(1.4, h - 1.5);
  const right = bowlRightPoints(w, bottom);
  const mirrorPt = ([x, y]: Point): Point => [w - x, y];
  const segRightUpper: Cubic = [right[3], right[4], right[5], right[6]];
  const segRightLower: Cubic = [right[6], right[7], right[8], right[9]];
  const segLeftUpper: Cubic = segRightUpper.map(mirrorPt) as Cubic;
  const segLeftLower: Cubic = segRightLower.map(mirrorPt) as Cubic;
  const segRightLowerRev: Cubic = [right[9], right[8], right[7], right[6]];
  const segRightUpperRev: Cubic = [right[6], right[5], right[4], right[3]];
  const leftEar: Cubic = [right[0], right[1], right[2], right[3]].map(mirrorPt) as Cubic;
  const rightEar: Cubic = [right[3], right[2], right[1], right[0]];

  const rimSamples: Point[] = [];
  for (const seg of [leftEar, segLeftUpper, segLeftLower, segRightLowerRev, segRightUpperRev, rightEar]) {
    for (let i = 0; i <= 40; i++) rimSamples.push(cubicPoint(seg, i / 40));
  }

  const ordered: { seg: Cubic; t0: number; t1: number; steps: number }[] = [
    { seg: segLeftUpper, t0: .14, t1: 1, steps: 20 },
    { seg: segLeftLower, t0: 0, t1: 1, steps: 20 },
    { seg: segRightLowerRev, t0: 0, t1: 1, steps: 20 },
    { seg: segRightUpperRev, t0: 0, t1: .86, steps: 20 },
  ];
  const arcSamples: Point[] = [];
  ordered.forEach(({ seg, t0, t1, steps }, segIdx) => {
    const start = segIdx === 0 ? 0 : 1;
    for (let i = start; i <= steps; i++) {
      const t = t0 + (t1 - t0) * (i / steps);
      const [px, py] = cubicPoint(seg, t);
      const [vx, vy] = cubicTangent(seg, t);
      const len = Math.hypot(vx, vy) || 1;
      // Normal ke dalam mangkok saat menyusuri dari kiri ke kanan (koordinat SVG +X kanan, +Y bawah).
      arcSamples.push([px + (vy / len) * inset, py - (vx / len) * inset]);
    }
  });
  const path = arcSamples.length
    ? `M ${arcSamples[0][0].toFixed(2)} ${arcSamples[0][1].toFixed(2)} `
      + arcSamples.slice(1).map(([x, y]) => `L ${x.toFixed(2)} ${y.toFixed(2)}`).join(" ")
    : "";
  return { rimSamples, arcSamples, path };
}

function contour(profile: Profile): { body: string; rim: string; arc: string } {
  const { w, h, radius, line, drop, bowl } = profile;
  const mid = w / 2;
  const bottom = Math.max(1.4, h - 1.5);
  const shoulder = Math.min(w * .48, 15);
  const corners = Math.min(radius, w / 2, bottom);
  const plateEar = radius >= 18 && h >= 80 ? Math.min(w * .018, 9) : 0;
  const plateWall = w - plateEar;
  const plateShoulder = plateEar ? Math.min(plateEar * 1.4, Math.max(.5, bottom - corners)) : .5;
  const plateCorners = Math.min(corners, Math.max(0, plateWall - mid), Math.max(0, bottom - plateShoulder));
  const plate: Point[] = [
    [w, .5],
    [w - plateEar * .58, .5], [plateWall, .5 + plateShoulder * .35], [plateWall, plateShoulder],
    [plateWall, plateShoulder + (bottom - plateCorners - plateShoulder) * .35], [plateWall, bottom - plateCorners], [plateWall, bottom - plateCorners],
    [plateWall, bottom - plateCorners * .44], [plateWall - plateCorners * .44, bottom], [plateWall - plateCorners, bottom],
    [plateWall - plateCorners, bottom], [mid + (plateWall - plateCorners - mid) * .4, bottom], [mid, bottom],
  ];
  const ellipse = bowlRightPoints(w, bottom);
  const droplet: Point[] = [
    [w, .5],
    [w - shoulder, .5], [w - mid * .34, h * .17], [w - mid * .39, h * .37],
    [w - mid * .17, h * .76], [w - mid * .54, bottom], [w - mid * .78, bottom],
    [w - mid * .86, bottom], [w - mid * .94, bottom], [mid, bottom],
    [mid, bottom], [mid, bottom], [mid, bottom],
  ];
  const points = plate.map(([x, y], i): Point => [
    x * (1 - drop - bowl) + droplet[i][0] * drop + ellipse[i][0] * bowl,
    (y * (1 - drop - bowl) + droplet[i][1] * drop + ellipse[i][1] * bowl) * (1 - line) + 1.5 * line,
  ]);
  const mirror = points.map(([x, y]): Point => [w - x, y]).reverse();
  const point = ([x, y]: Point) => `${x.toFixed(2)} ${y.toFixed(2)}`;
  const curves = (half: Point[]) => [1, 4, 7, 10].map(start =>
    `C ${half.slice(start, start + 3).map(point).join(" ")}`).join(" ");
  const rim = `M ${point(points[0])} ${curves(points)} ${curves(mirror)}`;
  const arc = bowl > .5 && h > 40 ? bowlArcGeometry(w, h, 5.5).path : "";
  return { rim, body: `${rim} L 0 0 H ${w.toFixed(2)} Z`, arc };
}

// [Claude 2026-11-30] Hover kembali ke mangkuk setengah lingkaran v6 (permintaan user) tapi lebih kecil: 540 -> 440.
// Detail memakai ukuran isi (lebar+tinggi terukur) agar ringkas (v7).
export const hoverWidth = (scale: number) => Math.min(560, 440 * clamp(Number.isFinite(scale) ? scale : 1, .85, 1.5));

function targetFor(view: View, scale: number, droplet: boolean, height: number, hoverHeight = 136, width?: number, solid = false, reminder = false): Profile {
  const factor = clamp(Number.isFinite(scale) ? scale : 1, .85, 1.5);
  const line = Number(view === "idle" && !droplet);
  const idlePill = view === "idle" && droplet && solid;
  const drop = Number(view === "idle" && droplet && !idlePill);
  const bowl = Number(view === "hover");
  const size = view === "hidden" ? [0, 0] : line ? [220, 16] : drop ? [64 * factor, 32 * factor]
    : idlePill ? [120 * factor, 32 * factor] : bowl ? [hoverWidth(scale), hoverHeight]
    : view === "live" ? [416, reminder ? 56 : 96] : view === "charge" ? [240, 52] : view === "drop" ? [Math.min(innerWidth, 374), 123]
    : [Math.min(752, width ?? 620 * factor), Math.min(458, height)];
  const [w, h] = size;
  const radius = view === "detail" || view === "live" ? 26 : idlePill || view === "charge" || view === "drop" ? 16 : 0;
  return { w: Math.min(w, innerWidth - edgeGap * 2), h: Math.min(h, innerHeight), radius, line, drop, bowl, shoulder: 0 };
}

function notchTarget(host: HTMLElement, view: View, height: number, hoverHeight: number, width?: number): Profile {
  const wings = Number(host.dataset.notchWings ?? 0);
  const toasts = Number(host.dataset.notchToasts ?? 0);
  const profiles = {
    idle: { ...notchIdle, w: Math.max(wings || notchIdle.w, toasts ? 280 : 0), h: wings ? 32 : notchIdle.h },
    hover: { ...notchHover, h: hoverHeight },
    detail: { w: width ?? notchHover.w, h: height, radius: 24, shoulder: 12 },
    live: { w: 416, h: host.hasAttribute("data-reminder-pill") ? 64 : 96, radius: 20, shoulder: 10 },
    charge: { w: 280, h: 54, radius: 16, shoulder: 8 },
    drop: { w: 374, h: 123, radius: 20, shoulder: 10 },
    hidden: { w: 0, h: 0, radius: 0, shoulder: 0 },
  };
  const profile = profiles[view];
  return { ...profile, w: Math.min(profile.w, innerWidth - edgeGap * 2),
    h: Math.min(view === "hidden" ? 0 : profile.h + toasts, innerHeight), line: 0, drop: 0, bowl: 0 };
}

function easeNotch(progress: number): number {
  const t = 8 * progress;
  return (1 - (1 + t) * Math.exp(-t)) / (1 - 9 * Math.exp(-8));
}

// Kontur visual menggunakan pusat dan jari-jari yang sama seperti region Windows.
function anchoredContour(anchor: IslandAnchor, profile: Profile, ring = 0): { body: string; rim: string; hole?: string } {
  const { w, h, bowl, radius, line } = profile;
  const point = (x: number, y: number) => `${isRight(anchor) ? w - x : x} ${isBottom(anchor) ? h - y : y}`;
  const sweep = Number(isRight(anchor) === isBottom(anchor));
  const start = (x: number, y: number) => "M " + point(x, y);
  const to = (x: number, y: number) => " L " + point(x, y);
  if (isSide(anchor) && bowl) {
    const rim = start(0, 0) + ` A ${w} ${h / 2} 0 0 ${sweep} ` + point(0, h);
    return { rim, body: rim + " Z" };
  }
  if (!isSide(anchor) && (line || bowl)) {
    const arc = (inset: number) => start(w - inset, 0) + ` A ${w - inset} ${h - inset} 0 0 ${sweep} ` + point(0, h - inset);
    return {
      rim: line ? arc(ring / 2) : arc(0), body: arc(0) + to(0, 0) + " Z",
      hole: ring ? arc(ring) + to(0, 0) + " Z" : undefined,
    };
  }
  const r = Math.min(radius, w / 2, h / 2);
  const bend = (cx: number, cy: number, x: number, y: number) => " Q " + point(cx, cy) + " " + point(x, y);
  const rim = isSide(anchor)
    ? start(0, 0) + to(w - r, 0) + bend(w, 0, w, r) + to(w, h - r) + bend(w, h, w - r, h) + to(0, h)
    : start(w, 0) + to(w, h - r) + bend(w, h, w - r, h) + to(0, h);
  return { rim, body: isSide(anchor) ? rim + " Z" : rim + to(0, 0) + " Z" };
}

/** Kotak terkecil yang memuat semua profil (untuk region jendela selama animasi). */
function envelopeOf(...profiles: Profile[]): Profile {
  return { w: Math.max(...profiles.map(p => p.w)), h: Math.max(...profiles.map(p => p.h)), radius: 0, line: 0, drop: 0, bowl: 0, shoulder: 0 };
}

export class IslandMorph {
  #current: Profile | null = null;
  #target: Profile | null = null;
  #frame = 0;
  #lastSent = "";
  #viewportWidth = 0;
  #anchor = "";
  #notch = false;
  #body: NodeListOf<SVGPathElement>;
  #rim: NodeListOf<SVGPathElement>;
  #arc: NodeListOf<SVGPathElement>;
  #gradient: SVGLinearGradientElement;
  #cornerGlow: NodeListOf<SVGPathElement>;
  #notchPaths: NodeListOf<SVGPathElement>;

  constructor(private host: HTMLElement, private surface: HTMLElement, private publish: (shape: IslandShape) => void) {
    this.#gradient = host.querySelector("#glow-rim")!;
    this.#cornerGlow = host.querySelectorAll(".corner-glow, .beat-corner");
    this.#body = host.querySelectorAll(".body-glass");
    this.#rim = host.querySelectorAll(".rim-light, .glow-rim path, .beat-rim");
    this.#arc = host.querySelectorAll(".bowl-ticks, .bowl-progress");
    this.#notchPaths = host.querySelectorAll(".notch-outline path");
  }

  pull(distance: number, scale: number, detailHeight: number, detailWidth?: number): void {
    cancelAnimationFrame(this.#frame);
    this.#frame = 0;
    this.#target = null;
    if (this.#notch) {
      const idle = notchTarget(this.host, "idle", detailHeight, notchHover.clean);
      const progress = clamp(distance / pullThresholds.hover, 0, 1);
      this.#paintNotch({
        ...idle, w: idle.w + (notchHover.w - idle.w) * progress,
        h: idle.h + (notchHover.clean - idle.h) * progress,
        radius: idle.radius + (notchHover.radius - idle.radius) * progress,
        shoulder: idle.shoulder + (notchHover.shoulder - idle.shoulder) * progress,
      }, distance > 0);
      return;
    }
    const anchor = anchorFor(this.host.dataset.position);
    if (anchor !== "top") {
      if (distance <= 0) {
        this.#paintAnchored(this.#anchoredTarget(anchor, "idle", scale, detailHeight, detailWidth), anchor);
        return;
      }
      const [w, h] = anchoredHoverSize(anchor, scale);
      const progress = Math.min(1, distance / pullThresholds.hover);
      const fromW = isSide(anchor) ? idleLineHit : cornerRadius;
      const fromH = isSide(anchor) ? idleLength : cornerRadius;
      this.#paintAnchored({ w: fromW + (w - fromW) * progress, h: fromH + (h - fromH) * progress,
        radius: 0, line: 0, drop: 0, bowl: 1, shoulder: 0 }, anchor, true, { w, h, radius: 0, line: 0, drop: 0, bowl: 1, shoulder: 0 });
      return;
    }
    const idle = targetFor("idle", scale, false, detailHeight);
    const hover = targetFor("hover", scale, false, detailHeight);
    const detail = targetFor("detail", scale, false, detailHeight, undefined, detailWidth);
    const opening = Math.min(1, distance / pullThresholds.hover);
    const widening = clamp((distance - pullThresholds.hover) / (pullThresholds.detail - pullThresholds.hover), 0, 1);
    const excess = Math.max(0, distance - pullThresholds.detail);
    const depth = Math.min(detail.h, Math.max(idle.h, Math.min(distance, pullThresholds.detail) + 8 + 48 * excess / (48 + excess)));
    // [Claude 2026-11-30] Selama tarik, region jendela = amplop terbesar (dikirim sekali), bukan tiap gerak kursor.
    const envelope = distance > 0 ? envelopeOf(idle, hover, detail) : undefined;
    this.#paint({
      w: idle.w + (hover.w - idle.w) * opening + (detail.w - hover.w) * widening,
      h: depth, radius: detail.radius * widening, line: Math.max(0, 1 - distance / 14),
      drop: 0, bowl: 1 - widening, shoulder: 0,
    }, distance > 0, envelope);
  }

  move(view: View, scale: number, droplet: boolean, detailHeight: number, hoverHeight = 136, detailWidth?: number, settle = false): void {
    const notch = this.host.dataset.layoutMode === "macbook-notch";
    if (notch !== this.#notch) {
      this.#notch = notch;
      this.#current = this.#target = null;
    }
    const anchor = anchorFor(this.host.dataset.position);
    if (anchor !== "top") {
      cancelAnimationFrame(this.#frame);
      this.#frame = 0;
      this.#target = null;
      const profile = this.#anchoredTarget(anchor, view, scale, detailHeight, detailWidth);
      const shape = anchoredBounds(anchor, profile.w, profile.h);
      if (this.#anchor !== this.host.dataset.position || !this.#current
          || this.host.hasAttribute("data-bending") || Object.keys(profile).some(k => {
            const key = k as keyof Profile;
            return profile[key] !== this.#current![key];
          }) || Number.parseFloat(this.host.style.left) !== shape.x || Number.parseFloat(this.host.style.top) !== shape.y) {
        this.host.style.setProperty("--content-width", `${profile.w}px`);
        this.host.style.setProperty("--content-height", `${profile.h}px`);
        this.#paintAnchored(profile, anchor);
      }
      return;
    }
    if (anchorFor(this.#anchor) !== "top") this.#current = null;
    const target = notch ? notchTarget(this.host, view, detailHeight, hoverHeight, detailWidth)
      : targetFor(view, scale, droplet, detailHeight, hoverHeight, detailWidth, this.host.dataset.palette === "solid",
        this.host.hasAttribute("data-reminder-pill"));
    const keys = Object.keys(target) as (keyof Profile)[];
    if (this.#target && keys.every(key => target[key] === this.#target![key])
      && !((motion.matches || settle) && this.#frame)) {
      if (this.#current && (this.#viewportWidth !== innerWidth || this.#anchor !== (this.host.dataset.position ?? ""))) this.#paint(this.#current, this.host.hasAttribute("data-bending"));
      return;
    }
    this.host.style.setProperty("--content-width", `${target.w}px`);
    this.host.style.setProperty("--content-height", `${target.h}px`);
    cancelAnimationFrame(this.#frame);
    this.#frame = 0;
    const start = this.#current;
    const rebound = view === "idle" && !this.#target && this.host.hasAttribute("data-bending");
    this.#target = target;
    if (!start || settle || motion.matches || !start.w || !target.w || view === "charge" || view === "drop" || (!notch && view === "idle" && !rebound)) {
      this.#paint(target);
      return;
    }
    const startedAt = performance.now();
    let lastPaint = -Infinity;
    const envelope = notch ? undefined : envelopeOf(start, target);
    const animate = (at: number) => {
      const progress = clamp((at - startedAt) / (rebound ? motionDuration.close : motionDuration.open), 0, 1);
      const eased = progress === 1 ? 1 : notch ? easeNotch(progress) : easeInteraction(progress);
      if (progress === 1 || at - lastPaint >= frameInterval) {
        lastPaint = at;
        this.#paint(Object.fromEntries(keys.map(key =>
          [key, start[key] + (target[key] - start[key]) * eased])) as Profile, rebound && progress < 1,
          progress < 1 ? envelope : undefined);
      }
      this.#frame = progress < 1 ? requestAnimationFrame(animate) : 0;
    };
    this.#frame = requestAnimationFrame(animate);
  }

  #anchoredTarget(anchor: IslandAnchor, view: View, scale: number, detailHeight: number, detailWidth?: number): Profile {
    if (view === "idle") {
      const [w, h] = isSide(anchor) ? [idleLineHit, idleLength] : [cornerRadius, cornerRadius];
      return { w, h, radius: 0, line: 1, drop: 0, bowl: 0, shoulder: 0 };
    }
    if (view === "hover") {
      const [w, h] = anchoredHoverSize(anchor, scale);
      return { w, h, radius: 0, line: 0, drop: 0, bowl: 1, shoulder: 0 };
    }
    const profile = targetFor(view, scale, false, detailHeight, undefined, detailWidth, false,
      this.host.hasAttribute("data-reminder-pill"));
    if (view === "drop") {
      const { w, h } = dropZone(anchor, 0, true);
      return { ...profile, w, h, radius: 9 };
    }
    return profile;
  }

  #paintAnchored(profile: Profile, anchor: IslandAnchor, bending = false, region?: Profile): void {
    this.#current = profile;
    this.#anchor = this.host.dataset.position ?? "";
    this.host.toggleAttribute("data-bending", bending);
    const { x, y, w, h } = anchoredBounds(anchor, profile.w, profile.h);
    const ring = profile.line && !isSide(anchor) ? idleLineHit : undefined;
    const { body, rim, hole } = anchoredContour(anchor, profile, ring);
    Object.assign(this.host.style, { left: `${x}px`, top: `${y}px`, width: `${w}px`, height: `${h}px` });
    this.host.style.setProperty("--line-opacity", String(profile.line));
    this.#gradient.setAttribute("x2", String(w));
    this.#body.forEach(path => path.setAttribute("d", body));
    this.#rim.forEach(path => path.setAttribute("d", rim));
    this.#arc.forEach(path => path.setAttribute("d", ""));
    this.#cornerGlow.forEach(line => line.setAttribute("d", ring ? rim : ""));
    this.surface.style.clipPath = hole ? `path(evenodd, "${body} ${hole}")` : `path("${body}")`;
    if (region) {
      const outer = anchoredBounds(anchor, region.w, region.h);
      this.#send({ ...outer, radius: 0, pad: 0, anchor, ...(region.bowl ? { bowl: true } : {}) });
      return;
    }
    this.#send({ x, y, w, h, radius: profile.radius, pad: 0, anchor,
      ...(profile.bowl || ring ? { bowl: true } : {}), ...(ring ? { ring } : {}) });
  }

  #paint(profile: Profile, bending = false, region?: Profile): void {
    if (this.#notch) {
      this.#paintNotch(profile, bending);
      return;
    }
    this.#current = profile;
    this.host.toggleAttribute("data-bending", bending);
    this.#viewportWidth = innerWidth;
    this.#anchor = this.host.dataset.position ?? "";
    // [Claude 2026-11-30] Pulau menempel ke sisi sesuai posisi (jendela juga digeser backend ke sisi monitor).
    const anchor = this.host.dataset.position;
    const x = anchor === "top-left" ? edgeGap : anchor === "top-right" ? innerWidth - profile.w - edgeGap : (innerWidth - profile.w) / 2;
    const { body, rim, arc } = contour(profile);
    Object.assign(this.host.style, { top: "", left: `${x}px`, width: `${profile.w}px`, height: `${profile.h}px` });
    this.host.style.setProperty("--line-opacity", String(profile.line));
    this.#gradient.setAttribute("x2", String(profile.w));
    this.#body.forEach(path => path.setAttribute("d", body));
    this.#rim.forEach(path => path.setAttribute("d", rim));
    this.#arc.forEach(path => path.setAttribute("d", arc));
    // Keep content inside the changing contour. The glowline uses a larger click target.
    this.surface.style.clipPath = this.#target?.line && !bending ? "" : `path("${body}")`;
    const round = (value: number) => Math.round(value * 10) / 10;
    // [Claude 2026-11-30] Garis idle: area klik hanya setinggi glow (idleLineHit) dan tanpa padding region, supaya tab
    // browser di bawah garis tetap bisa diklik (sebelumnya 16 px + padding 16 px = 48 px fisik di skala 150%).
    const restingLine = profile.line === 1 && !bending;
    const shape: IslandShape = restingLine
      ? { x: round(x), y: 0, w: round(profile.w), h: idleLineHit, radius: 0, pad: 0 }
      : { x: round(x), y: 0, w: round(profile.w), h: round(profile.h), radius: round(Math.min(profile.radius, profile.h / 2)) };
    // [Claude 2026-11-30] Mangkuk diam: region elips agar sudut kosong kiri/kanan tidak menghalangi klik.
    if (profile.bowl === 1 && !bending && !restingLine) shape.bowl = true; // garis idle bukan mangkuk
    if (region) {
      // Amplop: kotak yang menampung semua bentuk selama animasi, sejajar dengan sisi yang sama seperti pulau.
      const ex = anchor === "top-left" ? edgeGap : anchor === "top-right" ? innerWidth - region.w - edgeGap : (innerWidth - region.w) / 2;
      this.#send({ x: round(ex), y: 0, w: round(region.w), h: round(region.h), radius: 0 });
      return;
    }
    this.#send(shape);
  }

  #paintNotch(profile: Profile, bending: boolean): void {
    this.#current = profile;
    this.#viewportWidth = innerWidth;
    this.#anchor = this.host.dataset.position ?? "";
    this.host.toggleAttribute("data-bending", bending);
    const { w, h, radius, shoulder } = profile;
    const x = this.#anchor === "top-left" ? edgeGap
      : this.#anchor === "top-right" ? innerWidth - w - edgeGap : (innerWidth - w) / 2;
    Object.assign(this.host.style, { top: "", left: `${x}px`, width: `${w}px`, height: `${h}px` });
    this.host.style.setProperty("--line-opacity", "0");
    const body = w ? notchOutline(w, h, shoulder, radius) + " Z" : "";
    this.#body.forEach(path => path.setAttribute("d", body));
    this.#notchPaths.forEach((path, index) => path.setAttribute("d", w
      ? notchOutline(w, h, shoulder, radius, [0.8, 2.4, 4.4][index]) : ""));
    const clip = w ? `path("${body.replace(/\s+/g, " ")}")` : "";
    this.surface.style.clipPath = clip;
    this.host.style.setProperty("--notch-clip", clip || "none");
    const round = (value: number) => Math.round(value * 10) / 10;
    this.#send({ x: round(x), y: 0, w: round(w), h: round(h), radius: round(radius),
      pad: 0, notchShoulder: round(shoulder) });
  }

  #send(shape: IslandShape): void {
    const key = JSON.stringify(shape);
    if (key !== this.#lastSent) {
      this.#lastSent = key;
      this.publish(shape);
    }
  }
}
