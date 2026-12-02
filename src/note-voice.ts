import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { t, th } from "./i18n";
import { icon } from "./icons";
import { voiceError } from "./voice";

export function noteVoiceButton(): string {
  return '<button type="button" class="icon-button note-voice" data-note-voice aria-pressed="false" aria-label="'
    + th("voice_start_note") + '" title="' + th("voice_start_note") + '">' + icon("microphone", 15) + "</button>";
}

export const noteVoicePreview = '<p class="note-voice-preview" data-note-voice-preview role="status" hidden></p>';

interface NoteEvent {
  token: string;
  partial: string;
  text: string;
  done: boolean;
  error: string | null;
}

export function bindNoteVoice(root: HTMLElement, fieldFor: (button: HTMLButtonElement) => HTMLTextAreaElement | null) {
  let recording: { token: string; button: HTMLButtonElement; field: HTMLTextAreaElement; start: number; end: number; value: string } | undefined;
  let release: (() => void) | undefined;
  let observer: MutationObserver | undefined;
  let pageListener: AbortController | undefined;
  const native = isTauri();
  const control = (token: string, action: "start" | "stop" | "cancel") =>
    native ? invoke("voice_note", { token, action }) : Promise.resolve();

  function paint(button: HTMLButtonElement, label: "voice_start_note" | "voice_stop_note", active: boolean) {
    button.setAttribute("aria-label", button.title = t(label));
    button.setAttribute("aria-pressed", String(active));
  }

  function preview(button: HTMLButtonElement, value: string) {
    const target = button.closest("[data-note-editor], #overlay")?.querySelector<HTMLElement>("[data-note-voice-preview]");
    if (target && target.textContent !== value) { target.textContent = value; target.hidden = !value; }
  }

  function finish(message = "") {
    const active = recording;
    recording = undefined;
    observer?.disconnect();
    pageListener?.abort();
    release?.();
    release = undefined;
    if (!active) return;
    paint(active.button, "voice_start_note", false);
    preview(active.button, message);
  }

  function update(event: NoteEvent) {
    const active = recording;
    if (!active || active.token !== event.token) return;
    const { field, button } = active;
    if (event.error) { finish(voiceError(event.error)); return; }
    if (event.text && field.isConnected) {
      if (field.value !== active.value) {
        active.start = field.selectionStart;
        active.end = field.selectionEnd;
      }
      const prefix = field.value.slice(0, active.start);
      const suffix = field.value.slice(active.end);
      let text = event.text;
      if (/\s$/u.test(prefix) || !prefix) text = text.replace(/^ +/u, "");
      else if (/^[\p{L}\p{N}]/u.test(text)) text = " " + text;
      if (/[\p{L}\p{N}.!?]$/u.test(text) && /^[\p{L}\p{N}]/u.test(suffix)) text += " ";
      field.setRangeText(text, active.start, active.end, "end");
      const inserted = active.start + text.length;
      // Keep the live insertion point ahead of subsequent dictated segments.
      active.start = active.end = suffix && text.endsWith(" ") ? inserted - 1 : inserted;
      active.value = field.value;
      field.dispatchEvent(new Event("input", { bubbles: true }));
    }
    if (event.done) finish();
    else preview(button, event.partial || t("voice_speak"));
  }

  root.addEventListener("click", async event => {
    const button = (event.target as Element).closest<HTMLButtonElement>("[data-note-voice]");
    if (!button) return;
    if (recording) {
      const { token } = recording;
      try {
        await control(token, "stop");
        if (!native) update({ token, partial: "", text: t("voice_sample_final"), done: true, error: null });
      } catch (error) { finish(voiceError(error)); }
      return;
    }
    const field = fieldFor(button);
    if (!field || field.disabled) return;
    const token = crypto.getRandomValues(new Uint32Array(4)).join("-");
    recording = { token, button, field, start: field.selectionStart, end: field.selectionEnd, value: field.value };
    paint(button, "voice_stop_note", true);
    preview(button, t("voice_speak"));
    observer = new MutationObserver(() => {
      if (field.isConnected && button.isConnected && !button.closest("[data-collapsed]")) return;
      if (recording?.token !== token) return;
      finish();
      void control(token, "cancel").catch(console.error);
    });
    observer.observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ["data-collapsed"] });
    pageListener = new AbortController();
    window.addEventListener("pagehide", () => void control(token, "cancel").catch(console.error),
      { signal: pageListener.signal, once: true });
    try {
      if (native) {
        const unsubscribe = await listen<NoteEvent>("voice://note", ({ payload }) => update(payload));
        if (recording?.token !== token) { unsubscribe(); return; }
        release = unsubscribe;
      }
      await control(token, "start");
      if (recording?.token !== token) void control(token, "cancel").catch(console.error);
      else if (!native) update({ token, partial: t("voice_sample_partial"), text: "", done: false, error: null });
    } catch (error) { if (recording?.token === token) finish(voiceError(error)); }
  });


  return () => root.querySelectorAll<HTMLButtonElement>("[data-note-voice]").forEach(button => {
    paint(button, recording?.button === button ? "voice_stop_note" : "voice_start_note", recording?.button === button);
  });
}
