import { t, th } from "./i18n";
import { dateLabel, dateTimeInput, localDay, longDate, monthDays, parseDateTime, shiftMonth } from "./calendar-date";
import { tabs as tabMetadata, type Tab } from "./panel";
import type { Note, NoteTask } from "./contract";
import { clock, escape } from "./format";
import { icon, type Glyph } from "./icons";
import { maxNotes, newNote, noteId, type NotesStore } from "./notes-store";
import { agendaByDate, holidayAgenda, moveSchedule, noteAgenda, resolveTarget, taskGroups, toggleTask,
  type AgendaEntry, type AgendaKind, type NoteLink } from "./schedule";

const kinds: Record<AgendaKind, { label: string; glyph: Glyph }> = {
  task: { get label() { return t("tasks"); }, glyph: "tasks" }, note: { get label() { return t("notes"); }, glyph: "note" },
  holiday: { get label() { return t("public_holiday"); }, glyph: "spark" }, prayer: { get label() { return t("prayer"); }, glyph: "moon" },
  reminder: { get label() { return t("reminders"); }, glyph: "bell" }, focus: { get label() { return t("focus"); }, glyph: "timer" },
  streak: { get label() { return t("streak"); }, glyph: "bolt" },
};

function targetAttrs({ noteId, taskId }: NoteLink): string {
  return `data-agenda-note="${escape(noteId)}"${taskId ? ` data-agenda-task="${escape(taskId)}"` : ""}`;
}

function targetFrom(row: HTMLElement): NoteLink {
  return { noteId: row.dataset.agendaNote!, taskId: row.dataset.agendaTask };
}

function checkable(done: boolean, title: string): string {
  return `<button type="button" class="agenda-check" data-planner="check" aria-pressed="${done}" aria-label="${th(done ? "task_reopen_named" : "task_complete_named", { title })}">
    ${done ? icon("check", 13) : ""}</button>`;
}

function action(key: string, glyph: Glyph, label: string): string {
  return `<button type="button" class="icon-button" data-planner="${key}" title="${label}" aria-label="${label}">${icon(glyph, 15)}</button>`;
}

const homeShortcuts: { label: string; glyph: Glyph; targets: Tab[] }[] = [
  { get label() { return t("focus"); }, glyph: "timer", targets: ["focus"] },
  { get label() { return t("tasks_calendar"); }, glyph: "calendar", targets: ["todo", "calendar"] },
  { get label() { return t("notes"); }, glyph: "note", targets: ["notes"] },
  { get label() { return t("music_sound"); }, glyph: "music", targets: ["music"] },
  { get label() { return t("files"); }, glyph: "folder", targets: ["file", "convert", "compress"] },
  { get label() { return t("clipboard"); }, glyph: "clipboard", targets: ["clipboard"] },
  { get label() { return t("streak"); }, glyph: "bolt", targets: ["streak"] },
  { get label() { return t("settings"); }, glyph: "gear", targets: ["settings"] },
];

import { homeVoiceMarkup } from "./voice";

export type PlannerOptions = {
  notes: NotesStore;
  now: () => number;
  jakarta: boolean;
  notesEnabled: () => boolean;
  autoHide: () => boolean;
  clipboardAvailable: () => boolean;
  shortcutTabs: () => Tab[];
  pinNote: (id: string) => void;
  openNote: (target: NoteLink) => void;
  supplemental: (date: string) => AgendaEntry[];
  moveReminder: (kind: NonNullable<AgendaEntry["reminder"]>, at: number) => boolean;
};

export class Planner {
  #date = "";
  #day = "";
  #version = 0;
  #noteVersion = -1;
  #notes: AgendaEntry[] = [];
  #editor?: { target?: NoteLink; reminder?: AgendaEntry["reminder"]; at?: number };
  #carried?: NoteLink;

  constructor(private options: PlannerOptions) {}

  #now() { return this.options.now(); }
  #zone() { return this.options.jakarta ? "Asia/Jakarta" : undefined; }
  #today() { return localDay(this.#now(), this.#zone()); }
  #time(at: number) {
    return clock(at, { hour: "2-digit", minute: "2-digit", hourCycle: "h23" }, this.options.jakarta).replace(".", ":");
  }

  invalidate() { this.#version++; }

  select(at: number) {
    this.#date = localDay(at, this.#zone());
    this.#editor = undefined;
  }

  #entries(date: string) {
    if (this.#noteVersion !== this.#version) {
      this.#noteVersion = this.#version;
      this.#notes = this.options.notes.loaded ? noteAgenda(this.options.notes.doc) : [];
    }
    return [...(this.options.notesEnabled() ? this.#notes : []), ...holidayAgenda(date.slice(0, 7)), ...this.options.supplemental(date)];
  }

  bowl() {
    const now = this.#now();
    const today = this.#today();
    const entries = this.#entries(today);
    const next = entries.filter(item => !item.done && item.at !== undefined &&
      (item.kind === "note" || item.kind === "task" || item.kind === "prayer" || item.kind === "reminder") &&
      item.at > now && item.at <= now + 60 * 60_000).sort((a, b) => a.at! - b.at!)[0];
    const scheduled = entries.filter(item => item.kind !== "streak" && item.kind !== "focus");
    return { hasAgenda: agendaByDate(scheduled, this.#zone()).has(today), next,
      label: next ? this.#time(next.at!) + " · " + next.title : "" };
  }

  render(container: HTMLElement, tab: "home" | "todo" | "calendar", fresh = false): void {
    const now = this.#now();
    const today = this.#today();
    if (!this.#date || this.#date === this.#day && this.#day !== today) this.#date = today;
    this.#day = today;
    if (fresh) {
      container.dataset.planKey = "";
      if (tab === "home") container.innerHTML = `<div class="home-grid"><section class="home-identity">
        <span class="home-mark">${icon("panels", 24)}</span><time data-home-time></time>
        <time class="home-date" data-home-date></time>
        <label class="home-switch" title="${th("hide_drop_panels_when_an_app_is_full_screen")}"><input type="checkbox" data-auto-hide role="switch">${th("auto_hide")}</label>
        </section><div class="home-actions" data-home-actions></div>
        <nav class="home-shortcuts" aria-label="${th("feature_shortcuts")}"></nav>${homeVoiceMarkup()}</div>`;
      else if (tab === "todo") container.innerHTML = `<form class="todo-add" data-plan-form="task">
        <input name="title" placeholder="${th("what_needs_doing")}" aria-label="${th("new_task")}" required>
        <input name="when" type="datetime-local" aria-label="${th("optional_date_and_time")}">
        <button class="agenda-add" type="submit" aria-label="${th("add_task")}">${icon("plus", 18)}</button>
        </form><div data-plan-status role="status"></div><div data-planner-list></div>`;
      else container.innerHTML = '<div data-planner-list></div><div data-plan-status role="status"></div>';
    }
    const key = [tab, this.#version, today, this.#date, Math.floor(now / 60_000),
      this.options.notesEnabled(), this.options.notes.loaded, this.options.notes.loadError,
      this.options.autoHide(), this.options.clipboardAvailable(), this.options.shortcutTabs().join(",")].join("/");
    if (tab === "home") {
      this.#updateHomeClock(container, now, today);
      const toggle = container.querySelector<HTMLInputElement>("[data-auto-hide]")!;
      if (!toggle.disabled) toggle.checked = this.options.autoHide();
    }
    if (container.dataset.planKey === key) return;
    // Keep in-progress edits and the keyboard target during clock ticks.
    if (!fresh && container.dataset.planKey && tab === "calendar" && container.querySelector("form")?.contains(document.activeElement)) return;
    container.dataset.planKey = key;
    if (tab === "home") {
      const next = this.options.notesEnabled() ? taskGroups(this.options.notes.doc, now, this.#zone()).next : undefined;
      this.#fill(container.querySelector("[data-home-actions]")!, this.#homeActions(next));
      this.#fill(container.querySelector(".home-shortcuts")!, this.#shortcuts());
    } else if (tab === "todo") {
      const list = container.querySelector<HTMLElement>("[data-planner-list]")!;
      list.setAttribute("aria-busy", String(!this.options.notes.loaded && !this.options.notes.loadError));
      this.#fill(list, this.#todos(now, today));
    } else {
      this.#fill(container.querySelector("[data-planner-list]")!, this.#calendar(today));
    }
  }

  #updateHomeClock(container: HTMLElement, now: number, today: string) {
    const at = this.#time(now);
    const time = container.querySelector<HTMLTimeElement>("[data-home-time]")!;
    if (time.textContent === at) return;
    time.textContent = time.dateTime = at;
    const date = container.querySelector<HTMLTimeElement>("[data-home-date]")!;
    date.dateTime = today;
    date.textContent = dateLabel(today, longDate);
  }

  #fill(slot: HTMLElement, html: string) {
    if (slot.dataset.markup === html) return;
    const active = document.activeElement as HTMLElement | null;
    const row = active?.closest<HTMLElement>("[data-agenda-note]");
    const day = active?.dataset.calendarDay;
    const control = active?.dataset.planner;
    const action = active?.dataset.action;
    const tab = active?.dataset.homeTab;
    const reminder = active?.closest<HTMLElement>("[data-agenda-reminder]")?.dataset.agendaReminder;
    const selector = row ? `[data-agenda-note="${CSS.escape(row.dataset.agendaNote!)}"]` +
      (row.dataset.agendaTask ? `[data-agenda-task="${CSS.escape(row.dataset.agendaTask)}"]` : ':not([data-agenda-task])')
      : reminder ? `[data-agenda-reminder="${CSS.escape(reminder)}"]` : "";
    const refocus = slot.contains(active) ? selector && control ? `${selector} [data-planner="${control}"]`
      : day ? `[data-calendar-day="${day}"]` : control ? `[data-planner="${control}"]` : action ? `[data-action="${action}"]` : tab ? `[data-home-tab="${tab}"]` : "" : "";
    slot.innerHTML = html;
    slot.dataset.markup = html;
    if (refocus) (slot.querySelector<HTMLElement>(refocus) ??
      slot.querySelector<HTMLElement>(`[data-calendar-day="${this.#date}"]`))?.focus({ preventScroll: true });
  }

  #shortcuts(): string {
    const available = this.options.shortcutTabs();
    const notes = this.options.notes.loaded ? this.options.notes.doc.notes : [];
    const sticky = notes.slice().sort((a, b) => Number(b.pinned) - Number(a.pinned) || b.updatedAt - a.updatedAt)[0];
    return homeShortcuts.map(({ targets, label, glyph }) => {
      const [tab, ...additional] = targets.filter(target => available.includes(target));
      if (!tab) return "";
      const display = tab === "calendar" ? t("calendar") : label;
      return `<div class="home-shortcut"><button type="button" data-home-tab="${tab}">${icon(glyph, 16)}
        <span>${display}</span></button>${additional.length ? `<details class="home-shortcut-menu">
          <summary title="${th("file_shortcut_options", { label })}" aria-label="${th("file_shortcut_options", { label })}">${icon("collapse", 13)}</summary>
          <div>${additional.map(key => `<button type="button" data-home-tab="${key}">${tabMetadata.find(item => item.key === key)!.label}</button>`).join("")}</div>
        </details>` : ""}${tab === "notes" && sticky
          ? `<button type="button" class="home-pin" data-planner="pin-note" data-agenda-note="${escape(sticky.id)}"
              title="${escape(sticky.title || t("untitled_note"))}" aria-label="${th("pin_note_title", { title: sticky.title || t("untitled_note") })}">${icon("sticky", 13)}</button>`
          : ""}</div>`;
    }).join("");
  }

  #homeActions(next?: { note: Note; task: NoteTask }): string {
    const card = (glyph: Glyph, title: string, subtitle: string, attrs: string) =>
      `<button type="button" class="quick-action" ${attrs}><span class="quick-glyph" data-glyph="${glyph}">${icon(glyph, 17)}</span>
        <span><strong>${escape(title)}</strong><small>${escape(subtitle)}</small></span></button>`;
    const task = next ? card("tasks", next.task.text, next.task.remindAt === null ? t("next_task") : t("at_time", { time: this.#time(next.task.remindAt) }),
      `data-planner="note" ${targetAttrs({ noteId: next.note.id, taskId: next.task.id })}`)
      : this.options.notesEnabled()
        ? card("tasks", t("next_task"), t("no_tasks_short"), 'data-action="home-todo"')
        : card("calendar", t("calendar"), t("view_todays_agenda"), 'data-action="calendar-today"');
    return card("timer", t("start_focus"), t("minutes", { count: 25 }), 'data-action="quick-focus"') + task +
      (this.options.clipboardAvailable()
        ? card("clipboard", t("clipboard"), t("open_clipboard_history"), 'data-action="home-clipboard"')
        : card("note", t("notes"), t("open_notes"), 'data-action="home-notes"'));
  }

  #todos(now: number, today: string): string {
    const { current, upcoming } = taskGroups(this.options.notes.doc, now, this.#zone());
    const rows = (items: typeof current) => items.map(({ note, task }) => {
      const day = task.remindAt === null ? today : localDay(task.remindAt, this.#zone());
      return this.#row({ kind: "task", title: task.text, at: task.remindAt ?? undefined, done: task.done,
        target: { noteId: note.id, taskId: task.id } }, day !== today ? dateLabel(day, { month: "short", day: "numeric" }) : "");
    }).join("") || `<li class="agenda-empty">${th("no_tasks_yet")}</li>`;
    const done = current.filter(item => item.task.done).length;
    if (!this.options.notes.loaded) return this.options.notes.loadError
      ? `<p role="status">${th("could_not_load_notes")}</p><button class="minor-button" data-planner="retry" type="button">${th("try_again")}</button>`
      : `<p role="status">${th("loading_tasks")}</p>`;
    return `<section class="todo-group"><header><h2>${th("today")}</h2><span>${th("tasks_done", { done, total: current.length })}</span></header>
      <ul class="agenda-list">${rows(current)}</ul></section>
      <section class="todo-group"><header><h2>${th("upcoming")}</h2></header><ul class="agenda-list">${rows(upcoming)}</ul></section>`;
  }

  #row(item: AgendaEntry, date = "", inCalendar = false): string {
    const { label, glyph } = kinds[item.kind];
    const time = item.at === undefined ? date : (date ? date + " · " : "") + this.#time(item.at);
    const title = escape(item.title);
    const copy = item.target ? `<button type="button" class="agenda-item-title" data-planner="note" title="${title}">${title}</button>`
      : `<span class="agenda-item-title" title="${title}">${title}</span>`;
    const marker = item.kind === "task" ? checkable(!!item.done, item.title)
      : `<span class="agenda-marker" title="${label}">${icon(glyph, 15)}</span>`;
    return `<li class="agenda-row" data-kind="${item.kind}"${item.done ? " data-done" : ""}
      ${item.target ? targetAttrs(item.target) + (inCalendar ? ' draggable="true"' : "") : ""}
      ${item.reminder ? `data-agenda-reminder="${item.reminder}"` : ""}>
      ${marker}${copy}${time ? `<span class="agenda-time">${escape(time)}</span>` : ""}
      ${inCalendar && (item.target || item.reminder) ? action("move", "calendar", t("reschedule")) : ""}</li>`;
  }

  #calendar(today: string): string {
    const { offset, dates } = monthDays(this.#date);
    const datesWithAgenda = agendaByDate(this.#entries(this.#date), this.#zone());
    const dayNames = Array.from({ length: 7 }, (_, i) => dateLabel(`2026-11-${23 + i}`, { weekday: "short" }));
    const days = dates.map(date => {
      const kindsOnDay = [...new Set((datesWithAgenda.get(date) ?? []).map(item => item.kind))].slice(0, 3);
      const names = kindsOnDay.map(kind => kinds[kind].label).join(", ");
      const label = dateLabel(date, longDate) + (names ? " · " + names : "");
      return `<button type="button" data-calendar-day="${date}" aria-label="${escape(label)}" aria-pressed="${date === this.#date}"
        ${date === today ? ' aria-current="date"' : ""}><span>${Number(date.slice(-2))}</span>
        <span class="calendar-dots" aria-hidden="true">${kindsOnDay.map(kind => `<i data-kind="${kind}"></i>`).join("")}</span></button>`;
    }).join("");
    const items = datesWithAgenda.get(this.#date) ?? [];
    const allowNew = this.options.notesEnabled() && this.options.notes.loaded;
    return `<div class="calendar-layout"><section class="calendar-month" aria-label="${th("select_date")}">
      <header>${action("prev", "back", t("previous_month"))}<h2>${dateLabel(this.#date, { month: "long", year: "numeric" })}</h2>
      ${action("next", "next", t("next_month"))}</header>
      <div class="calendar-grid">${dayNames.map(name => `<span>${name}</span>`).join("")}${"<span></span>".repeat(offset)}${days}</div>
      <button type="button" class="minor-button calendar-return" data-planner="today">${th("today")}</button></section>
      <section class="calendar-agenda"><header><h2>${dateLabel(this.#date, longDate)}</h2>
      ${allowNew ? action("new", "plus", t("add_event")) : ""}</header>
      ${this.#editor ? this.#form() : ""}<ul class="agenda-list">
      ${items.map(item => this.#row(item, "", true)).join("") || `<li class="agenda-empty">${th("nothing_scheduled")}</li>`}</ul></section></div>`;
  }

  #form(): string {
    const editor = this.#editor!;
    const at = editor.at ?? parseDateTime(this.#date + "T09:00", this.options.jakarta);
    const moving = !!(editor.target || editor.reminder);
    return `<form class="calendar-form" data-plan-form="${moving ? "move" : "new"}">
      ${moving ? "" : `<label>${th("type")}<select name="kind"><option value="task">${th("tasks")}</option><option value="note">${th("notes")}</option></select></label>
        <input name="title" aria-label="${th("event_title")}" placeholder="${th("event_title")}" required>`}
      <input name="when" type="datetime-local" aria-label="${th("event_date_and_time")}" value="${dateTimeInput(at, this.options.jakarta)}" required>
      <div><button class="primary-button" type="submit">${th("save")}</button>
      <button class="minor-button" type="button" data-planner="cancel">${th("cancel")}</button></div></form>`;
  }

  click(button: HTMLButtonElement): boolean {
    const action = button.dataset.planner;
    const day = button.dataset.calendarDay;
    if (!action && !day) return false;
    const container = button.closest<HTMLElement>("[data-detail-body]")!;
    const state = container.dataset.activeTab as "home" | "todo" | "calendar";
    if (day) { this.#date = day; this.#editor = undefined; }
    else if (action === "prev" || action === "next") {
      this.#date = shiftMonth(this.#date, action === "prev" ? -1 : 1);
      this.#editor = undefined;
    } else if (action === "today") this.select(this.#now());
    else if (action === "retry") void this.options.notes.load();
    else if (action === "pin-note" && button.dataset.agendaNote) this.options.pinNote(button.dataset.agendaNote);
    else if (action === "new") this.#editor = {};
    else if (action === "cancel") this.#editor = undefined;
    else {
      const row = button.closest<HTMLElement>("[data-agenda-note], [data-agenda-reminder]")!;
      const reminder = row.dataset.agendaReminder as AgendaEntry["reminder"];
      if (reminder) {
        const item = this.options.supplemental(this.#date).find(entry => entry.reminder === reminder);
        this.#editor = { reminder, at: item?.at };
      } else {
        const id = targetFrom(row);
        const item = resolveTarget(this.options.notes.doc, id);
        if (!item) return true;
        if (action === "note") { this.options.openNote(id); return true; }
        if (action === "move") this.#editor = { target: id, at: item.target.remindAt ?? undefined };
        if (action === "check" && "done" in item.target) {
          toggleTask(item.target, !item.target.done, this.#now());
          this.options.notes.edit(item.note);
        }
      }
    }
    delete container.dataset.planKey;
    this.render(container, state);
    if (action === "new" || action === "move") container.querySelector<HTMLElement>('form input')?.focus();
    return true;
  }

  submit(form: HTMLFormElement): boolean {
    const action = form.dataset.planForm;
    if (!action) return false;
    const container = form.closest<HTMLElement>("[data-detail-body]")!;
    const values = new FormData(form);
    const when = String(values.get("when") ?? "");
    const at = parseDateTime(when, this.options.jakarta);
    const message = (text: string) => { container.querySelector("[data-plan-status]")!.textContent = text; };
    if (when && !Number.isFinite(at)) { message(t("invalid_date_or_time")); return true; }
    const store = this.options.notes;
    if (action === "move" && this.#editor?.reminder) {
      if (!this.options.moveReminder(this.#editor.reminder, at)) { message(t("choose_a_time_in_the_future")); return true; }
    } else if (!this.options.notesEnabled() || !store.loaded) {
      message(t("notes_are_still_loading"));
      return true;
    } else if (action === "move" && this.#editor?.target) {
      const note = moveSchedule(store.doc, this.#editor.target, at);
      if (note) store.edit(note);
    } else {
      const title = String(values.get("title") ?? "").trim();
      if (!title) { message(t("enter_a_title_first")); return true; }
      const asNote = values.get("kind") === "note";
      let note = asNote ? undefined : store.doc.notes.find(item => item.title === t("tasks"));
      if (!note) {
        if (store.doc.notes.length >= maxNotes) { message(t("limit_of_200_notes_reached")); return true; }
        note = newNote(this.#now());
        note.title = asNote ? title : t("tasks");
        store.doc.notes.unshift(note);
      }
      const remindAt = Number.isFinite(at) ? at : null;
      if (asNote) note.remindAt = remindAt;
      else note.tasks.push({ id: noteId(), text: title, done: false, remindAt, reminded: false });
      store.edit(note);
      form.reset();
    }
    if (action !== "task") this.select(at);
    delete container.dataset.planKey;
    this.render(container, action === "task" ? "todo" : "calendar");
    if (action !== "task") container.querySelector<HTMLElement>(`[data-calendar-day="${this.#date}"]`)?.focus();
    message(action === "move" ? t("schedule_updated") : t("added"));
    return true;
  }

  drag(event: DragEvent): void {
    const target = event.target as HTMLElement;
    if (event.type === "dragstart") {
      const row = target.closest<HTMLElement>("[data-agenda-note][draggable]");
      if (!row || !event.dataTransfer) return;
      this.#carried = targetFrom(row);
      event.dataTransfer.effectAllowed = "move";
      event.dataTransfer.setData("text/plain", row.querySelector(".agenda-item-title")?.textContent ?? "");
    } else if (event.type === "dragend") this.#carried = undefined;
    else {
      const date = target.closest<HTMLElement>("[data-calendar-day]")?.dataset.calendarDay;
      if (!this.#carried || !date) return;
      event.preventDefault();
      if (event.type !== "drop") return;
      const store = this.options.notes;
      const item = resolveTarget(store.doc, this.#carried);
      const at = item?.target.remindAt;
      if (at == null) return;
      const targetAt = parseDateTime(date + dateTimeInput(at, this.options.jakarta).slice(10), this.options.jakarta);
      const note = moveSchedule(store.doc, this.#carried, targetAt);
      this.#carried = undefined;
      this.select(targetAt);
      if (note) store.edit(note);
      const container = target.closest<HTMLElement>("[data-detail-body]")!;
      this.render(container, "calendar");
    }
  }
}
