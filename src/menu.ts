import { DEFAULT_MENU, type Settings } from "./contract";

export function islandMenu(menu: Settings["menu"]): NonNullable<Settings["menu"]> {
  if (!menu) return DEFAULT_MENU;
  const known = <T extends string>(values: T[], keys: T[]) => [...new Set(values.filter(key => keys.includes(key)))];
  const tabs = known(menu.tabs, DEFAULT_MENU.tabs);
  return { tabs: tabs.length ? tabs : ["device"], hover: known(menu.hover, DEFAULT_MENU.hover) };
}
