import assert from "node:assert/strict";
import { test } from "node:test";
import { finishNoteReminder, minute, pendingNoteReminders, quickReminder, relativeReminder,
  reminderStatus, reminderTarget, scheduleReminder } from "../src/note-reminders.ts";

function fixture(at) {
  const task = { id: "b01", text: "Cek ulang", done: false, remindAt: at, reminded: false };
  const note = { id: "a01", title: "Draf", color: "#75C8A2", tasks: [task], remindAt: at + minute, reminded: false };
  return { doc: { notes: [note] }, note, task };
}

test("jatuh tempo pada waktunya dan task selesai keluar dari antrean", () => {
  const { doc, task } = fixture(2 * minute);
  const [first, second] = pendingNoteReminders(doc);
  assert.equal(first.taskId, task.id);
  assert.equal(reminderStatus(first.at, first.at - 1, 0), "upcoming");
  assert.equal(reminderStatus(first.at, first.at, 0), "due");
  assert.equal(relativeReminder(second.at, first.at), "in 1 min.");
  const found = reminderTarget(doc, first);
  assert.equal(found.target, task);
  finishNoteReminder(task, null, first.at);
  assert.equal(task.done, true);
  assert.equal(task.remindAt, first.at);
  assert.equal(reminderTarget(doc, first), null);
  assert.deepEqual(pendingNoteReminders(doc), [second]);
});

test("pengingat terlewat tampil sekali setelah dimuat lagi", () => {
  const { doc, note, task } = fixture(minute);
  task.done = true;
  const [item] = pendingNoteReminders(doc);
  assert.equal(reminderStatus(item.at, 4 * minute, 3 * minute), "late");
  note.reminded = true;
  assert.deepEqual(pendingNoteReminders(structuredClone(doc)), []);
});

test("tunda menjadwalkan ulang dan mengabaikan entri waktu lama", () => {
  const { doc, note, task } = fixture(minute);
  const [old] = pendingNoteReminders(doc);
  task.reminded = true;
  finishNoteReminder(task, 10, 2 * minute);
  assert.equal(task.remindAt, 12 * minute);
  assert.equal(task.reminded, false);
  assert.equal(task.done, false);
  assert.equal(reminderTarget(doc, old), null);
  const next = pendingNoteReminders(doc)[1];
  assert.equal(reminderStatus(next.at, 12 * minute, 0), "due");
  scheduleReminder(note, null);
  assert.deepEqual(pendingNoteReminders(doc), [next]);
});

test("preset malam bergulir setelah pukul 20.00, besok memakai jam lokal", () => {
  const early = +new Date(2026, 10, 29, 14, 36);
  const late = +new Date(2026, 10, 29, 21);
  assert.equal(quickReminder("15", early), early + 15 * minute);
  assert.equal(quickReminder("60", early), early + 60 * minute);
  assert.equal(quickReminder("tonight", early), +new Date(2026, 10, 29, 20));
  assert.equal(quickReminder("tonight", late), +new Date(2026, 10, 30, 20));
  assert.equal(quickReminder("tomorrow", early), +new Date(2026, 10, 30, 8));
});
