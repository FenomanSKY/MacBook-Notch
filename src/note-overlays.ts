import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { NotesStore } from "./notes-store";
import { mergeNoteText, type NoteEdit, type OverlayView } from "./note-overlay-sync";
import { toggleTask } from "./schedule";

type Request = { id: string; closed?: boolean; edit?: NoteEdit | { taskId: string; done: boolean } };

export class NoteOverlays {
  #targets = new Map<string, { ack: OverlayView["ack"]; last: string }>();
  #revision = 0;

  constructor(private store: NotesStore, private theme: () => OverlayView["theme"], private now: () => number) {}

  async connect(): Promise<void> {
    await listen<Request>("note-overlay://request", ({ payload: { id, edit, closed } }) => {
      if (closed) { this.#targets.delete(id); return; }
      if (!edit) this.#targets.set(id, { ack: { title: 0, body: 0 }, last: "" });
      const target = this.#targets.get(id);
      const note = this.store.doc.notes.find(note => note.id === id);
      if (target && note && edit) {
        if ("taskId" in edit) {
          const task = note.tasks.find(task => task.id === edit.taskId);
          if (task && typeof edit.done === "boolean") {
            toggleTask(task, edit.done, this.now());
            this.store.edit(note);
          }
        } else if ((edit.field === "title" || edit.field === "body")
            && Number.isSafeInteger(edit.seq) && edit.seq > target.ack[edit.field]
            && typeof edit.before === "string" && typeof edit.value === "string") {
          const field = edit.field;
          target.ack[field] = edit.seq;
          const value = mergeNoteText(edit.before, edit.value, note[field]);
          if (note[field] !== value) {
            note[field] = value;
            this.store.edit(note);
          }
        }
      }
      this.sync();
    });
  }

  open(id: string) {
    return invoke("note_overlay_open", { id });
  }

  restore() {
    return invoke("note_overlay_restore", { ids: this.store.doc.notes.map(note => note.id) });
  }

  sync() {
    if (!this.store.loaded || !this.#targets.size) return;
    for (const [id, target] of this.#targets) {
      const note = this.store.doc.notes.find(note => note.id === id);
      const view = note ? {
        title: note.title, body: note.body, color: note.color, theme: this.theme(), ack: target.ack,
        tasks: note.tasks.map(({ id, text, done }) => ({ id, text, done })), attachments: note.images.length,
      } : null;
      const key = JSON.stringify(view);
      if (key === target.last) continue;
      target.last = key;
      const payload = view && { ...view, revision: ++this.#revision };
      void invoke("note_overlay_publish", { id, payload }).catch(error => {
        if (target.last === key) target.last = "";
        console.error("Sinkronisasi catatan tempel gagal", error);
      });
    }
  }
}
