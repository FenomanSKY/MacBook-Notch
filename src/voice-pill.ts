import { invoke, isTauri } from "@tauri-apps/api/core";
import { localizeWindow } from "./i18n/window";
import { t } from "./i18n";
import { icon } from "./icons";
import { voiceError, watchVoice, type VoiceStatus } from "./voice";
import "./tokens.css";
import "./voice.css";

const root = document.querySelector<HTMLElement>("#voice-pill")!;
root.innerHTML = '<header>' + icon("microphone", 18) + '<strong></strong><span lang=""></span>'
  + '<meter min="0" max="1" value="0"></meter></header>'
  + '<p data-voice-transcript><span data-voice-committed></span><em data-voice-draft></em></p>'
  + '<footer><p role="status"></p><button type="button" data-copy hidden></button>'
  + '<button type="button" data-dismiss hidden>' + icon("remove", 15) + "</button></footer>";

const heading = root.querySelector("strong")!;
const language = root.querySelector("header span")!;
const meter = root.querySelector("meter")!;
const transcript = root.querySelector<HTMLElement>("[data-voice-transcript]")!;
const committed = transcript.querySelector<HTMLElement>("[data-voice-committed]")!;
const draft = transcript.querySelector<HTMLElement>("[data-voice-draft]")!;
const notice = root.querySelector<HTMLElement>("[role=status]")!;
const copy = root.querySelector<HTMLButtonElement>("[data-copy]")!;
const close = root.querySelector<HTMLButtonElement>("[data-dismiss]")!;
let status: VoiceStatus | undefined;
let localError: unknown;

function paint() {
  root.dataset.theme = status?.theme ?? "auto";
  root.toggleAttribute("data-listening", !!status?.active);
  heading.textContent = t(status?.active ? "voice_listening" : status?.held ? "voice_held" : "voice_typing");
  language.textContent = status?.language.toUpperCase() ?? "";
  meter.setAttribute("aria-label", t("voice_level"));
  meter.value = status?.level ?? 0;
  meter.hidden = !status?.active;
  const pending = status?.held ? "" : status?.partial ?? "";
  const sent = status?.held || status?.committed || (!pending && status?.active ? t("voice_speak") : "");
  if (committed.textContent !== sent || draft.textContent !== pending) {
    committed.textContent = sent;
    draft.textContent = pending;
    if (status?.active && !status.held) transcript.scrollTop = transcript.scrollHeight;
  }
  notice.textContent = localError || status?.error ? voiceError(localError || status?.error) : "";
  copy.textContent = t("voice_copy");
  copy.hidden = !status?.held;
  close.setAttribute("aria-label", close.title = t("voice_dismiss"));
  close.hidden = !status?.error && !status?.held;
}

async function act(shouldCopy: boolean) {
  if (!isTauri()) { root.hidden = true; return; }
  try { await invoke("voice_copy", { copy: shouldCopy }); }
  catch (error) { localError = error; paint(); }
}
copy.onclick = () => void act(true);
close.onclick = () => void act(false);
localizeWindow(paint);
void watchVoice(value => { status = value; localError = undefined; paint(); }).catch(error => { localError = error; paint(); });
