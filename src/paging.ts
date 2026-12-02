import { th } from "./i18n";
// [Diubah oleh Gemini - 2026-11-29] Dipindahkan dari src/v6/paging.ts untuk menyatukan satu sumber kebenaran di src/.
export function pageOf(total: number, page: number, size: number) {
  const pages = Math.max(1, Math.ceil(total / size));
  const index = Math.min(Math.max(0, page), pages - 1);
  return { index, pages, start: index * size, end: (index + 1) * size };
}

export function pager(page: ReturnType<typeof pageOf>, name: string): string {
  if (page.pages < 2) return "";
  return `<div class="pager" role="group" aria-label="${th("pages")}">
    <button type="button" class="minor-button" data-page="${name}" data-step="-1" aria-label="${th("previous_page")}" ${page.index ? "" : "disabled"}>‹</button>
    <span>${th("page_count", { page: page.index + 1, total: page.pages })}</span>
    <button type="button" class="minor-button" data-page="${name}" data-step="1" aria-label="${th("next_page")}" ${page.index + 1 < page.pages ? "" : "disabled"}>›</button>
  </div>`;
}
