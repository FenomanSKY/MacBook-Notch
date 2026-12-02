export const notchIdle = { w: 184, h: 30, radius: 14, shoulder: 7 };
export const notchHover = { w: 460, clean: 160, dense: 244, radius: 24, shoulder: 12 };
export const notchToastRow = 42;

export const notchOverlay = `<svg class="notch-outline" aria-hidden="true">
  <path class="notch-border"/><path class="notch-highlight"/><path class="notch-accent" pathLength="100"/>
</svg>`;

/** The shoulders turn inward around (0,s) and (w,s). The lower corners turn around (s+r,h-r) and its reflection.
 * Offsetting changes the radii while keeping these four centers and the tangents fixed. */
export function notchOutline(w: number, h: number, s: number, r: number, inset = 0): string {
  const left = s + inset;
  const right = w - left;
  const bottom = h - inset;
  const shoulder = s + inset;
  const corner = r - inset;
  const atBezel = Math.sqrt(shoulder * shoulder - s * s);
  return `M ${atBezel} 0 A ${shoulder} ${shoulder} 0 0 1 ${left} ${s}
    V ${h - r} A ${corner} ${corner} 0 0 0 ${s + r} ${bottom}
    H ${w - s - r} A ${corner} ${corner} 0 0 0 ${right} ${h - r}
    V ${s} A ${shoulder} ${shoulder} 0 0 1 ${w - atBezel} 0`;
}

export function insideNotch(x: number, y: number, w: number, h: number, s: number, r: number): boolean {
  if (y < 0 || y >= h) return false;
  const depth = y - (h - r);
  const inset = y < s ? Math.sqrt(s * s - (s - y) ** 2)
    : depth > 0 ? s + r - Math.sqrt(r * r - depth * depth) : s;
  return x >= inset && x < w - inset;
}
