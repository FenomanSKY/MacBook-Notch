import { t, type MessageKey } from "./i18n";
// [Diubah oleh Gemini - 2026-11-29] Dipindahkan dari src/v6/notes-store.ts untuk menyatukan satu sumber kebenaran di src/.
import type { Backend } from "./backend";
import type { Note, NotesDoc } from "./contract";
import { imageUrl } from "./format";

export const maxNotes = 200;
export const maxImageBytes = 5 * 1024 * 1024;
export const emptyNotes = (): NotesDoc => ({ version: 1, updatedAt: 0, notes: [] });
export const noteId = (): string => Array.from(crypto.getRandomValues(new Uint8Array(16)),
  byte => byte.toString(16).padStart(2, "0")).join("");

export function newNote(now: number): Note {
  return { id: noteId(), createdAt: now, updatedAt: now, title: "", body: "", pinned: false,
    color: null, tasks: [], images: [], remindAt: null, reminded: false };
}

export class NotesStore {
  doc = emptyNotes();
  loaded = false;
  #status: MessageKey | "" = "";
  get status(): string { return this.#status ? t(this.#status) : ""; }
  get canRetry(): boolean {
    return this.#status === "note_is_too_large" || this.#status === "could_not_save_try_again"
      || this.#status === "note_saved_could_not_delete_the_image_file";
  }
  #loadError = false;
  #dirty = false;
  #timer = 0;
  #saving?: Promise<void>;
  #loading?: Promise<void>;
  #trash = new Set<string>();

  constructor(private backend: Pick<Backend, "notesLoad" | "notesSave" | "notesImageDelete" | "notesImageGet">, private changed: () => void, private now = Date.now) {}

  get loadError(): boolean { return this.#loadError; }

  load(): Promise<void> {
    return this.#loading ??= this.#load().finally(() => { this.#loading = undefined; });
  }

  async #load(): Promise<void> {
    this.loaded = false;
    this.#loadError = false;
    this.#status = "";
    this.changed();
    try {
      this.doc = await this.backend.notesLoad();
      this.loaded = true;
    } catch {
      this.#loadError = true;
      this.#status = "could_not_load_notes";
    }
    this.changed();
  }

  edit(note?: Note, deletedImages: string[] = []): void {
    if (note) note.updatedAt = this.now();
    for (const id of deletedImages) this.#trash.add(id);
    this.#dirty = true;
    this.#status = "saving";
    clearTimeout(this.#timer);
    this.#timer = window.setTimeout(() => { void this.flush(); }, 500);
    this.changed();
  }

  flush(): Promise<void> {
    clearTimeout(this.#timer);
    if (!this.#dirty && !this.#saving && !this.#trash.size) return Promise.resolve();
    return this.#saving ??= this.#save().finally(() => { this.#saving = undefined; });
  }

  async #save(): Promise<void> {
    while (this.#dirty || this.#trash.size) {
      const trash = [...this.#trash];
      if (this.#dirty) {
        this.#dirty = false;
        const doc = structuredClone(this.doc);
        try {
          this.doc.updatedAt = await this.backend.notesSave(doc);
        } catch (error) {
          this.#dirty = true;
          const message = String(error);
          this.#status = message.includes("Catatan terlalu besar") ? "note_is_too_large" : "could_not_save_try_again";
          this.changed();
          return;
        }
      }
      // Keep image files until their references are durably removed from the document.
      const used = new Set(this.doc.notes.flatMap(note => note.images));
      const unused = trash.filter(id => !used.has(id));
      try {
        if (unused.length) await this.backend.notesImageDelete(unused);
        trash.forEach(id => this.#trash.delete(id));
      } catch {
        this.#status = "note_saved_could_not_delete_the_image_file";
        this.changed();
        return;
      }
    }
    this.#status = "saved";
    this.changed();
  }

  async image(id: string): Promise<string> {
    const url = imageUrl(await this.backend.notesImageGet(id));
    if (!url) throw Error(t("image_unavailable"));
    return url;
  }
}
