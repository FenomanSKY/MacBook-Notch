import { th, locale } from "./i18n";
import type { NotificationItem } from "./contract";
import { escape, imageUrl } from "./format";
import { icon } from "./icons";
import { appKey } from "./preferences";

type Entry = { key: string; item: NotificationItem; unread: boolean };
type Allowed = (item: Pick<NotificationItem, "appName">) => boolean;
const storageKey = "drop-panels:notifications";
const limit = 50;
const relativeFormats = new Map<string, Intl.RelativeTimeFormat>();
function relativeTime(): Intl.RelativeTimeFormat {
  const key = locale();
  let formatter = relativeFormats.get(key);
  if (!formatter) {
    formatter = new Intl.RelativeTimeFormat(key, { numeric: "auto" });
    relativeFormats.set(key, formatter);
  }
  return formatter;
}

function valid(entry: unknown): entry is Entry {
  const value = entry as Partial<Entry> | null;
  const item = value?.item;
  return !!item && typeof value.key === "string" && typeof value.unread === "boolean"
    && [item.id, item.appName, item.title, item.body].every(text => typeof text === "string")
    && Number.isFinite(item.time) && Math.abs(item.time) <= 8.64e15
    && (item.appIcon === null || typeof item.appIcon === "string")
    && (item.appId == null || typeof item.appId === "string");
}

export class Notifications {
  #entries: Entry[] = [];
  // Simpan jumlah dari item lama yang keluar dari riwayat, tanpa menyimpan isi pesannya.
  #olderUnread = new Map<string, number>();
  #revision = 0;

  constructor() {
    try {
      const saved = JSON.parse(localStorage.getItem(storageKey) ?? "null") as { entries?: unknown; olderUnread?: unknown } | null;
      const entries = Array.isArray(saved) ? saved : saved?.entries;
      if (Array.isArray(entries)) this.#entries = entries.filter(valid).slice(0, limit);
      if (Array.isArray(saved?.olderUnread)) {
        for (const pair of saved.olderUnread) {
          if (Array.isArray(pair) && typeof pair[0] === "string" && Number.isSafeInteger(pair[1]) && pair[1] > 0) {
            this.#olderUnread.set(pair[0], pair[1]);
          }
        }
      }
    } catch { /* Riwayat tetap tersedia selama sesi. */ }
  }

  get entries(): readonly Entry[] { return this.#entries; }
  get revision(): number { return this.#revision; }

  add(item: NotificationItem): boolean {
    const key = JSON.stringify([item.appId ?? appKey(item.appName), item.id, item.time]);
    if (this.#entries.some(entry => entry.key === key)) return false;
    const evicted = this.#entries[limit - 1];
    if (evicted?.unread) {
      const app = appKey(evicted.item.appName);
      const count = this.#olderUnread.get(app) ?? 0;
      this.#olderUnread.set(app, Math.min(Number.MAX_SAFE_INTEGER, count + 1));
    }
    this.#entries = [{ key, item, unread: true }, ...this.#entries].slice(0, limit);
    this.#save();
    return true;
  }

  unreadCount(allowed: Allowed): number {
    let count = this.#entries.filter(entry => entry.unread && allowed(entry.item)).length;
    for (const [appName, older] of this.#olderUnread) {
      if (allowed({ appName })) count = Math.min(Number.MAX_SAFE_INTEGER, count + older);
    }
    return count;
  }

  markRead(allowed: Allowed): void {
    if (!this.unreadCount(allowed)) return;
    for (const entry of this.#entries) {
      if (allowed(entry.item)) entry.unread = false;
    }
    for (const appName of this.#olderUnread.keys()) {
      if (allowed({ appName })) this.#olderUnread.delete(appName);
    }
    this.#save();
  }

  remove(key: string): void {
    this.#entries = this.#entries.filter(entry => entry.key !== key);
    this.#save();
  }

  #save(): void {
    this.#revision++;
    try { localStorage.setItem(storageKey, JSON.stringify({ entries: this.#entries, olderUnread: [...this.#olderUnread] })); }
    catch { /* Riwayat tetap tersedia selama sesi. */ }
  }
}

export function paintNotificationTimes(container: HTMLElement, now: number): void {
  for (const time of container.querySelectorAll<HTMLTimeElement>("[data-notification-time]")) {
    const minutes = Math.max(0, Math.floor((now - Date.parse(time.dateTime)) / 60_000));
    const text = minutes < 60 ? relativeTime().format(-minutes, "minute") :
      minutes < 1440 ? relativeTime().format(-Math.floor(minutes / 60), "hour") : relativeTime().format(-Math.floor(minutes / 1440), "day");
    if (time.textContent !== text) time.textContent = text;
  }
}

export function notificationStack(entries: readonly Entry[], showBody: boolean, unread: number): string {
  const groups = new Map<string, Entry[]>();
  for (const entry of entries) {
    const key = appKey(entry.item.appId || entry.item.appName);
    const group = groups.get(key);
    if (group) group.push(entry);
    else groups.set(key, [entry]);
  }
  return `<div class="notification-toolbar"><h2 id="notification-title">${th("notifications")}</h2>
    <button type="button" class="minor-button" data-notification-read ${unread ? "" : "disabled"}>${th("mark_all_as_read")}</button>
    </div>${groups.size ? [...groups.values()].map(group => {
      const app = group[0].item;
      const appIcon = imageUrl(app.appIcon);
      return `<section class="notification-group">
        <h3>${appIcon ? `<img src="${appIcon}" alt="">` : ""} <span>${escape(app.appName)}</span> ${group.length > 1 ? `<small>${group.length}</small>` : ""}</h3>
        <ul>${group.map(({ item, key, unread }) => `<li class="notification-item" ${unread ? "data-unread" : ""}>
          <div><strong>${escape(item.title || app.appName)}</strong>
            ${showBody && item.body ? `<p>${escape(item.body)}</p>` : ""}
            <time datetime="${new Date(item.time).toISOString()}" data-notification-time></time></div>
          <button type="button" class="icon-button" data-notification-remove="${escape(key)}" aria-label="${th("dismiss_notification_item")}" title="${th("dismiss_notification_item")}">${icon("trash", 15)}</button>
        </li>`).join("")}</ul></section>`;
    }).join("") : `<p class="notification-empty" role="status">${th("no_notifications_yet")}</p>`}`;
}
