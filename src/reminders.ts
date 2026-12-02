import { t, th } from "./i18n";
import type { Activity } from "./activity";
import type { Preferences } from "./preferences";
import { clock } from "./format";
import { day, prayerTimes, type Prayer } from "./prayer";

const minute = 60000;
const storage = "glass-island:prayer-alert";
const breaks = {
  eye: { glyph: "eye", get title() { return t("rest_your_eyes"); }, get body() { return t("look_20_feet_away_for_20_seconds"); } },
  water: { glyph: "water", get title() { return t("time_to_hydrate"); }, get body() { return t("get_a_glass_of_water"); } },
} as const;
type Break = keyof typeof breaks;

export class Reminders {
  #due: Partial<Record<Break, number>> = {};
  #intervals: Partial<Record<Break, number>> = {};
  #fired = new Set<number>();
  #dateFormat: Intl.DateTimeFormat;
  #cacheKey = "";
  #today: Prayer[] = [];
  #tomorrow: Prayer[] = [];

  constructor(private mock: boolean, private publish: (item: Activity) => void) {
    this.#dateFormat = new Intl.DateTimeFormat("en-CA", {
      year: "numeric", month: "2-digit", day: "2-digit", ...(mock ? { timeZone: "Asia/Jakarta" } : {}),
    });
    if (!mock) {
      try {
        const saved = JSON.parse(localStorage.getItem(storage) ?? "[]") as number[];
        if (Array.isArray(saved)) this.#fired = new Set(saved.filter(time => Number.isFinite(time) && time > Date.now() - day));
      } catch { /* A new session can start without storage. */ }
    }
  }

  update(config: Preferences["reminders"], now: number): void {
    for (const kind of ["eye", "water"] as const) {
      const interval = (kind === "eye" ? config.eyeEnabled && config.eyeEveryMin : config.waterEnabled && config.waterEveryMin) || 0;
      if (this.#intervals[kind] !== interval) {
        this.#intervals[kind] = interval;
        this.#due[kind] = interval ? now + interval * minute : undefined;
      }
    }
  }

  finish(kind: Break, snooze: boolean, now: number): void {
    const interval = this.#intervals[kind];
    if (interval) this.#due[kind] = now + (snooze ? 5 : interval) * minute;
  }

  upcoming() {
    return (Object.keys(breaks) as Break[]).flatMap(kind => {
      const at = this.#due[kind];
      return at === undefined ? [] : [{ kind, at, title: breaks[kind].title }];
    });
  }

  reschedule(kind: Break, at: number, now: number): boolean {
    if (!this.#intervals[kind] || !Number.isFinite(at) || at <= now) return false;
    this.#due[kind] = at;
    return true;
  }

  seedEye(now: number): void { this.#due.eye = now; }

  tick(config: Preferences["reminders"], coords: { lat: number; lon: number } | null, now: number, city?: string): void {
    for (const kind of ["eye", "water"] as const) {
      if (now < (this.#due[kind] ?? Infinity)) continue;
      this.finish(kind, false, now);
      const text = breaks[kind];
      this.publish({ id: kind, reminder: kind, glyph: text.glyph, get title() { return text.title; }, get body() { return text.body; } });
    }
    if (!config.prayerEnabled || !coords) return;
    const { next } = this.schedule(coords, now);
    if (next?.time == null || this.#fired.has(next.time) || now < next.time - config.prayerAlertMin * minute) return;
    this.#fired.add(next.time);
    if (!this.mock) {
      try {
        this.#fired = new Set([...this.#fired].filter(time => time > now - day));
        localStorage.setItem(storage, JSON.stringify([...this.#fired]));
      } catch { /* De-duplicate in memory if storage is unavailable. */ }
    }
    const time = this.label.bind(this);
    this.publish({ id: "prayer:" + next.time, glyph: "moon", get title() { return t("for_prayer", { name: next.name }); },
      get body() { return (city || t("device_location")) + " · " + time(next.time); }, prayer: true });
  }

  schedule(coords: { lat: number; lon: number }, now: number): { today: Prayer[]; next?: Prayer } {
    const date = this.#dateFormat.format(now);
    const key = [date, coords.lat, coords.lon].join("/");
    if (key !== this.#cacheKey) {
      this.#cacheKey = key;
      const parts = Object.fromEntries(this.#dateFormat.formatToParts(now).map(part => [part.type, part.value]));
      const start = Date.UTC(Number(parts.year), Number(parts.month) - 1, Number(parts.day));
      this.#today = prayerTimes(start, coords.lat, coords.lon);
      this.#tomorrow = prayerTimes(start + day, coords.lat, coords.lon);
    }
    const upcoming = (item: Prayer) => item.time !== null && now < item.time + minute;
    return { today: this.#today, next: this.#today.find(upcoming) ?? this.#tomorrow.find(upcoming) };
  }

  label(time: number | null): string {
    return time === null ? "—" : clock(time, { hour: "2-digit", minute: "2-digit", hourCycle: "h23" }, this.mock).replace(".", ":");
  }

  markup(coords: { lat: number; lon: number } | null, now: number): string {
    if (!coords) return `<section class="prayer"><h2>${th("prayer_times")}</h2><p class="empty">${th("weather_coordinates_unavailable")}</p></section>`;
    const { today, next } = this.schedule(coords, now);
    const tomorrow = next && !today.includes(next) ? `<span>${th("tomorrow")} ` + next.name + ' ' + this.label(next.time) + '</span>' : "";
    return `<section class="prayer"><div class="subheading"><h2>${th("prayer_times")}</h2>` + tomorrow +
      '</div><div class="prayer-hours">' + today.map(item =>
        '<div' + (next === item ? ' aria-current="time"' : "") + '><span>' + item.name +
        '</span><strong>' + this.label(item.time) + '</strong>' +
        (next === item ? `<span class="sr-only">${th("next")}</span>` : '') + '</div>').join("") + '</div></section>';
  }
}
