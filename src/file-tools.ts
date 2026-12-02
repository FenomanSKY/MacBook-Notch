// [Diubah oleh Gemini - 2026-12-01] Re-ekspor dropMarkup & paintDropTargets dari file-drop-ui agar FileTools bisa dimuat malas.
import type { Backend } from "./backend";
import { escapeHtml, numberFormat, t, th, type MessageKey } from "./i18n";
import { icon } from "./icons";
import { accepts, converters, fileName, type Converter, type FileTool } from "./file-drop";
export { dropMarkup, paintDropTargets } from "./file-drop-ui";

export type FileOperation = Converter | "compress";
export type FileOptions = { dpi: 150 | 300; a4: boolean; format: "zip" | "7z"; level: "light" | "medium" | "strong" };
export type FileResult = { path: string; before: number; after: number; kept: boolean };
type State = "waiting" | "working" | "done" | "failed" | "cancelled";
type Job = { id: string; op: FileOperation; paths: string[]; options: FileOptions; state: State; progress: number; result?: FileResult; error?: MessageKey; cancelling?: boolean };

const cards = {
  "image-pdf": ["file_jpg_pdf", "file"],
  "word-pdf": ["file_word_pdf", "file"],
  "powerpoint-pdf": ["file_ppt_pdf", "panels"],
  "pdf-jpg": ["file_pdf_jpg", "file"],
  "pdf-word": ["file_pdf_word", "file"],
  "pdf-powerpoint": ["file_pdf_ppt", "panels"],
} as const;
const toPdf = ["image-pdf", "word-pdf", "powerpoint-pdf"] as const;
const fromPdf = ["pdf-jpg", "pdf-word", "pdf-powerpoint"] as const;
const stateLabels = { waiting: "file_waiting", working: "file_working", done: "file_done", failed: "file_failed", cancelled: "file_cancelled" } as const;
const errors: Record<string, MessageKey> = { officeMissing: "file_office_missing", officeBusy: "file_office_busy", officeUnavailable: "file_office_unavailable",
  badInput: "file_bad_input", timeout: "file_timeout", unsupported: "file_unsupported", unsafeArchive: "file_unsafe_archive", io: "file_io" };
const errorKey = (error: unknown) => Object.hasOwn(errors, String(error)) ? errors[String(error)] : "file_job_error";
const size = (bytes: number) => {
  const units = ["B", "KB", "MB", "GB", "TB"];
  const unit = Math.min(units.length - 1, Math.max(0, Math.floor(Math.log10(bytes || 1) / 3)));
  return numberFormat(bytes / 1000 ** unit, { maximumFractionDigits: 1 }) + " " + units[unit];
};

export function conversionBatches(paths: string[], pdf: typeof fromPdf[number]): [FileOperation, string[]][] {
  const images = paths.filter(path => accepts("image-pdf", path));
  const batches: [FileOperation, string[]][] = [];
  for (const path of paths) {
    if (path === images[0]) batches.push(["image-pdf", images]);
    else if (accepts("word-pdf", path)) batches.push(["word-pdf", [path]]);
    else if (accepts("powerpoint-pdf", path)) batches.push(["powerpoint-pdf", [path]]);
    else if (accepts(pdf, path)) batches.push([pdf, [path]]);
  }
  return batches;
}

function newId(): string {
  const hex = Array.from(crypto.getRandomValues(new Uint8Array(16)), value => value.toString(16).padStart(2, "0")).join("");
  return [hex.slice(0, 8), hex.slice(8, 12), hex.slice(12, 16), hex.slice(16, 20), hex.slice(20)].join("-");
}

export class FileTools {
  #jobs: Job[] = [];
  #running = false;
  #picking = false;
  #notice: Partial<Record<FileTool, MessageKey>> = {};
  #confirmClear: Partial<Record<FileTool, boolean>> = {};
  #pdf: typeof fromPdf[number] = "pdf-jpg";
  #options: FileOptions = { dpi: 150, a4: false, format: "zip", level: "medium" };

  get picking(): boolean { return this.#picking; }

  #backend: Backend;
  #update: () => void;

  constructor(backend: Backend, update: () => void) {
    this.#backend = backend;
    this.#update = update;
  }

  add(tool: FileTool, paths: string[], converter?: Converter): void {
    const unique = [...new Set(paths)];
    const matching = converter ? unique.filter(path => accepts(converter, path)) : unique;
    const batches: [FileOperation, string[]][] = tool === "compress" ? [["compress", unique]]
      : converter === "image-pdf" ? [[converter, matching]]
      : converter ? matching.map(path => [converter, [path]])
      : conversionBatches(unique, this.#pdf);
    const accepted = batches.reduce((count, [, files]) => count + files.length, 0);
    this.#notice[tool] = accepted === unique.length ? undefined : accepted ? "file_drop_partial" : "file_unsupported";
    for (const [op, files] of batches) {
      if (files.length) this.#jobs.push({ id: newId(), op, paths: files, options: { ...this.#options }, state: "waiting", progress: 0 });
    }
    this.#update();
    void this.#drain();
  }

  async #drain(): Promise<void> {
    if (this.#running) return;
    this.#running = true;
    try {
      let job: Job | undefined;
      while ((job = this.#jobs.find(item => item.state === "waiting"))) {
        const current = job;
        job.state = "working";
        this.#update();
        try {
          job.result = await this.#backend.fileRun(job.id, job.op, job.paths, job.options, value => {
            current.progress = value;
            this.#update();
          });
          job.state = "done";
        } catch (error) {
          job.state = error === "cancelled" ? "cancelled" : "failed";
          job.error = errorKey(error);
        }
        this.#update();
      }
    } finally { this.#running = false; }
  }

  async click(button: HTMLButtonElement, tool: FileTool): Promise<void> {
    const action = button.dataset.fileAction;
    if (action === "pick" || action === "folder" || action === "card") {
      if (this.#picking) return;
      this.#picking = true;
      const converter = button.dataset.converter as Converter | undefined;
      try {
        const filters = converter ? [...converters[converter]] : tool === "convert" ? [...new Set(Object.values(converters).flat())] : [];
        const paths = await this.#backend.filePick(action === "folder", filters);
        if (paths.length) this.add(tool, paths, converter);
      } catch (error) { this.#notice[tool] = errorKey(error); this.#update(); }
      finally { this.#picking = false; }
      return;
    }
    if (action === "clear" || action === "clear-cancel") {
      this.#confirmClear[tool] = action === "clear";
      this.#update();
      return;
    }
    if (action === "clear-confirm") {
      // [Claude 2026-12-01] Hapus riwayat yang sudah selesai + berkas hasilnya. Berkas asli tidak disentuh:
      // hasil "kept" menunjuk ke berkas sumber, dan backend hanya menghapus yang dibuatnya sendiri.
      const finished = this.#finished(tool);
      const created = finished.flatMap(job => job.result && !job.result.kept ? [job.result.path] : []);
      this.#confirmClear[tool] = false;
      try {
        if (created.length) await this.#backend.fileDiscard(created);
        this.#jobs = this.#jobs.filter(job => !finished.includes(job));
        delete this.#notice[tool];
      } catch (error) { this.#notice[tool] = errorKey(error); }
      this.#update();
      return;
    }
    const job = this.#jobs.find(item => item.id === button.closest<HTMLElement>("[data-file-job]")?.dataset.fileJob);
    if (!job) return;
    try {
      if (action === "cancel" && job.state === "waiting") job.state = "cancelled";
      if (action === "cancel" && job.state === "working") {
        job.cancelling = true;
        this.#update();
        await this.#backend.fileCancel(job.id);
      }
      if ((action === "open" || action === "reveal") && job.result) await this.#backend.fileOpen(job.result.path, action === "reveal");
    } catch (error) { job.cancelling = false; this.#notice[tool] = errorKey(error); }
    this.#update();
  }

  change(select: HTMLSelectElement): void {
    const value = select.value;
    switch (select.dataset.fileOption) {
      case "pdf": if (fromPdf.some(op => op === value)) this.#pdf = value as typeof fromPdf[number]; break;
      case "dpi": this.#options.dpi = value === "300" ? 300 : 150; break;
      case "a4": this.#options.a4 = value === "a4"; break;
      case "format": this.#options.format = value === "7z" ? "7z" : "zip"; break;
      case "level": if (value === "light" || value === "medium" || value === "strong") this.#options.level = value;
    }
  }

  mount(tool: FileTool): string {
    const select = (key: string, name: MessageKey, current: string | number, values: [string | number, string][]) =>
      `<label>${th(name)}<select data-file-option="${key}">${values.map(([value, label]) =>
        `<option value="${value}"${value === current ? " selected" : ""}>${escapeHtml(label)}</option>`).join("")}</select></label>`;
    const column = (title: MessageKey, ops: readonly Converter[]) => `<section><h2>${th(title)}</h2>${ops.map(op =>
      `<button type="button" class="file-converter" data-file-action="card" data-converter="${op}">
        ${icon(cards[op][1], 15)}<span><strong>${th(cards[op][0])}</strong>${op === "pdf-powerpoint" ? `<small>${th("file_image_slides")}</small>` : ""}</span>
      </button>`).join("")}</section>`;
    const config = tool === "convert" ? [
      select("pdf", "file_pdf_drop", this.#pdf, fromPdf.map(op => [op, t(cards[op][0])])),
      select("a4", "file_page_size", this.#options.a4 ? "a4" : "image", [["image", t("file_image_size")], ["a4", t("file_a4")]]),
      select("dpi", "file_resolution", this.#options.dpi, [150, 300].map(dpi => [dpi, t("file_dpi", { dpi })])),
    ] : [
      select("format", "file_archive", this.#options.format, [["zip", t("file_zip")], ["7z", t("file_7z")]]),
      select("level", "file_level", this.#options.level, (["light", "medium", "strong"] as const).map(level => [level, t(`file_${level}`)])),
    ];
    return `<div class="file-tools">${tool === "convert" ? `<div class="file-converters">${column("file_to_pdf", toPdf)}${column("file_from_pdf", fromPdf)}</div>` : ""}
      <div class="file-options">${config.join("")}</div>
      <div class="file-pick" data-drop-target="${tool}"><span>${icon("inbox", 15)} ${th("file_drop_here")}<small></small></span>
        <button class="minor-button" type="button" data-file-action="pick">${th("file_choose")}</button>
        ${tool === "compress" ? `<button class="minor-button" type="button" data-file-action="folder">${th("file_choose_folder")}</button>` : ""}</div>
      ${tool === "compress" ? `<p class="file-note">${th("file_rar_note")}</p>` : ""}
      <h2>${th("file_queue")}</h2><div class="file-jobs" data-file-jobs></div></div>`;
  }

  paint(tool: FileTool, root: HTMLElement): void {
    const list = root.querySelector<HTMLElement>("[data-file-jobs]")!;
    const jobs = this.#jobs.filter(job => (job.op === "compress" ? "compress" : "convert") === tool).slice().reverse();
    const notice = this.#notice[tool];
    const markup = (notice ? `<p class="file-note" role="status">${th(notice)}</p>` : "") + this.#clearBar(tool) +
      (!jobs.length ? `<p class="file-note">${th("file_queue_empty")}</p>` : `<ul>${jobs.map(job => {
        const { path, before, after, kept } = job.result ?? { path: "", before: 0, after: 0, kept: false };
        const saved = before ? Math.round((1 - after / before) * 100) : 0;
        const title = fileName(job.paths[0]);
        const button = (action: string, label: MessageKey, disabled = false) =>
          `<button class="minor-button" type="button" data-file-action="${action}"${disabled ? " disabled" : ""}>${th(label)}</button>`;
        return `<li data-file-job="${job.id}" data-state="${job.state}">
          <div><strong title="${escapeHtml(title)}">${job.paths.length === 1 ? escapeHtml(title) : th("file_batch_name", { name: title, count: job.paths.length - 1 })}</strong>
          <small>${th(job.op === "compress" ? "file_compress" : cards[job.op][0])} · ${th(stateLabels[job.state])}</small>
          ${job.state === "working" ? `<progress max="100" value="0" aria-label="${th("file_working")}"></progress>` : ""}
          ${job.state === "failed" ? `<small role="status">${th(job.error!)}</small>` : ""}
          ${path && job.op === "compress" ? `<small>${saved >= 0 ? th("file_saved", { before: size(before), after: size(after), saved }) : th("file_larger", { before: size(before), after: size(after), change: -saved })}</small>${kept ? `<small>${th("file_same_size")}</small>` : ""}` : ""}
          </div><div>${path ? button("open", "file_open") + button("reveal", "file_reveal")
            : job.state === "waiting" || job.state === "working" ? button("cancel", "file_cancel", job.cancelling) : ""}</div>
        </li>`;
      }).join("")}</ul>`);
    if (list.dataset.markup === markup) { this.#progress(list, jobs); return; }
    const focus = list.contains(document.activeElement) ? document.activeElement as HTMLElement : null;
    const id = focus?.closest<HTMLElement>("[data-file-job]")?.dataset.fileJob;
    const action = focus?.dataset.fileAction;
    const scroll = list.scrollTop;
    list.dataset.markup = markup;
    list.innerHTML = markup;
    this.#progress(list, jobs);
    list.scrollTop = scroll;
    if (id && action) list.querySelector<HTMLElement>(`[data-file-job="${id}"] [data-file-action="${action}"]`)?.focus({ preventScroll: true });
  }

  #finished(tool: FileTool): Job[] {
    return this.#jobs.filter(job => (job.op === "compress" ? "compress" : "convert") === tool &&
      (job.state === "done" || job.state === "failed" || job.state === "cancelled"));
  }

  #clearBar(tool: FileTool): string {
    const finished = this.#finished(tool);
    if (!finished.length) return "";
    const files = finished.filter(job => job.result && !job.result.kept).length;
    if (!this.#confirmClear[tool]) return `<div class="file-clear"><button class="minor-button" type="button" data-file-action="clear">${th("file_clear_history")}</button></div>`;
    return `<div class="file-clear" data-confirm><p role="alert">${th("file_clear_confirm", { count: finished.length, files })}</p>
      <button class="minor-button" type="button" data-file-action="clear-confirm">${th(files ? "file_clear_delete" : "file_clear_only")}</button>
      <button class="minor-button" type="button" data-file-action="clear-cancel">${th("cancel")}</button></div>`;
  }

  #progress(list: HTMLElement, jobs: Job[]): void {
    const working = jobs.find(job => job.state === "working");
    const meter = list.querySelector<HTMLProgressElement>("progress");
    if (working && meter && meter.value !== working.progress) meter.value = working.progress;
  }
}
