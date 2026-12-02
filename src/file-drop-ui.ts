// [Diubah oleh Gemini - 2026-12-01] Markup zona lepas file ringan agar FileTools (15 KB) hanya dimuat saat dibutuhkan.
import { t, th } from "./i18n";
import { icon } from "./icons";
import { eligible, type DropTarget } from "./file-drop";

export function dropMarkup(): string {
  return `<div class="file-drop-grid" aria-label="${th("file_drop_title")}">
    ${([["shelf", "file_drop_shelf", "folder"], ["convert", "file_convert", "repeat"], ["compress", "file_compress", "inbox"]] as const).map(([zone, label, glyph]) =>
      `<div class="file-drop-cell" data-drop-target="${zone}">${icon(glyph, 17)}<strong>${th(label)}</strong><small></small></div>`).join("")}
  </div>`;
}

export function paintDropTargets(root: HTMLElement, paths: string[], point?: { x: number; y: number }): DropTarget | undefined {
  const hit = point && document.elementFromPoint(point.x, point.y)?.closest<HTMLElement>("[data-drop-target]");
  let target: DropTarget | undefined;
  for (const el of root.querySelectorAll<HTMLElement>("[data-drop-target]")) {
    const zone = el.dataset.dropTarget as DropTarget;
    const enabled = !paths.length || eligible(zone, paths);
    el.setAttribute("aria-disabled", String(!enabled));
    const active = !!paths.length && enabled && el === hit;
    el.toggleAttribute("data-drop-hover", active);
    if (active) target = zone;
    const hint = el.querySelector("small");
    const reason = !enabled ? t("file_drop_formats") : zone === "convert" && paths.some(path => !eligible(zone, [path])) ? t("file_drop_partial") : "";
    if (hint && hint.textContent !== reason) hint.textContent = reason;
  }
  return target;
}
