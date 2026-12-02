import type { DownloadState } from "./contract";
import { escape, numeric, transferRate } from "./format";
import { icon } from "./icons";
import { t, th } from "./i18n";
import { pageOf, pager } from "./paging";

function fileSize(bytes: number): string {
  const values = ["B", "KB", "MB", "GB", "TB"];
  let unit = 0;
  let size = Math.max(0, bytes);
  while (size >= 1000 && unit < values.length - 1) {
    size /= 1000;
    unit++;
  }
  return numeric(size) + " " + values[unit];
}

export function paintDownloads(slot: HTMLElement, state: DownloadState, page: number, showEmpty = false): number {
  const ordered = [...state.active.filter(item => item.finished), ...state.active.filter(item => !item.finished)];
  const slice = pageOf(ordered.length, page, 3);
  const markup = ordered.length ? `<div class="downloads-heading"><strong>${th("downloads")}</strong>${pager(slice, "downloads")}</div>
    <ul class="downloads-list">${ordered.slice(slice.start, slice.end).map(item => {
      const size = fileSize(item.bytes);
      const path = escape(item.path);
      const note = item.finished ? size
        : t("downloads_bytes", { size }) + " · " + (item.rateBps ? transferRate(item.rateBps) : t("downloads_paused"));
      const drag = item.finished ? ` data-download-drag title="${th("downloads_drag", { name: item.name })}"` : "";
      const actions = item.finished ? `<button type="button" class="minor-button" data-download="open">${th("file_open")}</button>
        <button type="button" class="icon-button" data-download="shelf" aria-label="${th("downloads_shelf")}" title="${th("downloads_shelf")}">${icon("inbox", 16)}</button>` : "";
      return `<li data-download-path="${path}" data-download-finished="${item.finished}"><span class="download-identity"${drag}>
        ${icon(item.finished ? "file" : "download", 16)}<span><b title="${escape(item.name)}">${escape(item.name)}</b><small>${escape(note)}</small></span></span>${actions}</li>`;
    }).join("")}</ul>` : showEmpty
    ? `<div class="downloads-heading"><strong>${th("downloads")}</strong></div><p class="file-note">${th("downloads_empty")}</p>` : "";
  if (slot.dataset.markup !== markup) {
    const active = document.activeElement as HTMLElement | null;
    const path = slot.contains(active) ? active?.closest<HTMLElement>("[data-download-path]")?.dataset.downloadPath : undefined;
    const action = active?.dataset.download;
    const step = slot.contains(active) && active?.dataset.page === "downloads" ? active.dataset.step : undefined;
    slot.hidden = !markup;
    slot.dataset.markup = markup;
    slot.innerHTML = markup;
    if (path && action) {
      slot.querySelector<HTMLElement>(`[data-download-path="${CSS.escape(path)}"] [data-download="${CSS.escape(action)}"]`)?.focus({ preventScroll: true });
    } else if (step) {
      (slot.querySelector<HTMLElement>(`[data-step="${CSS.escape(step)}"]:enabled`)
        ?? slot.querySelector<HTMLElement>("[data-page=downloads]:enabled"))?.focus({ preventScroll: true });
    }
  }
  return slice.index;
}
