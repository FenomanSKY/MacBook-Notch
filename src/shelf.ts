import { t, th } from "./i18n";
// [Diubah oleh Gemini - 2026-11-29] Dipindahkan dari src/v6/shelf.ts untuk menyatukan satu sumber kebenaran di src/.
import type { ShelfItem } from "./contract";
import { escape, imageUrl, numeric } from "./format";
import { icon } from "./icons";
import { pageOf, pager } from "./paging";

function size(bytes: number | null): string {
  if (bytes === null) return "—";
  if (bytes < 1000) return numeric(bytes) + " B";
  if (bytes < 1e6) return numeric(bytes / 1000) + " KB";
  if (bytes < 1e9) return numeric(bytes / 1e6) + " MB";
  return numeric(bytes / 1e9) + " GB";
}

export function renderShelf(items: ShelfItem[], max: number, message: string, index: number): string {
  const page = pageOf(items.length, index, 6);
  return `<div class="shelf"><div class="subheading"><h2>${th("file_shelf")}</h2><span>` + items.length + ' / ' + max + '</span>' +
    '<button class="minor-button" type="button" data-shelf="clear"' + (items.length ? '' : ' disabled') +
    `>${th("clear")}</button></div><p class="shelf-hint">${th("shelf_drop_and_drag")}</p>` +
    '<p class="shelf-error" role="status"' + (message ? '' : ' hidden') + '>' + escape(message) + '</p>' +
    (items.length ? '<ul class="shelf-list">' + items.slice(page.start, page.end).map(item => {
      const id = escape(item.id);
      const name = item.name;
      const image = imageUrl(item.icon);
      return '<li data-shelf-id="' + id + '"' + (item.exists ? "" : " data-missing") + '><div class="file-identity"' + (item.exists ? ' data-file-drag' : '') +
        ' title="' + escape(item.path) + '">' + (image ? '<img src="' + image + '" alt="">' : icon(item.isDir ? "folder" : "file", 20)) +
        '<span><strong>' + escape(name) + '</strong><small>' + (item.exists ? item.isDir ? t("folder") : size(item.sizeBytes) : t("file_not_found")) +
        '</small></span></div><button class="icon-button" type="button" data-shelf="reveal" aria-label="' + th("reveal_file_named", { name: item.name }) +
        `" title="${th("reveal_file")}"` + (item.exists ? "" : " disabled") + '>' + icon("folder", 16) + '</button>' +
        `<button class="icon-button" type="button" data-shelf="remove" aria-label="${th("remove_file", { name: item.name })}" title="${th("delete")}">` +
        icon("remove", 16) + '</button></li>';
    }).join("") + '</ul>' + pager(page, "file") : `<p class="empty" role="status">${th("no_saved_files_yet")}</p>`) + '</div>';
}
