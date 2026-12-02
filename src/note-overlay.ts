import { localizeWindow } from "./i18n/window";
import { t, th } from "./i18n";
import "./note-overlay.css";
import "./voice.css";
import { bindNoteVoice, noteVoiceButton, noteVoicePreview } from "./note-voice";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { icon, type Glyph } from "./icons";
import type { NoteField, OverlayPlacement, OverlayView } from "./note-overlay-sync";

const root = document.querySelector<HTMLElement>("#overlay")!;
const tool = (action: string, label: string, glyph: Glyph, state = "") =>
  `<button type="button" data-overlay-action="${action}" aria-label="${label}" title="${label}" ${state}>${icon(glyph, 15)}</button>`;
root.innerHTML = `<header>
  <span class="sticky-drag" title="${th("drag_note")}">${icon("note", 16)}</span>
  <input name="title" aria-label="${th("note_title")}" placeholder="${th("untitled")}" disabled>
  ${noteVoiceButton()}
  ${tool("pin", t("keep_on_top"), "pushpin", 'aria-pressed="true"')}
  ${tool("collapse", t("collapse_note"), "collapse", 'aria-expanded="true"')}
  ${tool("close", t("close_sticky_note"), "remove")}
</header>
<div class="sticky-content">
  <textarea name="body" aria-label="${th("note_body")}" placeholder="${th("write_a_note")}" disabled></textarea>
  ${noteVoicePreview}
  <div class="sticky-tasks"></div>
  <div class="sticky-attachments" hidden></div>
</div>
<p class="sticky-error" role="status" hidden></p>
<span class="sticky-resize" title="${th("resize")}" aria-hidden="true"></span>`;

const title = root.querySelector<HTMLInputElement>("input")!;
const body = root.querySelector<HTMLTextAreaElement>("textarea")!;
const status = root.querySelector<HTMLElement>(".sticky-error")!;
const relocalizeVoice = bindNoteVoice(root, () => body);
const taskList = root.querySelector<HTMLElement>(".sticky-tasks")!;
const attachment = root.querySelector<HTMLElement>(".sticky-attachments")!;
const pin = root.querySelector<HTMLButtonElement>('[data-overlay-action="pin"]')!;
const collapse = root.querySelector<HTMLButtonElement>('[data-overlay-action="collapse"]')!;
const latest: Record<NoteField, number> = { title: 0, body: 0 };
const draft: Record<NoteField, string> = { title: "", body: "" };
let revision = -1;
let taskKey = "";
let attachmentCount = 0;
let pending = Promise.resolve();
const native = isTauri();

function showError() {
  status.textContent = t("could_not_connect_to_sticky_note");
  status.hidden = false;
}

function updatePlacement(state: OverlayPlacement) {
  const focusContent = root.querySelector(".sticky-content")?.contains(document.activeElement);
  root.toggleAttribute("data-collapsed", state.collapsed);
  if (state.collapsed && focusContent) collapse.focus({ preventScroll: true });
  pin.setAttribute("aria-pressed", String(state.onTop));
  collapse.setAttribute("aria-expanded", String(!state.collapsed));
  collapse.title = state.collapsed ? t("expand_note") : t("collapse_note");
  collapse.setAttribute("aria-label", collapse.title);
}

function render(view: OverlayView) {
  if (view.revision <= revision) return;
  revision = view.revision;
  root.dataset.theme = view.theme;
  const color = /^#[0-9a-f]{6}$/i.test(view.color ?? "") ? view.color! : "#d5a74a";
  root.style.setProperty("--sticky-accent", color);
  for (const field of [title, body]) {
    const key = field.name as NoteField;
    field.disabled = false;
    if (view.ack[key] < latest[key]) continue;
    draft[key] = view[key];
    if (field.value !== view[key]) {
      const { selectionStart, selectionEnd } = field;
      field.value = view[key];
      if (field === document.activeElement) field.setSelectionRange(selectionStart, selectionEnd);
    }
  }
  const taskJson = JSON.stringify(view.tasks);
  if (taskJson !== taskKey) {
    taskKey = taskJson;
    const activeTask = (document.activeElement as HTMLInputElement | null)?.dataset.task;
    taskList.replaceChildren(...view.tasks.map(task => {
      const label = document.createElement("label");
      const input = document.createElement("input");
      input.type = "checkbox";
      input.checked = task.done;
      input.dataset.task = task.id;
      label.append(input, document.createTextNode(task.text));
      return label;
    }));
    if (activeTask) taskList.querySelector<HTMLInputElement>(`[data-task="${CSS.escape(activeTask)}"]`)?.focus();
  }
  attachmentCount = view.attachments;
  paintAttachments();
}

function paintAttachments(): void {
  attachment.hidden = attachmentCount === 0;
  attachment.textContent = t("attached_images", { count: attachmentCount });
}

localizeWindow(() => {
  const feature = t("sticky_note");
  document.title = t("widget_title", { feature });
  root.setAttribute("aria-label", feature);
  root.querySelector<HTMLElement>(".sticky-drag")!.title = t("drag_note");
  root.querySelector<HTMLElement>(".sticky-resize")!.title = t("resize");
  title.setAttribute("aria-label", t("note_title"));
  title.placeholder = t("untitled");
  body.setAttribute("aria-label", t("note_body"));
  body.placeholder = t("write_a_note");
  relocalizeVoice();
  const close = root.querySelector<HTMLElement>('[data-overlay-action="close"]')!;
  close.setAttribute("aria-label", close.title = t("close_sticky_note"));
  pin.setAttribute("aria-label", pin.title = t("keep_on_top"));
  updatePlacement({ collapsed: root.hasAttribute("data-collapsed"), onTop: pin.getAttribute("aria-pressed") === "true" });
  if (!status.hidden) showError();
  paintAttachments();
});

if (native) {
  const win = getCurrentWindow();
  const request = (edit: object) => {
    pending = pending.then(() => invoke<OverlayPlacement>("note_overlay_request", { edit })).then(() => {}, showError);
  };
  root.addEventListener("input", event => {
    const field = event.target as HTMLInputElement | HTMLTextAreaElement;
    if (field !== title && field !== body) return;
    if ((event as InputEvent).isComposing) return;
    const key = field.name as NoteField;
    const before = draft[key];
    if (before === field.value) return;
    draft[key] = field.value;
    request({ field: key, before, value: field.value, seq: ++latest[key] });
  });
  root.addEventListener("compositionend", event => {
    event.target?.dispatchEvent(new Event("input", { bubbles: true }));
  });
  taskList.addEventListener("change", event => {
    const field = event.target as HTMLInputElement;
    request({ taskId: field.dataset.task, done: field.checked });
  });
  root.addEventListener("click", event => {
    const action = (event.target as Element).closest<HTMLElement>("[data-overlay-action]")?.dataset.overlayAction;
    if (!action) return;
    void pending.then(() => invoke<OverlayPlacement>("note_overlay_control", { action })).then(updatePlacement, showError);
  });
  root.addEventListener("pointerdown", event => {
    if (event.button !== 0) return;
    const target = event.target as HTMLElement;
    if (target.closest(".sticky-drag") || target.matches("header")) void win.startDragging().catch(showError);
    if (target.closest(".sticky-resize")) void win.startResizeDragging("SouthEast").catch(showError);
  });
  void listen<OverlayView>("note-overlay://state", ({ payload }) => render(payload))
    .then(() => invoke<OverlayPlacement>("note_overlay_request")).then(updatePlacement, showError);
} else {
  const sample = new URLSearchParams(location.search);
  render({
    title: sample.get("title") ?? "Rencana studio",
    body: sample.has("long") ? ("Cek revisi desain, siapkan berkas untuk rapat, dan tulis catatan tindak lanjut.\n").repeat(14)
      : "Bawa perlengkapan ke studio.\nSimpan referensi rute di sini.",
    color: sample.get("color"), theme: sample.get("theme") === "light" ? "light" : "dark",
    tasks: sample.has("long") ? [{ id: "sample", text: "Periksa daftar tugas", done: false }] : [],
    attachments: 0, ack: { title: 0, body: 0 }, revision: 0,
  });
  let collapsed = sample.has("collapsed");
  updatePlacement({ onTop: true, collapsed });
  collapse.addEventListener("click", () => { collapsed = !collapsed; updatePlacement({ onTop: true, collapsed }); });
}
