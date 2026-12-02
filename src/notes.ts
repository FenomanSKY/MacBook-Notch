import { t, th, locale } from "./i18n";
import { bindNoteVoice, noteVoiceButton, noteVoicePreview } from "./note-voice";
// [Diubah oleh Gemini - 2026-11-29] Dipindahkan dari src/v6/notes.ts untuk menyatukan satu sumber kebenaran di src/.
import { pageOf, pager } from "./paging";
import { hexGlow } from "./appearance";
import type { Backend } from "./backend";
import type { Note, NoteTask } from "./contract";
import { clock, escape } from "./format";
import { dateTimeInput, parseDateTime } from "./calendar-date";
import { toggleTask, type NoteLink } from "./schedule";
import { icon, type Glyph } from "./icons";
import { quickReminder, relativeReminder, scheduleReminder } from "./note-reminders";
import { maxImageBytes, maxNotes, newNote, noteId, NotesStore } from "./notes-store";

const palette = [[t("default"), ""], [t("blue"), "#76A9ED"], [t("mint"), "#75C8A2"], [t("amber"), "#E8B879"],
  [t("rose"), "#E497AE"], [t("purple"), "#A99BEA"]] as const;

const titleOf = (note: Note) => note.title.trim() || t("untitled_note");
const noteColor = (note: Note) => hexGlow(note.color) ?? "var(--signal)";
const taskKey = (task?: NoteTask) => task ? ` data-task="${escape(task.id)}"` : "";

function action(key: string, label: string, glyph: Glyph, extra = ""): string {
  return `<button type="button" class="icon-button" data-note-action="${key}" aria-label="${escape(label)}" title="${escape(label)}"${extra}>${icon(glyph, 15)}</button>`;
}

function reminderControl(target: Note | NoteTask, task: NoteTask | undefined, jakarta: boolean): string {
  const time = target.remindAt !== null && !target.reminded && !task?.done ? target.remindAt : null;
  const label = task ? t("reminder_for", { title: task.text }) : t("schedule_note");
  return `<button type="button" class="note-remind ${task && time === null ? "icon-button" : "minor-button"}"
    data-note-action="remind" aria-label="${escape(label)}"${taskKey(task)} ${task?.done ? "disabled" : ""}>${icon("bell", 14)}
    ${task ? time === null ? "" : `<span data-note-relative="${time}"></span>`
      : `<span>${th("schedule")}</span>` + (target.remindAt === null ? "" : "<time>" + clock(target.remindAt, { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" }, jakarta) + "</time>")}</button>`;
}

async function pastedPng(file: File): Promise<string> {
  if (file.size > maxImageBytes) throw Error(t("image_exceeds_5_mb"));
  let png: Blob = file;
  if (file.type !== "image/png") {
    const image = await createImageBitmap(file);
    try {
      if (image.width * image.height > 24_000_000) throw Error(t("image_dimensions_are_too_large"));
      const canvas = document.createElement("canvas");
      canvas.width = image.width;
      canvas.height = image.height;
      canvas.getContext("2d")!.drawImage(image, 0, 0);
      png = await new Promise<Blob>((resolve, reject) => canvas.toBlob(blob =>
        blob ? resolve(blob) : reject(Error(t("could_not_convert_image"))), "image/png"));
    } finally { image.close(); }
  }
  if (png.size > maxImageBytes) throw Error(t("png_exceeds_5_mb"));
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result).split(",")[1]);
    reader.onerror = () => reject(Error(t("could_not_read_image")));
    reader.readAsDataURL(png);
  });
}

export function mountNotes(container: HTMLElement, store: NotesStore, backend: Backend,
  now: () => number, startWithEditor: boolean, onlyTasks = false, jakarta = false, openOverlay?: (id: string) => Promise<void>): { refresh(): void; tick(): void; openTarget(target: NoteLink): void; updateReminders(noteId: string): void; relocalize(): void } {
  const panel = document.createElement("div");
  container.replaceChildren(panel);
  bindNoteVoice(panel, button => button.closest("[data-note-editor]")?.querySelector("textarea") ?? null);
  let selected: string | undefined;
  let filter = "";
  let notePage = 0;
  let expanded = false; // [Claude 2026-12-01] mode perbesar untuk catatan panjang
  let taskPage = 0;
  let imagePage = 0;
  let initial = true;
  let loadState = "";
  let clipboardBusy = false;
  const $ = <T extends HTMLElement = HTMLElement>(query: string) => panel.querySelector<T>(query)!;
  const current = () => store.doc.notes.find(note => note.id === selected);
  const sorted = () => [...store.doc.notes].sort((a, b) => Number(b.pinned) - Number(a.pinned) || b.updatedAt - a.updatedAt);

  function tick(): void {
    const at = now();
    for (const time of panel.querySelectorAll<HTMLElement>("[data-note-relative]")) {
      const label = relativeReminder(Number(time.dataset.noteRelative), at);
      if (time.textContent !== label) time.textContent = label;
    }
  }

  function renderList(): void {
    const search = filter.trim().toLocaleLowerCase(locale());
    const matches = sorted().filter(note => (!onlyTasks || note.tasks.some(task => !task.done)) &&
      (!search || [note.title, note.body, ...note.tasks.map(task => task.text)]
        .some(text => text.toLocaleLowerCase(locale()).includes(search))));
    const page = pageOf(matches.length, notePage, 6);
    notePage = page.index;
    $("[data-note-pages]").innerHTML = pager(page, "catatan");
    const focusedId = (panel.contains(document.activeElement) && (document.activeElement as HTMLElement).dataset.noteId) || "";
    $("[data-note-list]").innerHTML = matches.slice(page.start, page.end).map(note => {
      const preview = note.body.trim() || (note.tasks.length ? note.tasks.filter(task => task.done).length + "/" + note.tasks.length + " tugas"
        : note.images.length ? note.images.length + " gambar" : "");
      return `<button type="button" class="note-row" data-note-action="open" data-note-id="${escape(note.id)}"
        ${selected === note.id ? 'aria-current="true"' : ""}>
        <span class="note-row-title"><i style="--note-color:${noteColor(note)}"></i><strong>${escape(titleOf(note))}</strong>
        ${note.pinned ? icon("pushpin", 13) + `<span class="sr-only">${th("pinned")}</span>` : ""}</span>
        ${preview ? `<small>${escape(preview)}</small>` : ""}</button>`;
    }).join("") || `<p class="empty" role="status">${search ? t("no_matching_notes") : onlyTasks ? t("all_tasks_complete") : t("no_notes_yet")}</p>`;
    if (focusedId) panel.querySelector<HTMLElement>('[data-note-id="' + CSS.escape(focusedId) + '"]')?.focus({ preventScroll: true });
  }

  function renderTasks(note: Note): void {
    const page = pageOf(note.tasks.length, taskPage, 3);
    taskPage = page.index;
    $("[data-task-pages]").innerHTML = pager(page, "tugas");
    $("[data-note-tasks]").innerHTML = note.tasks.slice(page.start, page.end).map(task => `<li>
      <label><input type="checkbox" aria-label="${escape(task.text)}" data-note-check="${escape(task.id)}" ${task.done ? "checked" : ""}>
      <span title="${escape(task.text)}">${escape(task.text)}</span></label>
      ${reminderControl(task, task, jakarta)}${action("task-remove", t("delete_task_named", { title: task.text }), "remove", taskKey(task))}
    </li>`).join("");
    tick();
  }

  function renderImages(note: Note): void {
    const gallery = $("[data-note-images]");
    gallery.hidden = !note.images.length;
    const page = pageOf(note.images.length, imagePage, 3);
    imagePage = page.index;
    gallery.innerHTML = note.images.slice(page.start, page.end).map((id, i) => `<button type="button" data-note-action="image" data-image="${escape(id)}"
      aria-label="${th("enlarge_image")} · ${page.start + i + 1}" disabled>${icon("inbox", 16)}<img alt="" hidden></button>`).join("") + pager(page, "gambar");
    for (const button of gallery.querySelectorAll<HTMLButtonElement>("[data-image]")) {
      void store.image(button.dataset.image!).then(url => {
        if (!button.isConnected) return;
        const img = button.querySelector("img")!;
        img.src = url;
        img.hidden = false;
        button.disabled = false;
        button.querySelector("svg")!.remove();
      }).catch(() => {
        button.textContent = t("image_unavailable_detail");
        button.disabled = true;
      });
    }
  }

  function renderEditor(): void {
    const body = $("[data-note-editor]");
    const note = current();
    if (!note) {
      body.innerHTML = '<div class="note-empty">' + icon("note", 24) +
        `<p>${th("select_a_note_or_create_one")}</p></div>`;
      return;
    }
    body.innerHTML = `<div class="note-tools">
      <div class="note-palette" role="group" aria-label="${th("note_color")}" aria-orientation="horizontal">
        ${palette.map(([label, color]) => `<button type="button" data-note-action="color" data-color="${color}"
          style="--note-color:${color || "var(--signal)"}" aria-label="${label}" title="${label}"
          aria-pressed="${(note.color ?? "") === color}"></button>`).join("")}
      </div>
      ${action("expand", expanded ? t("shrink_note") : t("expand_note"), expanded ? "shrink" : "expand", ` aria-pressed="${expanded}"`)}
      ${noteVoiceButton()}
      ${action("overlay", t("pin_to_desktop"), "sticky")}
      ${action("pin", note.pinned ? t("unpin") : t("pin_note"), "pushpin", ` aria-pressed="${note.pinned}"`)}
      ${action("delete", t("delete_note"), "trash")}
    </div>
    <input class="note-title-input" data-note-field="title" aria-label="${th("note_title")}" placeholder="${th("note_title")}" value="${escape(note.title)}">
    <textarea class="note-body-input" data-note-field="body" aria-label="${th("note_body")}" placeholder="${th("write_or_paste_text")}">${escape(note.body)}</textarea>
    ${noteVoicePreview}
    <div class="note-editor-bar">
      <div data-note-schedule>${reminderControl(note, undefined, jakarta)}</div>
      <button type="button" class="minor-button" data-note-action="paste">${icon("clipboard", 14)} ${th("paste_clipboard")}</button>
    </div>
    <div class="note-images" data-note-images hidden></div>
    <div class="note-task-area">
      <div class="note-task-heading"><h2>${th("tasks")}</h2><div data-task-pages></div></div>
      <ul class="note-tasks" data-note-tasks></ul>
      <div class="note-task-add">
        <input data-note-task aria-label="${th("new_task")}" placeholder="${th("add_a_task")}">
        ${action("task-add", t("add_task"), "plus")}
      </div>
    </div>`;
    $<HTMLTextAreaElement>(".note-body-input").value = note.body;
    renderTasks(note);
    renderImages(note);
    fitBody();
  }

  // [Claude 2026-12-01] Catatan panjang tadinya terpotong di kotak 53 px tanpa gulir. Kotak isi tumbuh mengikuti
  // teks selama panel masih punya ruang sampai batas tingginya; sisanya digulir di dalam kotak.
  function fitBody(): void {
    const field = panel.querySelector<HTMLTextAreaElement>(".note-body-input");
    const layout = field?.closest<HTMLElement>(".panel");
    if (!field || !layout) return;
    field.style.removeProperty("height");
    const base = field.offsetHeight;
    const limit = parseFloat(getComputedStyle(layout).maxHeight);
    const room = Number.isFinite(limit) ? Math.max(0, limit - layout.offsetHeight) : Infinity;
    const wanted = field.scrollHeight + field.offsetHeight - field.clientHeight;
    if (expanded && Number.isFinite(room)) field.style.height = base + room + "px";
    else if (wanted > base) field.style.height = Math.min(wanted, base + room) + "px";
  }

  function refresh(): void {
    if (!panel.isConnected) return;
    const nextState = store.loaded ? "ready" : store.loadError ? "failed" : "loading";
    panel.setAttribute("aria-busy", String(nextState === "loading"));
    if (loadState !== nextState) {
      loadState = nextState;
      panel.className = store.loaded ? "notes-panel" : "notes-state";
      if (!store.loaded) {
        panel.innerHTML = store.loadError ? `<p role="status">${th("could_not_load_notes")}</p><button type="button" class="minor-button" data-note-action="load">${th("try_again")}</button>`
          : `<p role="status">${th("loading_notes")}</p>`;
        return;
      }
      if (initial && startWithEditor) selected = sorted()[0]?.id;
      initial = false;
      panel.innerHTML = `<aside class="notes-sidebar" aria-label="${th("note_list")}">
        <div class="notes-sidebar-tools">
          ${onlyTasks ? `<strong>${th("open_tasks")}</strong>` : ""}
          ${action("new", t("new_note"), "plus")}
          ${action("from-clipboard", t("new_note_from_clipboard"), "clipboard")}
        </div>
        <input class="note-search" type="search" aria-label="${th("search_notes")}" placeholder="${th("search_notes_placeholder")}" data-note-search value="${escape(filter)}">
        <div class="note-list" data-note-list></div><div data-note-pages></div>
      </aside>
      <section class="notes-editor" data-note-editor aria-label="${th("note_editor")}"></section>
      <footer class="notes-footer"><span data-note-status role="status"></span>
        <button type="button" class="minor-button" data-note-action="retry" hidden>${th("try_again")}</button></footer>
      <dialog class="note-dialog" data-note-dialog aria-labelledby="note-dialog-title"></dialog>`;
      renderList();
      renderEditor();
    }
    if (!store.loaded) return;
    const note = current();
    const editor = $("[data-note-editor]");
    if (note) {
      let changed = false;
      for (const key of ["title", "body"] as const) {
        const field = editor.querySelector<HTMLInputElement | HTMLTextAreaElement>(`[data-note-field=${key}]`);
        if (field && field.value !== note[key]) {
          const { selectionStart, selectionEnd } = field;
          field.value = note[key];
          changed = true;
          if (key === "body") fitBody();
          if (field === document.activeElement) field.setSelectionRange(selectionStart, selectionEnd);
        }
      }
      for (const task of note.tasks) {
        const checkbox = editor.querySelector<HTMLInputElement>(`[data-note-check="${CSS.escape(task.id)}"]`);
        if (checkbox && checkbox.checked !== task.done) { checkbox.checked = task.done; changed = true; }
      }
      if (changed) renderList();
    }
    const status = $("[data-note-status]");
    if (status.textContent !== store.status) status.textContent = store.status;
    $<HTMLButtonElement>('[data-note-action="retry"]').hidden = !store.canRetry;
  }

  function notice(message: string): void {
    if (panel.isConnected && store.loaded) $("[data-note-status]").textContent = message;
  }

  function openNote(note: Note, focusTitle = false): void {
    selected = note.id;
    taskPage = imagePage = 0;
    if (focusTitle) notePage = 0;
    renderList();
    renderEditor();
    if (focusTitle) $("[data-note-field=title]").focus({ preventScroll: true });
    else panel.querySelector<HTMLElement>('[data-note-id="' + CSS.escape(note.id) + '"]')?.focus({ preventScroll: true });
  }

  function createNote(): Note | undefined {
    if (store.doc.notes.length >= maxNotes) {
      notice(t("limit_of_200_notes_reached"));
      return;
    }
    const note = newNote(now());
    store.doc.notes.unshift(note);
    filter = "";
    if (panel.isConnected) $<HTMLInputElement>("[data-note-search]").value = "";
    return note;
  }

  function addTask(note: Note): void {
    const input = $<HTMLInputElement>("[data-note-task]");
    const text = input.value.trim();
    if (!text) return;
    taskPage = Math.floor(note.tasks.length / 3);
    note.tasks.push({ id: noteId(), text, done: false, remindAt: null, reminded: false });
    input.value = "";
    store.edit(note);
    renderTasks(note);
    renderList();
    input.focus({ preventScroll: true });
  }

  async function attach(note: Note, png: string): Promise<void> {
    if (png.replace(/=+$/, "").length * .75 >= maxImageBytes + 1) throw Error(t("image_exceeds_5_mb"));
    const id = await backend.notesImagePut(png);
    if (!store.doc.notes.includes(note)) {
      await backend.notesImageDelete([id]);
      return;
    }
    imagePage = Math.floor(note.images.length / 3);
    note.images.push(id);
    store.edit(note);
    if (panel.isConnected && current() === note) renderImages(note);
  }

  async function pasteClipboard(into?: Note): Promise<void> {
    if (clipboardBusy) return;
    clipboardBusy = true;
    const doc = store.doc;
    try {
      const { text, imagePng } = await backend.clipboardRead();
      if (!panel.isConnected || doc !== store.doc) return;
      if (!text && !imagePng) { notice(t("clipboard_has_no_text_or_image")); return; }
      if (into && !doc.notes.includes(into)) return;
      const note = into ?? createNote();
      if (!note) return;
      if (text) {
        if (!into) note.body = text;
        else if (current() === note) {
          const field = $<HTMLTextAreaElement>("[data-note-field=body]");
          field.setRangeText(text, field.selectionStart, field.selectionEnd, "end");
          note.body = field.value;
          fitBody();
          field.focus({ preventScroll: true });
        } else note.body += text;
      }
      store.edit(note);
      if (!into) openNote(note, true);
      else renderList();
      if (imagePng) await attach(note, imagePng);
    } catch (error) {
      notice(error instanceof Error ? error.message : t("could_not_paste_from_clipboard"));
    } finally { clipboardBusy = false; }
  }

  function showDialog(markup: string, onClick: (event: MouseEvent, dialog: HTMLDialogElement) => void): void {
    const dialog = $<HTMLDialogElement>("[data-note-dialog]");
    dialog.innerHTML = markup;
    dialog.onclick = event => {
      const button = (event.target as Element).closest("button");
      if (button?.hasAttribute("data-note-cancel")) dialog.close();
      else onClick(event, dialog);
    };
    dialog.showModal();
  }

  function editReminder(note: Note, task?: NoteTask): void {
    const target = task ?? note;
    showDialog(`<header><h2 id="note-dialog-title">${task ? t("task_reminder") : t("note_reminder")}</h2>
      ${action("cancel", t("close"), "remove", " data-note-cancel")}</header>
      <div class="note-presets">
        ${[["15", t("minutes", { count: 15 })], ["60", t("hours", { count: 1 })], ["tonight", t("tonight_at_8_00_pm")], ["tomorrow", t("tomorrow_at_8_00_am")]]
          .map(([key, label]) => `<button type="button" class="minor-button" data-preset="${key}">${label}</button>`).join("")}
      </div>
      <form class="note-custom-time">
        <label>${th("date_and_time")}<input name="when" type="datetime-local" required value="${target.remindAt ? dateTimeInput(target.remindAt, jakarta) : ""}"></label>
        <button type="submit" class="primary-button">${th("set")}</button>
      </form>
      ${target.remindAt === null ? "" : `<button type="button" class="minor-button" data-preset="clear">${th("remove_reminder")}</button>`}`,
    (event, dialog) => {
      const preset = (event.target as Element).closest<HTMLElement>("[data-preset]")?.dataset.preset;
      if (preset) save(preset === "clear" ? null : quickReminder(preset, now()), dialog);
    });
    const dialog = $<HTMLDialogElement>("[data-note-dialog]");
    const form = dialog.querySelector("form")!;
    const when = form.elements.namedItem("when") as HTMLInputElement;
    when.addEventListener("input", () => when.setCustomValidity(""));
    form.onsubmit = event => {
      event.preventDefault();
      const timestamp = parseDateTime(when.value, jakarta);
      if (!Number.isFinite(timestamp) || timestamp <= now()) {
        when.setCustomValidity(t("choose_a_time_in_the_future"));
        when.reportValidity();
        return;
      }
      save(timestamp, dialog);
    };

    function save(at: number | null, dialog: HTMLDialogElement): void {
      dialog.close();
      scheduleReminder(target, at);
      store.edit(note);
      if (task) renderTasks(note);
      else $("[data-note-schedule]").innerHTML = reminderControl(note, undefined, jakarta);
      tick();
      const selector = task ? `[data-note-action="remind"][data-task="${CSS.escape(task.id)}"]`
        : '[data-note-schedule] button';
      $(selector).focus({ preventScroll: true });
    }
  }

  panel.addEventListener("click", event => {
    const pageButton = (event.target as Element).closest<HTMLButtonElement>("[data-page]");
    if (pageButton) {
      const { page, step } = pageButton.dataset;
      const change = Number(step);
      const note = current();
      if (page === "catatan") { notePage += change; renderList(); }
      if (note && page === "tugas") { taskPage += change; renderTasks(note); }
      if (note && page === "gambar") { imagePage += change; renderImages(note); }
      panel.querySelector<HTMLElement>(`[data-page="${page}"][data-step="${step}"]:enabled`)?.focus();
      return;
    }
    const button = (event.target as Element).closest<HTMLButtonElement>("[data-note-action]");
    if (!button) return;
    const { noteAction: key, noteId: id } = button.dataset;
    const note = current();
    if (key === "load") void store.load();
    else if (key === "retry") void store.flush();
    else if (key === "from-clipboard") void pasteClipboard();
    else if (key === "new") {
      const created = createNote();
      if (created) { store.edit(created); openNote(created, true); }
    } else if (key === "open") {
      const next = store.doc.notes.find(note => note.id === id);
      if (next) openNote(next);
    } else if (note) {
      const task = note.tasks.find(task => task.id === button.dataset.task);
      if (key === "expand") {
        expanded = !expanded;
        panel.toggleAttribute("data-note-expanded", expanded);
        renderEditor();
        $<HTMLButtonElement>('[data-note-action="expand"]').focus({ preventScroll: true });
      } else if (key === "paste") void pasteClipboard(note);
      else if (key === "overlay") void openOverlay?.(note.id).catch(error => { console.error(error); notice(t("could_not_connect_to_sticky_note")); });
      else if (key === "pin") {
        note.pinned = !note.pinned;
        button.setAttribute("aria-pressed", String(note.pinned));
        button.setAttribute("aria-label", note.pinned ? t("unpin") : t("pin_note"));
        store.edit(note);
        renderList();
      } else if (key === "color") {
        note.color = button.dataset.color || null;
        for (const swatch of panel.querySelectorAll("[data-color]")) swatch.setAttribute("aria-pressed", String(swatch === button));
        store.edit(note);
        renderList();
      } else if (key === "task-add") addTask(note);
      else if (key === "task-remove" && task) {
        note.tasks = note.tasks.filter(item => item !== task);
        store.edit(note);
        renderTasks(note);
        renderList();
        $("[data-note-task]").focus({ preventScroll: true });
      } else if (key === "remind") editReminder(note, task);
      else if (key === "delete") {
        showDialog(`<header><h2 id="note-dialog-title">${th("delete_note_question")}</h2></header>
          <p>${escape(titleOf(note))}</p><footer>
          <button type="button" class="minor-button" data-note-cancel autofocus>${th("cancel")}</button>
          <button type="button" class="primary-button" data-note-confirm>${th("delete")}</button></footer>`, (event, dialog) => {
          if (!(event.target as Element).closest("[data-note-confirm]")) return;
          dialog.close();
          store.doc.notes = store.doc.notes.filter(item => item !== note);
          selected = sorted()[0]?.id;
          store.edit(undefined, note.images);
          renderList();
          renderEditor();
          $("[data-note-action=new]").focus({ preventScroll: true });
        });
      } else if (key === "image") {
        const id = button.dataset.image!;
        showDialog(`<header><h2 id="note-dialog-title">${th("image_preview")}</h2>${action("cancel", t("close_preview"), "remove", " data-note-cancel")}</header>
          <img class="note-preview" alt="${th("attached_image")}" src="${escape(button.querySelector("img")!.src)}">
          <footer><button type="button" class="minor-button" data-note-confirm>${th("remove_image")}</button></footer>`, (event, dialog) => {
          if (!(event.target as Element).closest("[data-note-confirm]")) return;
          dialog.close();
          note.images = note.images.filter(image => image !== id);
          store.edit(note, [id]);
          renderImages(note);
          $("[data-note-action=paste]").focus({ preventScroll: true });
        });
      }
    }
  });

  panel.addEventListener("input", event => {
    const field = event.target as HTMLInputElement | HTMLTextAreaElement;
    if (field.hasAttribute("data-note-search")) {
      filter = field.value;
      notePage = 0;
      renderList();
      return;
    }
    const note = current();
    const key = field.dataset.noteField;
    if (note && (key === "body" || key === "title")) {
      note[key] = field.value;
      store.edit(note);
      renderList();
      if (key === "body") fitBody();
    }
  });
  panel.addEventListener("change", event => {
    const input = event.target as HTMLInputElement;
    const note = current();
    const task = note?.tasks.find(task => task.id === input.dataset.noteCheck);
    if (!note || !task) return;
    toggleTask(task, input.checked, now());
    store.edit(note);
    renderTasks(note);
    renderList();
    $(`[data-note-check="${CSS.escape(task.id)}"]`).focus({ preventScroll: true });
  });
  panel.addEventListener("keydown", event => {
    if (event.key !== "Enter" || event.isComposing || !(event.target as HTMLElement).hasAttribute("data-note-task")) return;
    event.preventDefault();
    const note = current();
    if (note) addTask(note);
  });
  panel.addEventListener("paste", event => {
    const field = event.target as HTMLElement;
    if (!field.matches("[data-note-field]")) return;
    const note = current();
    if (!note) return;
    const clipboard = event.clipboardData;
    const images = Array.from(clipboard?.files ?? []).filter(file => file.type.startsWith("image/"));
    const text = clipboard?.getData("text/plain");
    if (!images.length && !text) {
      event.preventDefault();
      void pasteClipboard(note);
      return;
    }
    if (!images.length) return;
    if (!text) event.preventDefault();
    void (async () => {
      for (const file of images) await attach(note, await pastedPng(file));
    })().catch(error => notice(error instanceof Error ? error.message : t("could_not_paste_image")));
  });

  refresh();
  return { refresh, tick, openTarget({ noteId, taskId }: NoteLink) {
    const note = store.doc.notes.find(note => note.id === noteId);
    if (!note || !store.loaded || !panel.isConnected) return;
    filter = "";
    $<HTMLInputElement>("[data-note-search]").value = "";
    notePage = Math.max(0, Math.floor(sorted().findIndex(item => item.id === noteId) / 6));
    openNote(note);
    const index = taskId ? note.tasks.findIndex(task => task.id === taskId) : -1;
    if (index >= 0) {
      taskPage = Math.floor(index / 3);
      renderTasks(note);
    }
    const field = index >= 0 ? $<HTMLElement>('[data-note-check="' + CSS.escape(taskId!) + '"]') : $("[data-note-field=title]");
    field.focus({ preventScroll: true });
    field.scrollIntoView({ block: "nearest" });
  }, relocalize() { loadState = ""; refresh(); }, updateReminders(noteId) {
    const note = current();
    if (note?.id !== noteId || !panel.isConnected) return;
    const active = panel.contains(document.activeElement) ? document.activeElement as HTMLElement : null;
    const taskId = active?.dataset.task ?? active?.dataset.noteCheck;
    const selector = taskId ? active?.dataset.noteCheck ? '[data-note-check="' + CSS.escape(taskId) + '"]'
      : '[data-note-action="' + active!.dataset.noteAction + '"][data-task="' + CSS.escape(taskId) + '"]'
      : active?.dataset.noteAction === "remind" ? "[data-note-schedule] button" : null;
    $("[data-note-schedule]").innerHTML = reminderControl(note, undefined, jakarta);
    renderTasks(note);
    renderList();
    if (selector) {
      const field = panel.querySelector<HTMLElement>(selector + ":enabled") ?? (taskId ? panel.querySelector<HTMLElement>('[data-note-check="' + CSS.escape(taskId) + '"]') : null);
      field?.focus({ preventScroll: true });
    }
  } };
}
