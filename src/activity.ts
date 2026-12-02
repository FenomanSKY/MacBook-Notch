import { t, th } from "./i18n";
import { hexGlow } from "./appearance";
import type { NoteReminder } from "./note-reminders";
import type { NotificationItem } from "./contract";
import { escape, imageUrl } from "./format";
import { icon, type Glyph } from "./icons";

export type Activity = {
  id: string;
  glyph: Glyph;
  title: string;
  body: string;
  notification?: NotificationItem;
  reminder?: "eye" | "water";
  noteReminder?: NoteReminder;
  prayer?: boolean;
  accent?: string | null;
};

export class Activities {
  #queue: Activity[] = [];
  #current?: Activity;
  #timer = 0;
  #available = false;

  constructor(private duration: (activity: Activity) => number, private changed: () => void) {}

  get current(): Activity | undefined { return this.#available ? this.#current : undefined; }
  get pending(): number { return this.#queue.length; }

  available(value: boolean): void {
    if (value === this.#available) return;
    this.#available = value;
    clearTimeout(this.#timer);
    if (value) this.#advance();
    else if (this.#current) {
      this.#queue.unshift(this.#current);
      this.#current = undefined;
    }
  }

  add(activity: Activity): void {
    if (this.#current?.id === activity.id || this.#queue.some(item => item.id === activity.id)) return;
    this.#queue.push(activity);
    this.#advance();
  }

  dismiss(): void {
    clearTimeout(this.#timer);
    this.#current = undefined;
    this.#advance();
  }

  keep(include: (activity: Activity) => boolean): void {
    this.#queue = this.#queue.filter(include);
    if (this.#current && !include(this.#current)) this.dismiss();
  }

  clear(): void {
    this.#queue = [];
    this.dismiss();
  }

  #advance(): void {
    if (!this.#available) return;
    if (!this.#current) {
      this.#current = this.#queue.shift();
      if (this.#current) this.#timer = window.setTimeout(() => this.dismiss(), this.duration(this.#current));
    }
    this.changed();
  }
}

export function activityMarkup(activity: Activity, showBody: boolean, pending: number, snoozeMin: number): string {
  const notification = activity.notification;
  const image = imageUrl(notification?.appIcon ?? null);
  const source = notification?.appName ?? (activity.noteReminder ? t("notes") : "");
  if (activity.prayer || activity.reminder || activity.noteReminder) {
    const snooze = activity.noteReminder ? snoozeMin : 5;
    return '<div class="live-card reminder-pill"><span class="reminder-mark">' + icon("panels", 20) +
      '</span><span class="activity-copy" role="status"><strong>' + escape(activity.title) + '</strong><span class="activity-description">' +
      escape(activity.body) + '</span></span>' +
      (activity.prayer ? "" : `<button class="reminder-action" type="button" data-live="snooze" aria-label="${th("snooze_minutes", { count: snooze })}" title="${th("snooze_minutes", { count: snooze })}">` + icon("timer", 16) + '</button>') +
      '<button class="reminder-action reminder-done" type="button" data-live="' + (activity.prayer ? "dismiss" : "done") +
      '" aria-label="' + (activity.prayer ? t("dismiss_prayer_reminder") : t("done")) + '" title="' +
      (activity.prayer ? t("dismiss_prayer_reminder") : t("done")) + '">' + icon(activity.prayer ? "moon" : "check", 17) + '</button></div>';
  }
  const heading = source ? '<span class="activity-app">' + escape(source) + '</span>' : "";
  const accent = hexGlow(activity.accent);
  const style = accent ? ' data-accent style="--activity-color:' + accent + '"' : "";
  const body = notification && !showBody ? "" : activity.body;
  const content = (image ? '<img src="' + image + '" alt="">' : icon(activity.glyph, 20)) +
    '<span class="activity-copy">' + heading + '<strong>' + escape(activity.title) + '</strong>' +
    (body ? '<span class="activity-description">' + escape(body) + '</span>' : '') + '</span>';
  return '<div class="live-card"' + style + '><button type="button" class="activity-main" data-live="dismiss" title="' + th("dismiss_notification") + '">' + content +
    (pending ? `<span class="activity-queue" aria-label="${th("queued_notifications", { count: pending })}">+${pending}</span>` : '') +
    `<span class="sr-only">${th("dismiss_notification")}</span>` + icon("remove", 16) + '</button></div>';
}
