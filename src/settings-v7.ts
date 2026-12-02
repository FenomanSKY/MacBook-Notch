// [Diubah oleh Gemini - 2026-12-01] Re-ekspor defaultGuard dari guard-meta agar settings-v7 hanya dimuat bersama Pengaturan.
import { t, th } from "./i18n";
import type { Settings } from "./contract";
import { icon } from "./icons";
export { defaultGuard, type GuardOptions } from "./guard-meta";
import type { GuardOptions } from "./guard-meta";

export function extendSettings(form: HTMLFormElement, options: GuardOptions, musicMode: Settings["media"]["musicMode"]): void {
  const guardFields = [
    ["guardEnabled", t("show_streak"), options.enabled],
    ["guardTime", t("screen_time"), options.screenTime],
    ["guardAlerts", t("alert_cards"), options.alerts],
    ["guardNudge", t("pending_change_reminders"), options.nudgeWhilePending],
  ] as const;
  form.querySelector("[data-tab=media]")!.insertAdjacentHTML("afterend",
    `<button type="button" data-tab="guard" aria-controls="settings-guard">${icon("spark", 15)}<span>${th("streak_blocking")}</span></button>`);
  form.querySelector("[data-section=media]")!.insertAdjacentHTML("afterbegin",
    `<label class="setting-row"><strong>${th("music_mode")}</strong><select name="musicMode"><option value="auto">${th("auto")}</option><option value="off">${th("off")}</option></select></label>`);
  (form.elements.namedItem("musicMode") as HTMLSelectElement).value = musicMode ?? "auto";
  form.querySelector("[data-section=media]")!.insertAdjacentHTML("afterend",
    `<section class="settings-section" id="settings-guard" data-section="guard" aria-label="${th("streak_blocking")}" hidden>
    <div class="guard-settings-grid"><div class="guard-settings-options">
      ${guardFields.map(([key, label, checked]) => `<label class="setting-row"><strong>${label}</strong><input type="checkbox" name="${key}" ${checked ? "checked" : ""}></label>`).join("")}
      <fieldset class="guard-kinds"><legend>${th("quotes")}</legend>
        <label><input name="guardAyat" type="checkbox" ${options.quoteKinds.includes("ayat") ? "checked" : ""}> ${th("verse")}</label>
        <label><input name="guardTokoh" type="checkbox" ${options.quoteKinds.includes("tokoh") ? "checked" : ""}> ${th("people")}</label>
      </fieldset></div>
      <section data-blocker-settings aria-label="${th("blocker")}"></section>
    </div></section>`);
}

export function withV7Settings(settings: Settings, form: HTMLFormElement): Settings {
  const input = (key: string) => form.elements.namedItem(key) as HTMLInputElement;
  return { ...settings, media: { ...settings.media, musicMode: input("musicMode").value === "off" ? "off" : "auto" }, guard: {
    enabled: input("guardEnabled").checked, screenTime: input("guardTime").checked, alerts: input("guardAlerts").checked,
    nudgeWhilePending: input("guardNudge").checked, quoteKinds: (["ayat", "tokoh"] as const)
      .filter(kind => input(kind === "ayat" ? "guardAyat" : "guardTokoh").checked),
  } };
}
