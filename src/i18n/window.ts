// [Diubah oleh Gemini - 2026-12-01] Muat malas katalog bahasa sebelum mengecat jendela sekunder.
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { ensureLanguage, setLanguage } from "./index";

export function localizeWindow(paint: () => void): void {
  let seq = 0;
  const apply = (value: unknown) => {
    const token = ++seq;
    void ensureLanguage(value).then(lang => {
      if (token !== seq) return;
      setLanguage(lang);
      paint();
    });
  };
  const mockLanguage = new URLSearchParams(location.search).get("lang")
    ?? (globalThis as { __GI_QA_LANGUAGE__?: string }).__GI_QA_LANGUAGE__;
  apply(mockLanguage);
  if (!isTauri()) {
    if ((globalThis as { __GI_QA_LANGUAGE__?: string }).__GI_QA_LANGUAGE__) {
      window.addEventListener("glass-island:mock-language", event => apply((event as CustomEvent).detail));
    }
    return;
  }
  let revision = 0;
  void listen<string>("language://changed", ({ payload }) => { revision++; apply(payload); })
    .then(async () => {
      const before = revision;
      const value = await invoke<string>("get_language");
      if (before === revision) apply(value);
    }).catch(error => console.error(error));
}
