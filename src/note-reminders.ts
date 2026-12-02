import { t, locale } from "./i18n";
import type { Note, NotesDoc, NoteTask } from "./contract";

export const minute = 60_000;
export type NoteReminder = {
  noteId: string; taskId?: string; at: number; title: string; noteTitle: string; color: string | null;
};

export function pendingNoteReminders(doc: NotesDoc): NoteReminder[] {
  const items: NoteReminder[] = [];
  for (const note of doc.notes) {
    const title = note.title.trim();
    const shared = { noteId: note.id, color: note.color };
    const noteTitle = () => title || t("untitled_note");
    if (note.remindAt !== null && !note.reminded) {
      items.push({ ...shared, at: note.remindAt, get title() { return noteTitle(); }, get noteTitle() { return noteTitle(); } });
    }
    for (const task of note.tasks) {
      if (task.remindAt !== null && !task.reminded && !task.done) {
        items.push({ ...shared, taskId: task.id, at: task.remindAt, title: task.text, get noteTitle() { return noteTitle(); } });
      }
    }
  }
  return items.sort((a, b) => a.at - b.at);
}

export function reminderId(item: NoteReminder): string {
  return ["note", item.noteId, item.taskId ?? "", item.at].join(":");
}

export function reminderStatus(at: number, now: number, startedAt: number): "upcoming" | "due" | "late" {
  return at > now ? "upcoming" : at < startedAt ? "late" : "due";
}

export function reminderTarget(doc: NotesDoc, item: NoteReminder): { note: Note; target: Note | NoteTask } | null {
  const note = doc.notes.find(note => note.id === item.noteId);
  const target = item.taskId ? note?.tasks.find(task => task.id === item.taskId && !task.done) : note;
  return note && target?.remindAt === item.at ? { note, target } : null;
}

export function scheduleReminder(target: Note | NoteTask, at: number | null): void {
  target.remindAt = at;
  target.reminded = false;
}

export function finishNoteReminder(target: Note | NoteTask, snoozeMin: number | null, now: number): void {
  if (snoozeMin !== null) {
    scheduleReminder(target, now + snoozeMin * minute);
    return;
  }
  target.reminded = true;
  if ("done" in target) target.done = true;
}

export function relativeReminder(at: number, now: number): string {
  const minutes = Math.ceil((at - now) / minute);
  if (minutes <= 0) return t("due");
  const format = new Intl.RelativeTimeFormat(locale(), { style: "short" });
  if (minutes < 60) return format.format(minutes, "minute");
  if (minutes < 1440) return format.format(Math.ceil(minutes / 60), "hour");
  return format.format(Math.ceil(minutes / 1440), "day");
}

export function quickReminder(preset: string, now: number): number {
  if (preset === "15" || preset === "60") return now + Number(preset) * minute;
  const local = new Date(now);
  local.setHours(preset === "tonight" ? 20 : 8, 0, 0, 0);
  if (preset === "tomorrow" || +local <= now) local.setDate(local.getDate() + 1);
  return +local;
}
