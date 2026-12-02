import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Settings } from "./contract";
import { currentLanguage, t, type Language, type MessageKey } from "./i18n";
import { icon } from "./icons";

export interface VoicePreferences {
  enabled: boolean;
  language: Language | null;
  hotkey: string;
  mode: "toggle" | "hold";
  microphone: string | null;
  unloadMinutes: number;
}

export const voicePreferences = (settings?: Settings): VoicePreferences => settings?.voice ?? {
  enabled: false, language: null, hotkey: "Ctrl+Alt+D", mode: "toggle", microphone: null, unloadMinutes: 5,
};

export interface VoiceStatus {
  language: Language;
  modelReady: boolean;
  modelBytes: number;
  downloadLanguage: Language | null;
  downloadedBytes: number;
  active: boolean;
  testing: boolean;
  loaded: boolean;
  hotkeyRegistered: boolean;
  level: number;
  theme: "light" | "dark" | "auto";
  partial: string;
  committed: string;
  held: string;
  error: string | null;
}

const errorLabels: Record<string, MessageKey> = {
  disabled: "voice_error_disabled", hotkeyInvalid: "voice_error_hotkey_invalid", hotkeyBusy: "voice_error_hotkey_busy",
  modelMissing: "voice_error_model_missing", integrity: "voice_error_integrity", download: "voice_error_download",
  storage: "voice_error_storage", runtime: "voice_error_runtime", microphone: "voice_error_microphone",
  busy: "voice_error_busy", focusChanged: "voice_error_focus", admin: "voice_error_admin",
  inputBlocked: "voice_error_input", clipboard: "voice_error_clipboard",
};
export const voiceError = (error: unknown) => t(errorLabels[String(error)] ?? "voice_error_runtime");
export const languageLabel = (language: Language) => t(language === "id" ? "voice_indonesian" : "voice_english");

const demo = () => new URLSearchParams(location.search).get("voice");
const mockModels = new Set<Language>();
let mockTimer = 0;
let status: VoiceStatus | undefined;
const listeners = new Set<(value: VoiceStatus) => void>();

export function mockVoice(language: Language, settings?: Settings): VoiceStatus {
  const sample = demo();
  return {
    language, modelReady: mockModels.has(language) || ["ready", "listening", "held"].includes(sample ?? ""),
    modelBytes: language === "id" ? 70908694 : 72654782,
    active: sample === "listening", testing: false, loaded: false, hotkeyRegistered: voicePreferences(settings).enabled,
    downloadLanguage: null, downloadedBytes: 0, level: sample === "listening" ? .54 : 0,
    theme: settings?.appearance.theme ?? (new URLSearchParams(location.search).get("theme") === "light" ? "light" : "dark"),
    partial: sample === "listening" ? t("voice_sample_partial") : "",
    committed: "",
    held: sample === "held" ? t("voice_sample_final") : "", error: sample === "held" ? "focusChanged" : null,
  };
}

function publish(value: VoiceStatus): void {
  status = value;
  for (const listener of listeners) listener(value);
}

export const latestVoice = () => status;

export async function watchVoice(listener: (value: VoiceStatus) => void): Promise<() => void> {
  if (!isTauri()) {
    listeners.add(listener);
    listener(status ?? mockVoice(currentLanguage()));
    return () => { listeners.delete(listener); };
  }
  let received = false;
  const unlisten = await listen<VoiceStatus>("voice://state", ({ payload }) => { received = true; listener(payload); });
  try {
    const initial = await invoke<VoiceStatus>("voice_status");
    if (!received) listener(initial);
    return unlisten;
  } catch (error) {
    unlisten();
    throw error;
  }
}

export function watchMainVoice(listener: () => void): void {
  void watchVoice(value => { status = value; listener(); }).catch(console.error);
}

export function syncMockVoice(settings: Settings) {
  if (isTauri()) return;
  const voice = voicePreferences(settings);
  publish(mockVoice(voice.language ?? currentLanguage(), settings));
}

export async function queryVoice(language: Language): Promise<VoiceStatus> {
  return isTauri() ? invoke("voice_status", { language }) : mockVoice(language);
}

export async function changeModel(language: Language, remove: boolean): Promise<void> {
  if (isTauri()) return invoke("voice_model", { language, remove });
  if (remove) mockModels.delete(language);
  else mockModels.add(language);
  publish(mockVoice(language));
}

export async function testMicrophone(microphone: string | null, stop: boolean): Promise<void> {
  if (isTauri()) return invoke("voice_meter", { microphone, stop });
  const state = mockVoice(currentLanguage());
  clearTimeout(mockTimer);
  publish({ ...state, testing: !stop, level: stop ? 0 : .48 });
  if (!stop) mockTimer = window.setTimeout(() => publish(state), 5000);
}

export function loadMicrophones(): Promise<{ id: string; name: string }[]> {
  return isTauri() ? invoke("voice_devices") : Promise.resolve([]);
}

export function homeVoice(settings: Settings): string {
  const voice = voicePreferences(settings);
  const state = status ?? mockVoice(voice.language ?? currentLanguage(), settings);
  const key = !voice.enabled ? "voice_off" : state.active ? "voice_listening" : !state.modelReady ? "voice_model_missing"
    : state.error === "hotkeyBusy" ? "voice_unregister" : "voice_ready";
  return key;
}

export function paintHomeVoice(slot: Element, settings: Settings): void {
  const voice = voicePreferences(settings);
  const button = slot.querySelector<HTMLButtonElement>("[data-voice-toggle]");
  if (!button) return;
  button.setAttribute("aria-checked", String(voice.enabled));
  const key = homeVoice(settings);
  button.dataset.voiceStatus = key;
  for (const [selector, text] of [["[data-voice-title]", t("voice_typing")], ["small", t(key as MessageKey)], ["kbd", voice.hotkey]]) {
    const field = button.querySelector(selector)!;
    if (field.textContent !== text) field.textContent = text;
  }
}

export const homeVoiceMarkup = () => '<button class="voice-shortcut" type="button" data-voice-toggle role="switch">'
  + icon("microphone", 17) + '<span><strong data-voice-title></strong><small></small></span><kbd></kbd></button>';
