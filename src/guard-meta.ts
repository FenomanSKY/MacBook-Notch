// [Diubah oleh Gemini - 2026-12-01] Helper ringan Guard/Streak tanpa memuat quotes.json & encouragement.json (48 KB) saat startup.
import { t } from "./i18n";
import { ACHIEVEMENTS, type AchievementId, type Settings } from "./contract";

export type GuardOptions = NonNullable<Settings["guard"]>;
export const defaultGuard: GuardOptions = {
  enabled: true, screenTime: true, alerts: true, quoteKinds: ["ayat", "tokoh"], nudgeWhilePending: true,
};

export const dayMs = 86_400_000;
export const dayAchievements = ACHIEVEMENTS.filter(id => id.startsWith("d")).map(id => Number(id.slice(1)));

export const achievementNames: Record<AchievementId, string> = {
  get d1() { return t("one_day"); }, get d3() { return t("three_days"); }, get d7() { return t("one_week"); },
  get d14() { return t("two_weeks"); }, get d21() { return t("three_weeks"); }, get d30() { return t("thirty_days"); },
  get d60() { return t("sixty_days"); }, get d90() { return t("ninety_days"); }, get d180() { return t("one_hundred_eighty_days"); },
  get d365() { return t("one_year"); }, get r1() { return t("back_on_track"); }, get r10() { return t("ten_refocuses"); },
  get r50() { return t("fifty_refocuses"); }, get r100() { return t("one_hundred_refocuses"); }, get best() { return t("new_personal_best"); },
};

export function dateKey(at: number): string {
  const date = new Date(at);
  return [date.getFullYear(), String(date.getMonth() + 1).padStart(2, "0"), String(date.getDate()).padStart(2, "0")].join("-");
}

export function duration(sec: number): string {
  const minutes = Math.floor(sec / 60);
  const hours = Math.floor(minutes / 60);
  return hours ? t("hour_compact", { count: hours }) + " " + t("minute_compact", { count: minutes % 60 })
    : minutes ? t("minute_compact", { count: minutes }) : t("second_compact", { count: sec });
}

export function countdown(at: number, now: number): string {
  const seconds = Math.max(0, Math.ceil((at - now) / 1000));
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}
