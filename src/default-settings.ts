// [Diubah oleh Gemini - 2026-12-01] Pisahkan defaultSettings agar produksi Tauri tidak memuat mock.ts (36 KB) saat startup.
import { normalizeLanguage } from "./i18n";
import { defaultLayoutMode } from "./appearance";
import type { Settings } from "./contract";
import { preferences } from "./preferences";

export function defaultSettings(): Settings {
  return {
    ...preferences({}),
    tokens: {
      enabled: true, claudeDir: null, codexDirs: [],
      pricing: {
        "claude-opus-5-5": { input: 4, output: 20, cacheRead: 0.2, cacheWrite: 8 },
        "default-claude": { input: 4, output: 20, cacheRead: 0.2, cacheWrite: 8 },
        "default-codex": { input: 1.25, output: 10, cacheRead: 0.125, cacheWrite: 0 },
      },
    },
    weather: { mode: "auto", lat: null, lon: null, city: null, units: "metric" },
    appearance: {
      language: normalizeLanguage(
        new URLSearchParams(globalThis.location?.search).get("lang")
        ?? (globalThis as { __GI_QA_LANGUAGE__?: string }).__GI_QA_LANGUAGE__,
      ),
      palette: "solid", bowlStyle: "liquid-glass", bowlDensity: "clean", acrylic: false, theme: "auto", idleStyle: "glowline",
      layoutMode: defaultLayoutMode, notchStyle: "apple-notch", notchIdleIndicator: "clock",
      glowColor: null, scale: 1, showSeconds: false, surface: "glass", surfaceOpacity: .85,
    },
    behavior: { autostart: false, hideOnFullscreen: true, expandOnHover: true, openMode: "both" },
    media: { specialSkins: true, showGenericAudio: true, beatGlow: true, lyrics: true },
    clipboard: { enabled: true, maxItems: 50 },
  };
}
