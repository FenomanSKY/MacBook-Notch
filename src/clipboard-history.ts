import { t, th, locale } from "./i18n";
import type { Backend } from "./backend";
import { escape, imageUrl } from "./format";
import { icon } from "./icons";

export type ClipboardAction = "copy" | "pin" | "remove" | "clear";
export interface ClipboardItem {
  id: string;
  pinned: boolean;
  text: string | null;
  imagePng: string | null;
}

export function mountClipboard(container: HTMLElement, backend: Backend) {
  const root = document.createElement("section");
  root.className = "clipboard-panel";
  root.setAttribute("aria-label", t("clipboard_history"));
  root.innerHTML = `<div class="clipboard-toolbar"><input type="search" data-clipboard-search placeholder="${th("search_text")}" aria-label="${th("search_clipboard_history")}">
    <button type="button" data-clipboard-action="clear">${th("clear_all")}</button></div>
    <div class="clipboard-list" data-clipboard-list></div><p class="control-status" role="status" hidden></p>`;
  container.replaceChildren(root);
  const list = root.querySelector<HTMLElement>("[data-clipboard-list]")!;
  const input = root.querySelector<HTMLInputElement>("input")!;
  const clear = root.querySelector<HTMLButtonElement>("[data-clipboard-action=clear]")!;
  const status = root.querySelector<HTMLParagraphElement>("[role=status]")!;
  let rows: ClipboardItem[] = [];
  let listVersion = 0;
  let loaded = false;
  let busy = false;

  function tell(message: string) {
    status.textContent = message;
    status.hidden = !message;
  }

  function paint() {
    const search = input.value.trim().toLocaleLowerCase(locale());
    const visible = rows.filter(row => !search || (row.text ?? t("image")).toLocaleLowerCase(locale()).includes(search));
    clear.disabled = busy || !rows.length;
    list.setAttribute("aria-busy", String(!loaded || busy));
    const active = list.contains(document.activeElement) ? document.activeElement as HTMLButtonElement : null;
    const id = active?.closest<HTMLElement>("[data-clip-id]")?.dataset.clipId;
    const action = active?.dataset.clipboardAction;
    list.innerHTML = visible.map(row => {
      const image = imageUrl(row.imagePng);
      const label = row.text || t("image");
      const pin = row.pinned ? t("unpin") : t("pin");
      return `<div class="clipboard-row" data-clip-id="${escape(row.id)}">
        <button type="button" class="clipboard-copy" data-clipboard-action="copy" title="${th("copy_to_clipboard")}">${image ? `<img src="${escape(image)}" alt="${th("clipboard_image")}">` : ""}<span>${escape(label)}</span></button>
        <button type="button" class="icon-button" data-clipboard-action="pin" aria-label="${pin}" title="${pin}" aria-pressed="${row.pinned}">${icon("pushpin", 15)}</button>
        <button type="button" class="icon-button" data-clipboard-action="remove" aria-label="${th("delete_entry")}" title="${th("delete_entry")}">${icon("remove", 15)}</button></div>`;
    }).join("") || `<p class="empty" role="status">${!loaded ? t("loading_history") : search ? t("no_search_results") : t("history_is_empty_copy_text_or_an_image_to_start")}</p>`;
    if (active && id && action) {
      const refocus = list.querySelector<HTMLElement>(`[data-clip-id="${CSS.escape(id)}"] [data-clipboard-action="${CSS.escape(action)}"]`);
      (refocus ?? input).focus({ preventScroll: true });
    }
  }

  async function refresh() {
    const version = ++listVersion;
    try {
      const result = await backend.clipboardHistoryList();
      if (version !== listVersion || !root.isConnected) return;
      loaded = true;
      rows = result;
      paint();
    } catch {
      if (version !== listVersion || !root.isConnected) return;
      loaded = true;
      paint();
      tell(t("could_not_load_clipboard_history"));
    }
  }

  input.addEventListener("input", paint);
  root.addEventListener("click", async event => {
    const button = (event.target as Element).closest<HTMLButtonElement>("[data-clipboard-action]");
    if (!button || busy) return;
    const action = button.dataset.clipboardAction as ClipboardAction;
    const id = button.closest<HTMLElement>("[data-clip-id]")?.dataset.clipId;
    busy = true;
    clear.disabled = true;
    list.setAttribute("aria-busy", "true");
    tell("");
    try {
      await backend.clipboardHistoryAction(action, id);
      if (action === "copy") tell(t("copied_to_clipboard"));
      await refresh();
    } catch {
      tell(t("could_not_update_clipboard_history"));
    } finally {
      busy = false;
      list.setAttribute("aria-busy", String(!loaded));
      clear.disabled = !rows.length;
    }
  });

  void refresh();
  return { refresh };
}
