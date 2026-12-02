import { t, th, locale } from "./i18n";
const stages = [
  [0, "seed", 0, 0], [1, "sprout", 15, 1], [3, "leafy_shoot", 25, 4],
  [7, "young_plant", 37, 8], [14, "sapling", 48, 12], [30, "tree", 63, 20],
  [60, "leafy_tree", 77, 32], [90, "flowering_tree", 86, 44], [180, "fruit_tree", 98, 60],
  [400, "fruit_tree", 105, 80],
] as const;

export function plantGrowth(days: number) {
  const day = Math.max(0, Math.min(400, Math.floor(days)));
  const upcoming = stages.findIndex(stage => stage[0] > day);
  const index = (upcoming < 0 ? stages.length : upcoming) - 1;
  const [start, name, height, leaves] = stages[index];
  const next = stages[index + 1];
  const progress = next ? (day - start) / (next[0] - start) : 0;
  return {
    stage: start, name: t(name), next: index < 8 && next ? t(next[1]) : undefined, remaining: next ? next[0] - day : 0,
    height: height + ((next?.[2] ?? height) - height) * progress,
    leaves: leaves + ((next?.[3] ?? leaves) - leaves) * progress,
  };
}

const leaf = "M0 0Q-6 -5 0 -12Q7 -6 0 0Z";
const canopy = ["var(--plant-light)", "var(--plant-mid)", "var(--plant-deep)"];
const ground = 115;

function drawPlant(days: number, falling: boolean): string {
  const { height, leaves } = plantGrowth(days);
  const top = ground - height;
  const tree = Math.max(0, (height - 30) / 75);
  const branches = Array.from({ length: 6 }, (_, i) => {
    const y = top + 12 + i * height / 13;
    const span = tree * (23 + i * 4) * (i % 2 ? 1 : -1);
    return height > 30 ? `<path d="M80 ${y + 13} Q${80 + span * .65} ${y + 4} ${80 + span} ${y - 8}"/>` : "";
  }).join("");
  const maturity = Math.min(1, Math.max(0, (height - 24) / 17));
  const foliage = Array.from({ length: Math.ceil(leaves) }, (_, i) => {
    const side = i % 2 ? 1 : -1;
    const swirl = i * 2.399963 + .5;
    const level = ((i * 37) % 79) / 78;
    const spread = Math.sin(level * Math.PI) * (21 + 32 * tree);
    const x = 80 + 2 * side * (1 - maturity) + Math.cos(swirl) * spread * (.38 + .62 * tree) * maturity;
    const y = top + (Math.floor(i / 2) * 5 + 4) * (1 - maturity) + (11 + level * height * .52) * maturity;
    const angle = side * (35 + 9 * i) * (1 - maturity) + Math.sin(swirl) * 85 * maturity;
    const size = (.74 + (.08 + tree * .35 + (i % 4) * .13) * maturity) * Math.min(1, leaves - i);
    return `<path fill="${canopy[i % 3]}" d="${leaf}" transform="translate(${x.toFixed(1)} ${y.toFixed(1)}) rotate(${angle.toFixed(1)}) scale(${size.toFixed(2)})"/>`;
  }).join("");
  const fruit = days >= 180;
  const ornaments = days >= 90 ? Array.from({ length: fruit ? 10 + Math.min(6, Math.floor((days - 180) / 22))
    : 3 + Math.floor((days - 90) / 14) }, (_, i) => {
    const x = 80 + Math.cos(i * 2.4) * (14 + (i % 5) * 7);
    const y = top + 13 + ((i * 17) % 41);
    return fruit ? `<path stroke="var(--plant-mid)" d="M${x} ${y}l1 -3"/><circle fill="var(--plant-fruit)" cx="${x}" cy="${y + 2}" r="3.2"/>`
      : `<g fill="var(--plant-flower)" transform="translate(${x} ${y})"><circle r="2.8"/><circle cy="2.4" r="2"/><circle cx="2.4" r="2"/></g>`;
  }).join("") : "";
  const fallen = falling ? [-23, 0, 21].map((x, i) =>
    `<g class="streak-falling" style="--fall-delay:${i * 40}ms"><path fill="${canopy[i]}" d="${leaf}" transform="translate(${80 + x} ${70 + i * 11}) rotate(${30 - i * 32})"/></g>`).join("") : "";
  return `<svg viewBox="0 0 160 124" aria-hidden="true" focusable="false">
    <ellipse cx="80" cy="116" rx="37" ry="6" fill="var(--plant-soil)"/>
    <path d="M58 116h9m25 1h9m-27 2h6" stroke="var(--plant-bark)" stroke-linecap="round"/>
    ${height ? `<g fill="none" stroke="var(--plant-bark)" stroke-linecap="round">
      <path stroke-width="${1.5 + 4 * tree}" d="M80 ${ground} Q${76 + tree * 5} ${(ground + top) / 2} 80 ${top}"/>
      <g stroke-width="${1 + tree}">${branches}</g></g>
      <g class="streak-foliage">${foliage}${ornaments}</g>`
      : '<ellipse class="streak-seed" cx="80" cy="112" rx="5" ry="3" fill="var(--plant-fruit)" transform="rotate(-20 80 112)"/>'}
    ${fallen}</svg>`;
}

export function plantMarkup(days: number, best: number, relapsed: boolean, falling: boolean): string {
  const growth = plantGrowth(days);
  return `<figure class="streak-plant" data-plant-days="${days}" data-plant-stage="${growth.stage}">${drawPlant(days, falling)}
    <figcaption><strong>${growth.name}</strong>
      ${growth.next ? `<span>${th("plant_next", { count: growth.remaining, stage: growth.next.toLocaleLowerCase(locale()) })}</span>` : ""}
      ${relapsed ? `<span>${th("your_best_tree")} ${plantGrowth(best).name}</span>` : ""}
    </figcaption></figure>`;
}
