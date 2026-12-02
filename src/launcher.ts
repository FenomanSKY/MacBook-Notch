import { t, th, locale } from "./i18n";
import type { AppEntry, Note, Settings } from "./contract";
import { escape, imageUrl } from "./format";
import { icon } from "./icons";
import { pageOf, pager } from "./paging";

export function pendingTaskCount(notes: Note[]): number {
  return notes.reduce((total, note) => total + note.tasks.filter(task => !task.done).length, 0);
}

export function taskBadge(count: number): string | null {
  return count > 1 ? String(count) : count === 1 ? "" : null;
}

export function appIcon(app: AppEntry | undefined): string {
  const image = imageUrl(app?.icon ?? null);
  return image ? `<img src="${image}" alt="">` : icon("folder", 18);
}

// [Diubah oleh Gemini - 2026-11-29] Tambah ajakan "Tambah shortcut" saat tab Perangkat belum memiliki app pilihan.
export function launcherMarkup(apps: AppEntry[], ids: string[], count: number, detail: boolean, canAdd = detail, tasksLink = true): string {
  const entries = ids.flatMap(id => apps.find(app => app.id === id) ?? []);
  const badge = taskBadge(count);
  const task = tasksLink ? "button" : "span";
  const showAdd = detail && canAdd && !entries.length;
  if (!entries.length && badge === null && !showAdd) return "";
  if (!entries.length && badge === null && showAdd) {
    return `<section class="launcher launcher-empty" aria-label="${th("app_shortcuts")}">
      <div class="launcher-empty-bar">
        <h2>${th("shortcuts")}</h2>
        <button type="button" class="minor-button launcher-add" data-open-launcher-settings>${icon("plus", 13)} ${th("add_shortcut")}</button>
      </div>
    </section>`;
  }
  const cols = entries.length ? Math.min(4, entries.length) : (badge !== null && showAdd ? 2 : 1);
  return `<section class="launcher" aria-label="${th("app_shortcuts")}">
    ${detail ? `<h2>${th("shortcuts")}</h2>` : ""}
    <div class="launcher-grid" style="--launcher-cols:${cols}">
      ${entries.map(app => `<button type="button" class="launcher-tile" data-launch-app="${escape(app.id)}" title="${escape(app.name)}">
        <span class="launcher-icon">${appIcon(app)}</span><span>${escape(app.name)}</span></button>`).join("")}
      ${badge === null ? "" : `<${task} class="launcher-tile task-tile" data-task-tile ${tasksLink ? 'type="button" data-launch-tasks' : ""} title="${th("open_tasks_count", { count })}" aria-label="${th("open_tasks_count", { count })}">
        <span class="launcher-icon">${icon("check", 18)}<i class="task-badge" aria-hidden="true">${badge}</i></span><span>${th("tasks")}</span></${task}>`}
      ${showAdd ? `<button type="button" class="launcher-tile launcher-add" data-open-launcher-settings title="${th("choose_app_shortcuts_in_settings")}">
        <span class="launcher-icon">${icon("plus", 16)}</span><span>${th("add_shortcut")}</span></button>` : ""}
    </div>
  </section>`;
}

export function bindLauncher(section: HTMLElement, initial: NonNullable<Settings["launcher"]>, load: (refresh?: boolean) => Promise<AppEntry[]>) {
  const list = section.querySelector<HTMLElement>("[data-app-picker]")!;
  const order = section.querySelector<HTMLElement>("[data-app-order]")!;
  const search = section.querySelector<HTMLInputElement>("[data-app-search]")!;
  const status = section.querySelector<HTMLElement>("[data-app-status]")!;
  let apps: AppEntry[] = [];
  let selected = [...initial.apps];
  let page = 0;
  let loading = false;
  let ready = false;

  function render() {
    const query = search.value.trim().toLocaleLowerCase(locale());
    const matches = apps.filter(app => app.name.toLocaleLowerCase(locale()).includes(query));
    const slice = pageOf(matches.length, page, 4);
    page = slice.index;
    list.innerHTML = matches.slice(slice.start, slice.end).map(app => {
      const checked = selected.includes(app.id);
      return `<label title="${escape(app.name)}"><input type="checkbox" data-pick-app="${escape(app.id)}"
        ${checked ? "checked" : selected.length >= initial.maxApps ? "disabled" : ""}>${appIcon(app)}<span>${escape(app.name)}</span></label>`;
    }).join("") || (ready ? `<p>${th("app_not_found")}</p>` : "");
    order.innerHTML = selected.map((id, index) => {
      const name = apps.find(app => app.id === id)?.name ?? t("app_unavailable");
      return `<div class="app-order-item" title="${escape(name)}"><strong>${escape(name)}</strong>
        <button type="button" data-order="${index}" data-step="-1" aria-label="${th("move_up", { name })}" ${index === 0 ? "disabled" : ""}>↑</button>
        <button type="button" data-order="${index}" data-step="1" aria-label="${th("move_down", { name })}" ${index === selected.length - 1 ? "disabled" : ""}>↓</button>
        <button type="button" data-order="${index}" aria-label="${th("remove_named", { name })}">×</button></div>`;
    }).join("");
    section.querySelector("[data-app-pages]")!.innerHTML = pager(slice, "aplikasi");
    section.querySelector("[data-app-count]")!.textContent = `${selected.length}/${initial.maxApps}`;
  }

  async function show(refresh = false): Promise<void> {
    if (loading || (ready && !refresh)) return;
    loading = true;
    status.textContent = t("loading_apps");
    try {
      apps = await load(refresh);
      ready = true;
      status.textContent = "";
    } catch {
      status.textContent = t("could_not_load_apps_select_reload_to_try_again");
    } finally {
      loading = false;
      render();
    }
  }

  section.addEventListener("input", event => {
    if (event.target === search) { page = 0; render(); }
  });
  section.addEventListener("change", event => {
    const field = event.target as HTMLInputElement;
    const id = field.dataset.pickApp;
    if (id === undefined) return;
    if (!field.checked) selected = selected.filter(value => value !== id);
    else if (selected.length < initial.maxApps) selected.push(id);
    render();
    list.querySelector<HTMLElement>(`[data-pick-app="${CSS.escape(id)}"]`)?.focus();
  });
  section.addEventListener("click", event => {
    const button = (event.target as Element).closest<HTMLButtonElement>("button");
    if (!button) return;
    if (button.hasAttribute("data-app-refresh")) void show(true);
    if (button.dataset.page === "aplikasi") { page += Number(button.dataset.step); render(); }
    if (button.dataset.order === undefined) return;
    const index = Number(button.dataset.order);
    const step = Number(button.dataset.step);
    if (!step) selected.splice(index, 1);
    else [selected[index], selected[index + step]] = [selected[index + step], selected[index]];
    render();
    order.querySelector<HTMLElement>(`[data-order="${step ? index + step : Math.min(index, selected.length - 1)}"]:enabled`)?.focus();
  });
  render();
  return { show, ids: () => [...selected] };
}
