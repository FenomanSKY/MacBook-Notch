import { t, type MessageKey } from "./index";

// Keep keys in sync with the accepted IDs in focus-sound-prefs.ts.
export function ambienceLabel(id: string): string {
  return t("ambience_" + id as MessageKey);
}
