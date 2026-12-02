import { t } from "./i18n";
import type { Note, NotesDoc, NoteTask } from "./contract";
import { localDay } from "./calendar-date";
import { nationalHolidays } from "./data/indonesia-holidays";
import { scheduleReminder } from "./note-reminders";

export type NoteLink = { noteId: string; taskId?: string };
export type AgendaKind = "task" | "note" | "holiday" | "prayer" | "reminder" | "focus" | "streak";
export type AgendaEntry = {
  kind: AgendaKind; title: string; at?: number; date?: string; target?: NoteLink; done?: boolean;
  reminder?: "eye" | "water";
};

type TaskEntry = { note: Note; task: NoteTask };

export function taskGroups(doc: NotesDoc, now: number, zone?: string) {
  const today = localDay(now, zone);
  const list = doc.notes.flatMap(note => note.tasks.map(task => ({ note, task })))
    .sort((a, b) => (a.task.remindAt ?? Infinity) - (b.task.remindAt ?? Infinity) ||
      Number(a.task.done) - Number(b.task.done));
  const date = ({ task }: TaskEntry) => task.remindAt === null ? today : localDay(task.remindAt, zone);
  const current = list.filter(item => date(item) === today || (!item.task.done && date(item) < today));
  const upcoming = list.filter(item => date(item) > today);
  const next = list.find(({ task }) => !task.done && task.remindAt !== null && task.remindAt >= now)
    ?? current.find(({ task }) => !task.done);
  return { current, upcoming, next };
}

export function noteAgenda(doc: NotesDoc): AgendaEntry[] {
  const result: AgendaEntry[] = [];
  for (const note of doc.notes) {
    if (note.remindAt !== null) result.push({
      kind: "note", title: note.title.trim() || t("untitled_note"), at: note.remindAt, target: { noteId: note.id },
    });
    for (const task of note.tasks) {
      if (task.remindAt !== null) result.push({
        kind: "task", title: task.text, at: task.remindAt, done: task.done,
        target: { noteId: note.id, taskId: task.id },
      });
    }
  }
  return result;
}

export function agendaByDate(entries: AgendaEntry[], zone?: string): Map<string, AgendaEntry[]> {
  const dates = new Map<string, AgendaEntry[]>();
  for (const entry of [...entries].sort((a, b) => (a.at ?? -Infinity) - (b.at ?? -Infinity))) {
    const date = entry.date ?? (entry.at === undefined ? "" : localDay(entry.at, zone));
    if (!date) continue;
    const list = dates.get(date) ?? [];
    list.push(entry);
    dates.set(date, list);
  }
  return dates;
}

export function holidayAgenda(month: string): AgendaEntry[] {
  return Object.entries(nationalHolidays).filter(([date]) => date.startsWith(month))
    .map(([date, title]) => ({ kind: "holiday", date, title: t(title) }));
}

export function resolveTarget(doc: NotesDoc, id: NoteLink): { note: Note; target: Note | NoteTask } | undefined {
  const note = doc.notes.find(note => note.id === id.noteId);
  const target = id.taskId ? note?.tasks.find(task => task.id === id.taskId) : note;
  return note && target ? { note, target } : undefined;
}

export function moveSchedule(doc: NotesDoc, id: NoteLink, at: number | null): Note | undefined {
  const item = resolveTarget(doc, id);
  if (!item || item.target.remindAt === at) return;
  scheduleReminder(item.target, at);
  return item.note;
}

export function toggleTask(task: NoteTask, done: boolean, now: number): void {
  task.done = done;
  task.reminded = done || (task.remindAt !== null && task.remindAt <= now);
}
