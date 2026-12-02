import { t, th } from "./i18n";
import { DEFAULT_MENU, type HoverItem, type MenuTab, type Settings } from "./contract";
import { islandMenu } from "./menu";
import { tabs } from "./panel";

const hoverLabels: Record<HoverItem, string> = {
  get weather() { return t("weather"); }, get device() { return t("cpu_and_ram"); }, get network() { return t("network"); }, get focus() { return t("focus"); },
  get battery() { return t("battery"); }, get launcher() { return t("launcher"); }, get tasks() { return t("tasks"); }, get note() { return t("note_reminder"); }, get streak() { return t("streak"); },
};

export const menuSection = `<section class="settings-section" id="settings-menu" data-section="menu" aria-label="${th("menu")}" hidden>
  <div class="menu-settings">
    <fieldset><legend>${th("panel_tabs")}</legend><div data-menu-tabs></div><p>${th("settings_is_always_shown")}</p></fieldset>
    <fieldset><legend>${th("hover_bowl")}</legend>
      ${DEFAULT_MENU.hover.map(key => `<label><input type="checkbox" data-menu-hover="${key}">${hoverLabels[key]}</label>`).join("")}
      <p>${th("the_clock_is_always_shown")}</p>
    </fieldset>
  </div>
  <button type="button" class="minor-button" data-menu-reset>${th("restore_defaults")}</button>
</section>`;

export function bindMenu(section: HTMLElement, initial: Settings["menu"]): () => NonNullable<Settings["menu"]> {
  const tabRows = section.querySelector<HTMLElement>("[data-menu-tabs]")!;
  const hover = [...section.querySelectorAll<HTMLInputElement>("[data-menu-hover]")];
  let selected: MenuTab[] = [];
  function renderTabs(focus?: MenuTab, step?: number) {
    const keys = [...selected, ...DEFAULT_MENU.tabs.filter(key => !selected.includes(key))];
    tabRows.innerHTML = keys.map((key, index) => {
      const label = tabs.find(tab => tab.key === key)!.label;
      const checked = index < selected.length;
      return `<div class="menu-tab-row">
        <label><input type="checkbox" data-menu-tab="${key}" ${checked ? "checked" : ""} ${checked && selected.length === 1 ? "disabled" : ""}>${label}</label>
        <button class="minor-button" type="button" data-menu-step="-1" data-key="${key}" aria-label="Naikkan ${label}" ${!checked || index === 0 ? "disabled" : ""}>↑</button>
        <button class="minor-button" type="button" data-menu-step="1" data-key="${key}" aria-label="Turunkan ${label}" ${!checked || index === selected.length - 1 ? "disabled" : ""}>↓</button>
      </div>`;
    }).join("");
    if (focus) {
      const fallback = tabRows.querySelector<HTMLElement>(`[data-menu-tab=${focus}]:enabled, input:enabled`);
      const moved = step && tabRows.querySelector<HTMLElement>(`[data-key=${focus}][data-menu-step="${step}"]:enabled`);
      (moved || tabRows.querySelector<HTMLElement>(`[data-menu-tab=${focus}]:enabled`) || fallback)?.focus();
    }
  }
  function reset(menu: NonNullable<Settings["menu"]>) {
    selected = [...menu.tabs];
    hover.forEach(input => { input.checked = menu.hover.includes(input.dataset.menuHover as HoverItem); });
    renderTabs();
  }
  tabRows.addEventListener("change", event => {
    const input = event.target as HTMLInputElement;
    const key = input.dataset.menuTab as MenuTab;
    if (input.checked) selected.push(key);
    else if (selected.length > 1) selected = selected.filter(tab => tab !== key);
    renderTabs(key);
  });
  section.addEventListener("click", event => {
    const button = (event.target as Element).closest<HTMLButtonElement>("button");
    if (!button) return;
    if (button.hasAttribute("data-menu-reset")) { reset(DEFAULT_MENU); return; }
    if (!button.dataset.menuStep) return;
    const key = button.dataset.key as MenuTab;
    const step = Number(button.dataset.menuStep);
    const index = selected.indexOf(key);
    const target = index + step;
    [selected[target], selected[index]] = [selected[index], selected[target]];
    renderTabs(key, step);
  });
  reset(islandMenu(initial));
  return () => ({ version: DEFAULT_MENU.version, tabs: [...selected], hover: hover.filter(input => input.checked).map(input => input.dataset.menuHover as HoverItem) });
}
