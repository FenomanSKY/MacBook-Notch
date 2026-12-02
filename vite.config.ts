// [Diubah oleh Gemini - 2026-12-01] Target ES2022 + flag __GI_TAURI_BUILD__ untuk buang fixture mock di produksi & pemecahan chunk muat malas v16.
import { defineConfig } from "vite";
import preset from "./edition.json";

const env = (globalThis as { process?: { env?: Record<string, string | undefined> } }).process?.env;
const isTauriBuild = Boolean(env?.TAURI_ENV_PLATFORM);
const edition = env?.VITE_EDITION ?? preset.edition;
if (edition !== "drop-panels" && edition !== "macbook-notch") {
  throw new Error("VITE_EDITION must be drop-panels or macbook-notch");
}

export default defineConfig({
  clearScreen: false,
  define: {
    __GI_TAURI_BUILD__: JSON.stringify(isTauriBuild),
    __GI_DEFAULT_LAYOUT__: JSON.stringify(edition === "macbook-notch" ? "macbook-notch" : "bowl"),
  },
  build: { target: "es2022", rollupOptions: { input: ["index.html", "yt-mini.html", "note-overlay.html", "voice-pill.html"] } },
  server: {
    host: "127.0.0.1",
    port: 1420,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**", "**/qa/**", "**/docs/shots/**", "**/[Ss]ecrets", "**/[Ss]ecrets/**"] },
    fs: { deny: [".env", ".env.*", "*.{crt,pem}", "**/.git/**", "**/[Ss]ecrets/**"] },
  },
});
