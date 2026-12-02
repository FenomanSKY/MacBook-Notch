import assert from "node:assert/strict";
import { test } from "node:test";

const { localDay, monthDays, shiftMonth, dateTimeInput, parseDateTime } = await import("../src/calendar-date.ts");
const { noteAgenda, holidayAgenda, agendaByDate, moveSchedule, taskGroups, toggleTask } = await import("../src/schedule.ts");
const { pendingNoteReminders, finishNoteReminder } = await import("../src/note-reminders.ts");
const { screenSummary } = await import("../src/screen-summary.ts");

const { setLanguage } = await import("../src/i18n/index.ts");
setLanguage("id");

const zone = "Asia/Jakarta";
const stamp = text => parseDateTime(text, true);

function fixture() {
  const task = (id, at, done = false) => ({ id, text: id, remindAt: at, done, reminded: false });
  const first = task("Besok", stamp("2026-12-01T10:00"));
  const second = task("Hari ini", stamp("2026-11-30T14:00"));
  const third = task("Tanpa jadwal", null);
  const done = task("Sudah selesai", stamp("2026-11-30T08:00"), true);
  const note = { id: "tugas", title: "Tugas", remindAt: stamp("2026-11-30T12:00"), tasks: [first, third, second, done] };
  return { doc: { notes: [note] }, note, first, second, third, done };
}

test("agenda mengelompokkan timestamp di batas tengah malam WIB", () => {
  const { doc, second, third } = fixture();
  const edge = Date.parse("2026-11-29T17:00:00Z");
  second.remindAt = edge;
  assert.equal(localDay(edge - 1, zone), "2026-11-29");
  assert.equal(localDay(edge, zone), "2026-11-30");
  assert.equal(localDay(edge, "UTC"), "2026-11-29");
  assert.equal(dateTimeInput(edge, true), "2026-11-30T00:00");
  const dates = agendaByDate(noteAgenda(doc), zone);
  const titles = dates.get("2026-11-30").map(item => item.title);
  assert.deepEqual(titles, ["Hari ini", "Sudah selesai", "Tugas"]);
  assert.ok(!noteAgenda(doc).find(item => item.title === third.text));
});

test("menggeser agenda mengubah Catatan yang sama dan menjadwalkan kembali pengingat", () => {
  const { doc, note, second } = fixture();
  const id = { noteId: note.id, taskId: second.id };
  const moved = stamp("2026-12-02T14:00");
  second.reminded = true;
  assert.equal(moveSchedule(doc, id, moved), note);
  assert.equal(second.remindAt, moved);
  assert.equal(second.reminded, false);
  assert.equal(agendaByDate(noteAgenda(doc), zone).get("2026-12-02")[0].target.taskId, second.id);
  assert.equal(moveSchedule(doc, id, moved), undefined);
  const noteDate = stamp("2026-12-03T09:00");
  assert.equal(moveSchedule(doc, { noteId: note.id }, noteDate), note);
  assert.equal(note.remindAt, noteDate);
});

test("To-do mengurutkan jadwal dan penyelesaian mempertahankan tanggal tanpa pengingat berulang", () => {
  const { doc, second, first, third, done } = fixture();
  const now = stamp("2026-11-30T12:30");
  const groups = taskGroups(doc, now, zone);
  assert.deepEqual(groups.current.map(item => item.task), [done, second, third]);
  assert.deepEqual(groups.upcoming.map(item => item.task), [first]);
  assert.equal(groups.next.task, second);
  toggleTask(second, true, now);
  assert.equal(second.remindAt, stamp("2026-11-30T14:00"));
  assert.ok(!pendingNoteReminders(doc).some(item => item.taskId === second.id));
  toggleTask(second, false, now);
  assert.ok(pendingNoteReminders(doc).some(item => item.taskId === second.id));
  finishNoteReminder(second, null, second.remindAt);
  assert.equal(second.done, true);
  assert.ok(!pendingNoteReminders(structuredClone(doc)).some(item => item.taskId === second.id));
});

test("bulan 28–31 hari, tahun kabisat, dan libur nasional", () => {
  for (const [date, size] of [["2026-02-01", 28], ["2028-02-01", 29], ["2026-04-01", 30], ["2026-12-01", 31]]) {
    assert.equal(monthDays(date).dates.length, size);
  }
  assert.equal(monthDays("2026-06-01").offset, 0);
  assert.equal(shiftMonth("2026-01-31", 1), "2026-02-28");
  assert.equal(shiftMonth("2028-01-31", 1), "2028-02-29");
  assert.equal(shiftMonth("2026-12-31", 1), "2027-01-31");
  assert.equal(shiftMonth("2027-01-31", -1), "2026-12-31");
  assert.equal(holidayAgenda("2026-12").find(item => item.date === "2026-12-25").title, "Hari Natal");
  assert.equal(holidayAgenda("2027-01").length, 2);
});

test("Waktu layar menjumlahkan detik aktif tersimpan, dengan hari kosong di rata-rata", () => {
  const current = { date: "2026-11-30", totalSec: 180, idleExcluded: true,
    apps: [{ name: "Editor", sec: 30 }, { name: "Browser", sec: 150 }], hours: [60, 60, 60] };
  const earlier = { date: "2026-11-28", totalSec: 240, idleExcluded: true, apps: [], hours: [0, 0, 240] };
  const ignored = { date: "2026-11-23", totalSec: 700, idleExcluded: true, apps: [], hours: [700] };
  const result = screenSummary([earlier, ignored, current], current.date, "2026-11-24");
  assert.equal(result.current.totalSec, 180);
  assert.equal(result.topApp.name, "Browser");
  assert.equal(result.average, 60);
  assert.equal(result.busiest, 2);
  assert.equal(screenSummary([], current.date, "2026-11-24").busiest, -1);
});
