export const motionEasing = "cubic-bezier(0.22, 1, 0.36, 1)";
export const motionDuration = { control: 120, content: 160, close: 220, open: 320 } as const;

// Invert the time axis of the same cubic Bézier used by CSS and Web Animations.
export function easeInteraction(progress: number): number {
  let lo = 0;
  let hi = 1;
  for (let i = 0; i < 12; i++) {
    const t = (lo + hi) / 2;
    const x = 3 * (1 - t) ** 2 * t * .22 + 3 * (1 - t) * t ** 2 * .36 + t ** 3;
    if (x < progress) lo = t;
    else hi = t;
  }
  const t = (lo + hi) / 2;
  return 1 - (1 - t) ** 3;
}
