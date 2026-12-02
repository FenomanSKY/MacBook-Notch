import { t, th, currentLanguage, normalizeLanguage, type Language } from "./i18n";
import { changeModel, languageLabel, loadMicrophones, queryVoice, testMicrophone, voiceError, voicePreferences, watchVoice, type VoicePreferences, type VoiceStatus } from "./voice";
import type { Settings } from "./contract";

const option = (value: string, label: string, current: string) =>
  '<option value="' + value + '"' + (value === current ? " selected" : "") + ">" + label + "</option>";

export function voiceSettings(settings: Settings): string {
  const v = voicePreferences(settings);
  return SECTION(v);
}

function SECTION(v: VoicePreferences): string {
  return [
    '<section class="settings-section voice-settings" id="settings-voice" data-section="voice" aria-label="' + th("voice_typing") + '" hidden>',
    '<label class="voice-setting"><span>' + th("voice_typing") + '</span><input type="checkbox" role="switch" name="voiceEnabled"' + (v.enabled ? " checked" : "") + '></label>',
    '<p class="voice-privacy">' + th("voice_privacy") + '</p>',
    '<label class="voice-setting"><span>' + th("voice_language") + '</span><select name="voiceLanguage">'
      + option("", th("voice_follow_ui"), v.language ?? "") + option("en", th("voice_english"), v.language ?? "") + option("id", th("voice_indonesian"), v.language ?? "") + '</select></label>',
    '<label class="voice-setting"><span>' + th("voice_mode") + '</span><select name="voiceMode">'
      + option("toggle", th("voice_toggle_mode"), v.mode) + option("hold", th("voice_hold_mode"), v.mode) + '</select></label>',
    '<div class="voice-setting"><span id="voice-hotkey-label">' + th("voice_hotkey") + '</span><div class="voice-hotkey-control">'
      + '<input type="text" name="voiceHotkey" aria-labelledby="voice-hotkey-label" spellcheck="false" autocomplete="off" placeholder="Ctrl+Alt+D">'
      + '<button type="button" class="minor-button" data-voice-record aria-describedby="voice-hotkey-label" aria-pressed="false">' + th("voice_record") + '</button></div></div>',
    '<label class="voice-setting"><span>' + th("voice_microphone") + '</span><select name="voiceMicrophone"><option value="">' + th("voice_default_mic") + '</option></select></label>',
    '<div class="voice-setting"><meter value="0" min="0" max="1" aria-label="' + th("voice_level") + '"></meter><button type="button" class="minor-button" data-voice-meter>' + th("voice_test_mic") + '</button></div>',
    '<div class="voice-setting"><span data-voice-model-info>' + th("voice_model") + '</span><button type="button" class="minor-button" data-voice-model>' + th("voice_download") + '</button></div>',
    '<progress data-voice-download max="100" value="0" aria-label="' + th("voice_model") + '" hidden></progress>',
    '<label class="voice-setting"><span>' + th("voice_unload") + '<small>' + th("voice_unload_range") + '</small></span><input type="number" name="voiceUnload" min="1" max="60" required value="' + v.unloadMinutes + '"></label>',
    '<p class="voice-issue" data-voice-issue role="status" hidden></p></section>',
  ].join("");
}

const namedKeys = ["Space", "Delete", "Insert", "Home", "End", "PageUp", "PageDown",
  "ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Enter"];

function normalizeHotkey(value: string): string | null {
  const parts = value.split("+").map(part => part.trim().toUpperCase());
  const last = parts.pop() ?? "";
  const modifiers = ["Ctrl", "Alt", "Shift"].filter(modifier => parts.includes(modifier.toUpperCase()));
  if (!modifiers.length || modifiers.length !== parts.length) return null;
  const key = namedKeys.find(name => name.toUpperCase() === last)
    ?? (/^(?:[A-Z0-9]|F(?:[1-9]|1[013-9]|2[0-4]))$/.test(last) ? last : null);
  if (!key) return null;
  if (modifiers.includes("Alt") && ((modifiers.includes("Ctrl") && key === "Delete")
    || (modifiers.length === 1 && ["Space", "F4", "Enter"].includes(key)))) return null;
  return [...modifiers, key].join("+");
}

export function recordedHotkey(event: Pick<KeyboardEvent, "code" | "ctrlKey" | "altKey" | "shiftKey" | "metaKey">): string | null {
  const { code, ctrlKey, altKey, shiftKey, metaKey } = event;
  if (metaKey) return null;
  const key = /^(Key[A-Z]|Digit[0-9])$/.test(code) ? code.slice(code.startsWith("Key") ? 3 : 5) : code;
  return normalizeHotkey([ctrlKey ? "Ctrl" : "", altKey ? "Alt" : "", shiftKey ? "Shift" : "", key].filter(Boolean).join("+"));
}

export function bindVoiceSettings(form: HTMLFormElement, initial: VoicePreferences) {
  const section = form.querySelector<HTMLElement>("[data-section=voice]")!;
  const field = <T extends HTMLInputElement | HTMLSelectElement>(name: string) => form.elements.namedItem(name) as T;
  const language = field<HTMLSelectElement>("voiceLanguage");
  const microphone = field<HTMLSelectElement>("voiceMicrophone");
  const hotkey = field<HTMLInputElement>("voiceHotkey");
  const record = section.querySelector<HTMLButtonElement>("[data-voice-record]")!;
  const micTest = section.querySelector<HTMLButtonElement>("[data-voice-meter]")!;
  const model = section.querySelector<HTMLButtonElement>("[data-voice-model]")!;
  const progress = section.querySelector<HTMLProgressElement>("progress")!;
  const meter = section.querySelector<HTMLMeterElement>("meter")!;
  const info = section.querySelector<HTMLElement>("[data-voice-model-info]")!;
  const notice = section.querySelector<HTMLElement>("[data-voice-issue]")!;
  const selected = (): Language => language.value ? normalizeLanguage(language.value) : currentLanguage();
  let state: VoiceStatus | undefined;
  let recording = false;
  let busy = false;
  let request = 0;
  hotkey.value = initial.hotkey;

  function problem(message: string) {
    notice.textContent = message;
    notice.hidden = !message;
  }

  function draw() {
    record.setAttribute("aria-pressed", String(recording));
    record.setAttribute("aria-label", t(recording ? "voice_press_combination" : "voice_record"));
    const current = state?.language === selected();
    const ready = current && state?.modelReady;
    const downloading = state?.downloadLanguage;
    const percent = current && state ? Math.round(state.downloadedBytes * 100 / state.modelBytes) : 0;
    const description = ready ? t("voice_ready") : t("voice_model_missing");
    const size = current && state ? t("voice_size", { size: Math.round(state.modelBytes / 1_000_000) }) : "";
    info.textContent = downloading
      ? t("voice_download_progress", { language: languageLabel(downloading), percent })
      : [t("voice_model"), description, size].filter(Boolean).join(" · ");
    model.textContent = t(ready ? "voice_remove_model" : "voice_download");
    model.disabled = busy || !!downloading || !!state?.active || !!state?.testing;
    progress.value = percent;
    progress.hidden = !downloading;
    micTest.textContent = t(state?.testing ? "voice_stop_test" : "voice_test_mic");
    micTest.disabled = !!state?.active || !!downloading;
    meter.value = state?.testing ? state.level : 0;
    if (state?.error && !recording) problem(voiceError(state.error));
  }

  function loadStatus() {
    const id = ++request;
    void queryVoice(selected()).then(next => { if (id === request) { state = next; draw(); } }, error => problem(voiceError(error)));
  }

  language.addEventListener("change", () => { problem(""); loadStatus(); });
  hotkey.addEventListener("input", () => problem(""));
  record.addEventListener("click", () => {
    recording = !recording;
    if (recording) record.focus({ preventScroll: true });
    problem(recording ? t("voice_press_combination") : "");
    draw();
  });
  record.addEventListener("blur", () => { if (recording) { recording = false; problem(""); draw(); } });
  record.addEventListener("keydown", event => {
    if (!recording) return;
    event.preventDefault();
    event.stopPropagation();
    if (event.code === "Escape") { recording = false; problem(""); }
    else if (!/^(?:Shift|Control|Alt|Meta)(?:Left|Right)$/.test(event.code)) {
      const next = recordedHotkey(event);
      if (!next) problem(t("voice_error_hotkey_invalid"));
      else { hotkey.value = next; recording = false; problem(""); }
    }
    draw();
  });
  micTest.addEventListener("click", () => {
    problem("");
    void testMicrophone(microphone.value || null, !!state?.testing).catch(error => problem(voiceError(error)));
  });
  model.addEventListener("click", async () => {
    const chosen = selected();
    const remove = state?.language === chosen && !!state.modelReady;
    busy = true;
    problem("");
    draw();
    try { await changeModel(chosen, remove); }
    catch (error) { problem(voiceError(error)); }
    finally { busy = false; loadStatus(); }
  });
  draw();
  let started = false;
  function show() {
    if (started) return;
    started = true;
    loadStatus();
    void loadMicrophones().then(devices => {
      for (const { id, name } of devices) microphone.add(new Option(name, id));
      if (initial.microphone && !devices.some(device => device.id === initial.microphone)) {
        microphone.add(new Option(t("voice_error_microphone"), initial.microphone));
      }
      if (initial.microphone) microphone.value = initial.microphone;
    }, error => problem(voiceError(error)));
    void watchVoice(next => {
      if (next.language === selected()) state = next;
      else if (state) state = { ...state, active: next.active, downloadLanguage: next.downloadLanguage, downloadedBytes: next.downloadedBytes, testing: next.testing, level: next.level };
      draw();
    }).then(unsubscribe => {
      const observer = new MutationObserver(() => {
        if (form.isConnected) return;
        observer.disconnect();
        unsubscribe();
        if (state?.testing) void testMicrophone(null, true).catch(console.error);
      });
      observer.observe(document.body, { childList: true, subtree: true });
      if (!form.isConnected) { observer.disconnect(); unsubscribe(); }
    }).catch(error => problem(voiceError(error)));
  }
  if (initial.microphone) microphone.add(new Option(t("voice_error_microphone"), initial.microphone, true, true));
  return {
    show,
    hide() { if (state?.testing) void testMicrophone(null, true).catch(console.error); },
    read(): VoicePreferences | null {
      const shortcut = normalizeHotkey(hotkey.value);
      if (!shortcut) return null;
      hotkey.value = shortcut;
      return {
        enabled: field<HTMLInputElement>("voiceEnabled").checked,
        language: language.value ? selected() : null,
        mode: field("voiceMode").value === "hold" ? "hold" : "toggle",
        hotkey: shortcut, microphone: microphone.value || null,
        unloadMinutes: field<HTMLInputElement>("voiceUnload").valueAsNumber,
      };
    },
    hotkeyError(error: unknown) {
      if (error !== "hotkeyBusy" && error !== "hotkeyInvalid") return false;
      problem(voiceError(error));
      hotkey.focus();
      return true;
    },
  };
}
