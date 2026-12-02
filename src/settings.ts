import { t, th } from "./i18n";
import { bindVoiceSettings, voiceSettings } from "./voice-settings";
import { voicePreferences, type VoicePreferences } from "./voice";
import { bindLauncher } from "./launcher";
import { bindMenu, menuSection } from "./settings-menu";
import { pageOf, pager } from "./paging";
import { hexGlow, neutralGlow, normalizeBowlDensity, normalizeBowlStyle, normalizeLayoutMode, normalizeNotchIdleIndicator, normalizeNotchStyle, type SurfaceAppearance } from "./appearance";
import type { AppEntry, NotifyAccess, Price, Settings } from "./contract";
import { escape } from "./format";
import { icon } from "./icons";
import { appKey, preferences } from "./preferences";

const priceKeys = [
  { key: "input", get label() { return t("input"); } }, { key: "output", get label() { return t("output"); } },
  { key: "cacheRead", get label() { return t("cache_read"); } }, { key: "cacheWrite", get label() { return t("cache_write"); } },
] as const;
const presets = [
  ["ice_white", neutralGlow], ["green", "#1DB954"], ["pink", "#FF5078"],
  ["purple", "#8D9DFF"], ["amber", "#FFC06C"],
] as const;
const emptyPrice: Price = { input: 0, output: 0, cacheRead: 0, cacheWrite: 0 };

function toggle(name: string, label: string, description: string, checked: boolean): string {
  return `<label class="setting-row">
    <span><strong>${label}</strong>${description ? `<small>${description}</small>` : ""}</span>
    <input type="checkbox" role="switch" name="${name}" ${checked ? "checked" : ""}>
  </label>`;
}

function select(name: string, label: string, value: string, options: [string, string][]): string {
  return `<label class="setting-row"><strong>${label}</strong><select name="${name}">
    ${options.map(([key, caption]) => `<option value="${key}" ${key === value ? "selected" : ""}>${caption}</option>`).join("")}
  </select></label>`;
}

function priceRow(name: string, price: Price): string {
  return `<tr><td><input aria-label="${th("model_name")}" name="model" maxlength="120" value="${escape(name)}" required></td>
    ${priceKeys.map(({ key, label }) => `<td><input type="number" aria-label="${th("price_per_million", { label })}" name="${key}" min="0" step="any" value="${price[key]}" required></td>`).join("")}
    <td><button class="icon-button" type="button" data-remove-price aria-label="${th("remove_model")}" title="${th("remove_model")}">${icon("remove", 13)}</button></td></tr>`;
}

function integer(name: string, label: string, value: number, min: number, max: number, unit = t("minute_unit")): string {
  return '<label class="setting-row"><strong>' + label + '</strong><span class="numeric-setting"><input name="' + name +
    '" type="number" min="' + min + '" max="' + max + '" required value="' + value + '">' +
    (unit ? '<span>' + unit + '</span>' : '') + '</span></label>';
}

// [Diubah oleh Gemini - 2026-11-29] Ekspor SettingsCategory untuk mendukung pembukaan langsung ke Settings -> Launcher.
export type SettingsCategory = "menu" | "appearance" | "behavior" | "media" | "weather" | "tokens" | "network" | "notifications" | "timer" | "reminders" | "shelf" | "notes" | "launcher" | "bloom" | "clipboard" | "voice";
type Category = SettingsCategory;
const categories: { key: Category; label: string; symbol: Parameters<typeof icon>[0] }[] = [
  { key: "behavior", get label() { return t("behavior"); }, symbol: "gear" },
  { key: "appearance", get label() { return t("appearance"); }, symbol: "eye" },
  { key: "menu", get label() { return t("menu"); }, symbol: "file" },
  { key: "launcher", get label() { return t("launcher"); }, symbol: "folder" },
  { key: "media", get label() { return t("media"); }, symbol: "music" },
  { key: "weather", get label() { return t("weather"); }, symbol: "partly" },
  { key: "tokens", get label() { return t("ai_tokens"); }, symbol: "spark" },
  { key: "network", get label() { return t("network"); }, symbol: "wifi" },
  { key: "notifications", get label() { return t("notifications"); }, symbol: "bell" },
  { key: "bloom", get label() { return t("bloom"); }, symbol: "spark" },
  { key: "timer", get label() { return t("focus_timer"); }, symbol: "timer" },
  { key: "reminders", get label() { return t("reminders"); }, symbol: "eye" },
  { key: "shelf", get label() { return t("files"); }, symbol: "inbox" },
  { key: "clipboard", get label() { return t("clipboard"); }, symbol: "clipboard" },
  { key: "notes", get label() { return t("notes"); }, symbol: "note" },
  { key: "voice", get label() { return t("voice_typing"); }, symbol: "microphone" },
];

function appColorRow(name: string, color: string): string {
  return `<div class="app-color-row">
    <input data-app-name aria-label="${th("app_name")}" maxlength="120" value="${escape(name)}" placeholder="${th("app_name")}">
    <input data-app-color type="color" aria-label="${th("app_color")}" value="${hexGlow(color) ?? neutralGlow}">
    <button type="button" class="icon-button" data-remove-app-color aria-label="${th("remove_app_color")}">${icon("remove", 14)}</button>
  </div>`;
}

export function renderSettings(settings: Settings): string {
  const { appearance, behavior, media, weather, tokens } = settings;
  const clipboard = settings.clipboard ?? { enabled: true, maxItems: 50 };
  const glow = hexGlow(appearance.glowColor);
  const { network, notifications, timer, reminders, shelf, notes, launcher } = preferences(settings);
  return `<form class="settings-panel" novalidate>
    <div class="settings-layout">
      <nav class="settings-nav" aria-label="${th("settings_sections")}">
        ${categories.map(({ key, label, symbol }, index) => `<button type="button" data-tab="${key}" aria-controls="settings-${key}" ${index ? "" : 'aria-current="true"'}>${icon(symbol, 17)} ${label}</button>`).join("")}
      </nav>
      <div class="settings-scroll">
        ${menuSection}
        <section class="settings-section" id="settings-appearance" data-section="appearance" aria-label="${th("appearance")}" hidden>
          <div class="appearance-grid">
            <div class="appearance-layout">
              ${select("layoutMode", t("layout_mode"), normalizeLayoutMode(appearance.layoutMode), [
                ["bowl", t("layout_bowl")],
                ["macbook-notch", t("layout_macbook_notch")],
              ])}
              ${select("bowlStyle", t("bowl_material"), normalizeBowlStyle(appearance.bowlStyle), [
                ["liquid-glass", t("material_liquid_glass")],
                ["apple-notch", t("material_apple_notch")],
                ["titanium", t("material_titanium")],
              ])}
              ${select("notchStyle", t("notch_material"), normalizeNotchStyle(appearance.notchStyle), [
                ["apple-notch", t("material_oled")],
                ["liquid-glass", t("material_liquid_glass")],
                ["titanium", t("material_titanium")],
              ])}
              ${select("bowlDensity", t("bowl_density"), normalizeBowlDensity(appearance.bowlDensity), [
                ["clean", t("density_clean")],
                ["dense", t("density_dense")],
              ])}
            </div>
            ${select("language", t("language"), appearance.language, [["en", t("language_english")], ["id", t("language_indonesian")]])}
            ${select("theme", t("theme"), appearance.theme, [["auto", t("system_default")], ["dark", t("dark")], ["light", t("light")]])}
            ${select("palette", t("palette"), appearance.palette ?? "solid", [["solid", t("solid")], ["mono", t("monochrome")], ["classic", t("classic")], ["glass", t("glass")]])}
            ${select("surface", t("widget_style"), appearance.surface, [["glass", t("glass")], ["clear", t("transparent")]])}
            ${select("notchIdleIndicator", t("notch_idle_indicator"), normalizeNotchIdleIndicator(appearance.notchIdleIndicator), [
              ["clock", t("notch_ind_clock")],
              ["clock-weather", t("notch_ind_clock_weather")],
              ["weather", t("notch_ind_weather")],
              ["system", t("notch_ind_system")],
              ["notifications", t("notch_ind_notifications")],
              ["none", t("notch_ind_none")],
            ])}
            ${select("idleStyle", t("idle_style"), appearance.idleStyle, [["glowline", t("glow_line")], ["droplet", t("pill")]])}
            ${select("position", t("widget_position"), appearance.position ?? "top-center", [
              ["top-left", t("top_left")], ["top-center", t("top_center")], ["top-right", t("top_right")],
              ["left-center", t("left_edge_vertical")], ["right-center", t("right_edge_vertical")],
              ["corner-top-left", t("top_left_corner")], ["corner-top-right", t("top_right_corner")],
              ["corner-bottom-left", t("bottom_left_corner")], ["corner-bottom-right", t("bottom_right_corner")],
            ])}
          </div>
          <label class="setting-row"><strong>${th("opacity")}</strong><span class="range-wrap"><input aria-label="${th("opacity")}" type="range" name="surfaceOpacity" min="0.1" max="1" step=".01" value="${appearance.surfaceOpacity}"><output data-percent="surfaceOpacity">${Math.round(appearance.surfaceOpacity * 100)}%</output></span></label>
          <label class="setting-row"><strong>${th("adapt_automatically")}</strong><input type="checkbox" role="switch" name="glowAuto" ${glow ? "" : "checked"}></label>
          <fieldset class="glow-options">
            <legend class="sr-only">${th("glow_color")}</legend>
            <div class="glow-presets">${presets.map(([label, color]) => `<button type="button" data-glow="${color.toUpperCase()}"
              style="--swatch:${color}" aria-label="${th(label)}" title="${th(label)}"></button>`).join("")}</div>
            <label class="glow-hex"><span class="sr-only">${th("hex_color")}</span><input name="glowColor" value="${(glow ?? neutralGlow).toUpperCase()}" pattern="#[0-9A-Fa-f]{6}" maxlength="7" required spellcheck="false" aria-describedby="hex-format"></label>
            <span id="hex-format" class="sr-only">${th("format_rrggbb")}</span>
          </fieldset>
          <label class="setting-row"><strong>${th("widget_size")}</strong><span class="range-wrap"><input aria-label="${th("widget_size")}" type="range" name="scale" min="0.75" max="1.5" step=".01" value="${appearance.scale}"><output data-percent="scale">${Math.round(appearance.scale * 100)}%</output></span></label>
          ${toggle("showSeconds", t("show_seconds_on_clock"), "", appearance.showSeconds)}
        </section>
        <section class="settings-section" id="settings-behavior" data-section="behavior" aria-label="${th("behavior")}">
          <fieldset class="opening-mode"><legend>${th("open_with")}</legend><div>${[["hover", t("hover")], ["drag", t("drag_the_line")], ["both", t("both")]].map(([mode, label]) => `<label><input type="radio" name="openMode" value="${mode}" ${mode === behavior.openMode ? "checked" : ""}><span>${label}</span></label>`).join("")}</div></fieldset>
          ${toggle("autostart", t("start_with_windows"), t("launch_drop_panels_when_you_sign_in"), behavior.autostart)}
          ${toggle("hideOnFullscreen", t("hide_in_full_screen"), t("make_room_for_full_screen_games_and_videos"), behavior.hideOnFullscreen)}
        </section>
        <section class="settings-section" id="settings-launcher" data-section="launcher" aria-label="${th("launcher")}" hidden>
          ${toggle("launcherEnabled", t("app_shortcuts"), "", launcher.enabled)}
          ${toggle("launcherTasks", t("tasks_shortcut"), "", launcher.showTasks)}
          <div class="launcher-picker-tools">
            <input type="search" aria-label="${th("search_apps")}" placeholder="${th("search_apps_placeholder")}" data-app-search>
            <button type="button" class="minor-button" data-app-refresh>${th("reload")}</button>
          </div>
          <div class="launcher-settings-grid">
            <div><h2>${th("apps")}</h2><div class="launcher-picker" data-app-picker></div><div data-app-pages></div></div>
            <div><h2>${th("shortcut_order")} <output data-app-count></output></h2><div data-app-order></div></div>
          </div>
          <p data-app-status role="status"></p>
        </section>
        <section class="settings-section" id="settings-media" data-section="media" aria-label="${th("media")}" hidden>
          ${toggle("lyrics", t("lrclib_lyrics_sends_track_and_artist_to_lrclib_net"), t("album_and_duration_help_match_the_track"), media.lyrics ?? true)}
          ${toggle("beatGlow", t("pulse_the_glow_line_to_music"), "", media.beatGlow ?? true)}
          ${toggle("specialSkins", t("player_themes"), t("match_the_color_and_shape_to_the_media_source"), media.specialSkins)}
          ${toggle("showGenericAudio", t("other_app_audio"), t("show_apps_playing_audio_in_the_device_tab"), media.showGenericAudio)}
        </section>
        <section class="settings-section" id="settings-weather" data-section="weather" aria-label="${th("weather")}" hidden>
          ${select("weatherMode", t("weather_location"), weather.mode, [["auto", t("auto")], ["manual", t("manual")]])}
          ${select("weatherUnits", t("units"), weather.units, [["metric", t("metric_c")], ["imperial", t("imperial_f")]])}
          <fieldset class="manual-fields">
            <legend>${th("manual_coordinates")}</legend>
            <label>${th("latitude")}<input name="lat" type="number" min="-90" max="90" step="any" value="${weather.lat ?? ""}" required></label>
            <label>${th("longitude")}<input name="lon" type="number" min="-180" max="180" step="any" value="${weather.lon ?? ""}" required></label>
            <label>${th("city")}<input name="city" value="${escape(weather.city ?? "")}" placeholder="${th("display_name")}"></label>
          </fieldset>
        </section>
        <section class="settings-section" id="settings-tokens" data-section="tokens" aria-label="${th("ai_tokens")}" hidden>
          ${toggle("tokensEnabled", t("track_token_usage"), t("show_total_usage_and_estimated_costs_for_claude_and_codex"), tokens.enabled)}
          <label class="stacked-field">${th("claude_folder")}<input name="claudeDir" value="${escape(tokens.claudeDir ?? "")}" placeholder="${th("use_default_location")}"></label>
          <label class="stacked-field">${th("codex_folders")}<textarea name="codexDirs" rows="2" placeholder="${th("one_folder_per_line")}">${escape(tokens.codexDirs.join("\n"))}</textarea></label>
          <div class="pricing-heading"><h2>${th("price_per_million_tokens_usd")}</h2><button class="minor-button" type="button" data-add-price>${icon("plus", 14)} ${th("model")}</button></div>
          <table class="pricing-table"><thead><tr><th>${th("model")}</th>${priceKeys.map(({ label }) => `<th>${label}</th>`).join("")}<th><span class="sr-only">${th("delete")}</span></th></tr></thead>
            <tbody>${Object.entries(tokens.pricing).map(([name, price]) => priceRow(name, price)).join("")}</tbody></table><div data-settings-pages="model"></div>
        </section>
        <section class="settings-section" id="settings-network" data-section="network" aria-label="${th("network")}" hidden>
          ${toggle("networkEnabled", t("monitor_network"), t("show_connection_type_and_transfer_speed"), network.enabled)}
          ${toggle("showSsid", t("show_ssid_and_signal"), "", network.showSsid)}
        </section>
        <section class="settings-section" id="settings-notifications" data-section="notifications" aria-label="${th("notifications")}" hidden>
          ${toggle("notificationsEnabled", t("show_notifications"), "", notifications.enabled)}
          ${toggle("hideWindowsBanners", t("hide_windows_banners_while_drop_panels_is_running"), "", notifications.hideWindowsBanners)}
          ${toggle("showBody", t("show_message_content"), "", notifications.showBody)}
          ${integer("durationSec", t("display_duration"), notifications.durationSec, 1, 60, t("second_unit"))}
          <label class="stacked-field">${th("muted_apps")}
            <input name="mutedApps" placeholder="${th("separate_with_semicolons")}" value="${escape(notifications.mutedApps.join("; "))}">
          </label>
          <div class="notify-permission"><button class="minor-button" type="button" data-notify-access>${th("request_access")}</button>
            <p data-notify-status role="status">${th("check_windows_notification_permissions")}</p></div>
        </section>
        <section class="settings-section" id="settings-clipboard" data-section="clipboard" aria-label="${th("clipboard")}" hidden>
          ${toggle("clipboardEnabled", t("save_clipboard_history"), t("text_and_thumbnails_are_stored_on_this_device"), clipboard.enabled)}
          ${integer("clipboardLimit", t("maximum_entries"), clipboard.maxItems, 1, 50, t("entries"))}
        </section>
        <section class="settings-section" id="settings-bloom" data-section="bloom" aria-label="${th("bloom")}" hidden>
          ${toggle("bloom", t("notification_bloom"), "", notifications.bloom)}
          ${select("bloomMode", t("bloom_color"), hexGlow(notifications.bloomColor) ? "fixed" : "app", [["app", t("match_app")], ["fixed", t("choose_color")]])}
          <label class="setting-row" data-bloom-color><strong>${th("custom_color")}</strong>
            <input name="bloomColor" type="color" value="${hexGlow(notifications.bloomColor) ?? neutralGlow}"></label>
          <label class="setting-row"><strong>${th("intensity")}</strong><span class="range-wrap">
            <input aria-label="${th("bloom_intensity")}" type="range" name="bloomIntensity" min="0" max="1" step=".01" value="${notifications.bloomIntensity}">
            <output data-percent="bloomIntensity">${Math.round(notifications.bloomIntensity * 100)}%</output></span></label>
          <div class="bloom-setting-actions"><button type="button" class="minor-button" data-preview-bloom>${th("preview_bloom")}</button></div>
          <div class="pricing-heading"><h2>${th("colors_by_app")}</h2><button class="minor-button" type="button" data-add-app-color>${icon("plus", 14)} ${th("add")}</button></div>
          <div class="app-colors" data-app-colors>${Object.entries(notifications.appColors).map(([name, color]) => appColorRow(name, color)).join("")}</div>
          <div data-settings-pages="warna"></div>
        </section>
        <section class="settings-section" id="settings-timer" data-section="timer" aria-label="${th("focus_and_timer")}" hidden>
          ${integer("workMin", t("focus_duration"), timer.workMin, 1, 1440)}
          ${integer("shortBreakMin", t("short_break"), timer.shortBreakMin, 1, 1440)}
          ${integer("longBreakMin", t("long_break"), timer.longBreakMin, 1, 1440)}
          ${integer("cyclesBeforeLong", t("cycles_before_long_break"), timer.cyclesBeforeLong, 1, 99, "")}
          ${toggle("autoStartNext", t("start_next_phase_automatically"), "", timer.autoStartNext)}
          ${toggle("sound", t("play_sound_when_finished"), "", timer.sound)}
        </section>
        <section class="settings-section" id="settings-reminders" data-section="reminders" aria-label="${th("reminders")}" hidden>
          ${toggle("eyeEnabled", t("20_20_20_eye_breaks"), "", reminders.eyeEnabled)}
          ${integer("eyeEveryMin", t("eye_break_interval"), reminders.eyeEveryMin, 1, 1440)}
          ${toggle("waterEnabled", t("hydration_reminders"), "", reminders.waterEnabled)}
          ${integer("waterEveryMin", t("hydration_reminder_interval"), reminders.waterEveryMin, 1, 1440)}
          ${toggle("prayerEnabled", t("prayer_reminders"), "", reminders.prayerEnabled)}
          ${select("prayerMethod", t("method"), reminders.prayerMethod, [["kemenag", "Kemenag"]])}
          ${integer("prayerAlertMin", t("reminder_before_prayer_time"), reminders.prayerAlertMin, 0, 120)}
        </section>
        ${voiceSettings(settings)}
        <section class="settings-section" id="settings-notes" data-section="notes" aria-label="${th("notes")}" hidden>
          ${toggle("notesEnabled", t("show_notes_tab"), "", notes.enabled)}
          ${toggle("noteReminderSound", t("reminder_sound"), "", notes.reminderSound)}
          ${integer("snoozeMin", t("snooze_duration"), notes.snoozeMin, 1, 1440)}
        </section>
        <section class="settings-section" id="settings-shelf" data-section="shelf" aria-label="${th("files")}" hidden>
          ${integer("maxItems", t("file_shelf_capacity"), shelf.maxItems, 1, 1000, "item")}
        </section>
      </div>
    </div>
    <footer class="settings-footer">
      <p role="status" data-save-status></p>
      <button class="save-button" type="submit">${icon("check", 15)} ${th("save_settings")}</button>
    </footer>
  </form>`;
}

const accessMessages: Record<NotifyAccess, string> = {
  get allowed() { return t("allowed_drop_panels_can_read_incoming_notifications"); },
  get denied() { return t("denied_enable_notification_access_in_windows_privacy_settings"); },
  get unspecified() { return t("choose_a_permission_in_the_windows_dialog_then_check_again"); },
  get unsupported() { return t("notification_access_is_unavailable_in_this_environment"); },
};

// [Diubah oleh Gemini - 2026-11-29] Dukung parameter opsional initialTab agar CTA dapat langsung membuka Settings -> Launcher.
export function bindSettings(form: HTMLFormElement, submit: (value: Settings) => Promise<Settings>,
  preview: (value: SurfaceAppearance) => void, requestAccess: () => Promise<NotifyAccess>,
  previewBloom: (color: string | null, intensity: number) => void,
  initialLauncher: NonNullable<Settings["launcher"]>, loadApps: (refresh?: boolean) => Promise<AppEntry[]>,
  initialTab: Category = "behavior", initialMenu?: Settings["menu"], initialVoice: VoicePreferences = voicePreferences()): void {
  const voice = bindVoiceSettings(form, initialVoice);
  const input = (name: string) => form.elements.namedItem(name) as HTMLInputElement;
  const value = (name: string) => input(name).value.trim();
  // [Diubah oleh Gemini - 2026-12-01] Sertakan bowlStyle & bowlDensity V18 di live preview & simpan pengaturan.
  const surfaceAppearance = (): SurfaceAppearance => ({
    palette: value("palette") as SurfaceAppearance["palette"],
    surface: value("surface") as SurfaceAppearance["surface"],
    surfaceOpacity: input("surfaceOpacity").valueAsNumber,
    bowlStyle: normalizeBowlStyle(value("bowlStyle")),
    bowlDensity: normalizeBowlDensity(value("bowlDensity")),
    layoutMode: normalizeLayoutMode(value("layoutMode")),
    notchStyle: normalizeNotchStyle(value("notchStyle")),
    notchIdleIndicator: normalizeNotchIdleIndicator(value("notchIdleIndicator")),
  });
  const checked = (name: string) => input(name).checked;
  const number = (name: string) => input(name).valueAsNumber;
  const coord = (name: string) => value(name) === "" ? null : input(name).valueAsNumber;
  const notice = form.querySelector<HTMLElement>("[data-save-status]")!;
  const launcher = bindLauncher(form.querySelector<HTMLElement>("[data-section=launcher]")!, initialLauncher, loadApps);
  const menu = bindMenu(form.querySelector<HTMLElement>("[data-section=menu]")!, initialMenu);
  const pages = { model: 0, warna: 0 };
  function paginate(key: keyof typeof pages, row?: Element): void {
    const items = [...form.querySelectorAll<HTMLElement>(key === "model" ? "tbody tr" : ".app-color-row")];
    const size = key === "model" ? 4 : 3;
    if (row) pages[key] = Math.floor(Math.max(0, items.indexOf(row as HTMLElement)) / size);
    const page = pageOf(items.length, pages[key], size);
    pages[key] = page.index;
    items.forEach((item, index) => { item.hidden = index < page.start || index >= page.end; });
    form.querySelector(`[data-settings-pages=${key}]`)!.innerHTML = pager(page, key);
  }
  paginate("model");
  paginate("warna");
  const manualFields = form.querySelector<HTMLFieldSetElement>(".manual-fields")!;
  const button = form.querySelector<HTMLButtonElement>("[type=submit]")!;

  function switchTab(tab: string): void {
    for (const tabButton of form.querySelectorAll<HTMLButtonElement>("[data-tab]")) {
      if (tabButton.dataset.tab === tab) {
        tabButton.setAttribute("aria-current", "true");
        const nav = tabButton.parentElement!;
        const strip = nav.getBoundingClientRect();
        const target = tabButton.getBoundingClientRect();
        if (target.left < strip.left) nav.scrollLeft -= Math.ceil(strip.left - target.left);
        else if (target.right > strip.right) nav.scrollLeft += Math.ceil(target.right - strip.right);
      } else tabButton.removeAttribute("aria-current");
    }
    for (const section of form.querySelectorAll<HTMLElement>("[data-section]")) section.hidden = section.dataset.section !== tab;
    if (tab === "launcher") void launcher.show();
    if (tab === "voice") voice.show();
    else voice.hide();
  }

  function weatherMode(): void { manualFields.disabled = value("weatherMode") !== "manual"; }
  const glowOptions = form.querySelector<HTMLFieldSetElement>(".glow-options")!;
  function glowMode(): void {
    glowOptions.disabled = checked("glowAuto");
    const shade = hexGlow(value("glowColor"));
    glowOptions.querySelectorAll<HTMLButtonElement>("[data-glow]").forEach(swatch => {
      swatch.setAttribute("aria-pressed", String(!glowOptions.disabled && shade === swatch.dataset.glow));
    });
  }
  const bloomColorRow = form.querySelector<HTMLElement>("[data-bloom-color]")!;
  function bloomMode(): void { bloomColorRow.hidden = value("bloomMode") !== "fixed"; }
  function showBloom(): void { previewBloom(bloomColorRow.hidden ? null : hexGlow(value("bloomColor")), number("bloomIntensity")); }
  weatherMode();
  glowMode();
  bloomMode();
  if (initialTab !== "behavior") switchTab(initialTab);

  form.addEventListener("click", async event => {
    const target = (event.target as Element).closest<HTMLButtonElement>("button");
    if (!target) return;
    const key = target.dataset.page;
    if (key === "model" || key === "warna") {
      pages[key] += Number(target.dataset.step);
      paginate(key);
      form.querySelector<HTMLElement>(`[data-page=${key}][data-step="${target.dataset.step}"]:enabled`)?.focus();
    }
    if (target.dataset.glow) {
      input("glowColor").value = target.dataset.glow;
      glowMode();
      notice.textContent = "";
    }
    if (target.dataset.tab) switchTab(target.dataset.tab);
    if (target.hasAttribute("data-notify-access")) {
      const status = form.querySelector<HTMLElement>("[data-notify-status]")!;
      target.disabled = true;
      status.textContent = t("checking_permission");
      try {
        const result = await requestAccess();
        status.dataset.access = result;
        status.textContent = accessMessages[result];
      } catch (error) {
        console.error("Gagal memeriksa akses notifikasi", error);
        status.textContent = t("could_not_check_permission_try_again");
      } finally { target.disabled = false; }
    }
    if (target.hasAttribute("data-preview-bloom")) showBloom();
    if (target.hasAttribute("data-add-app-color")) {
      const colors = form.querySelector("[data-app-colors]")!;
      colors.insertAdjacentHTML("beforeend", appColorRow("", neutralGlow));
      paginate("warna", colors.lastElementChild!);
      colors.lastElementChild?.querySelector("input")?.focus();
      notice.textContent = "";
    }
    if (target.hasAttribute("data-remove-app-color")) {
      target.closest(".app-color-row")?.remove();
      paginate("warna");
      form.querySelector<HTMLElement>("[data-add-app-color]")?.focus();
      notice.textContent = "";
    }
    if (target.hasAttribute("data-add-price")) {
      const body = form.querySelector("tbody")!;
      body.insertAdjacentHTML("beforeend", priceRow("", emptyPrice));
      paginate("model", body.lastElementChild!);
      body.lastElementChild?.querySelector("input")?.focus();
      notice.textContent = "";
    }
    if (target.hasAttribute("data-remove-price")) {
      target.closest("tr")?.remove();
      paginate("model");
      notice.textContent = "";
    }
  });

  form.addEventListener("input", event => {
    notice.textContent = "";
    if (event.target === input("glowAuto") || event.target === input("glowColor")) glowMode();
    if (event.target === input("weatherMode")) weatherMode();
    if (event.target === input("bloomMode")) bloomMode();
    if (event.target === input("scale") || event.target === input("surfaceOpacity") || event.target === input("bloomIntensity")) {
      const slider = event.target as HTMLInputElement;
      form.querySelector<HTMLOutputElement>(`[data-percent=${slider.name}]`)!.value = `${Math.round(slider.valueAsNumber * 100)}%`;
    }
    if (event.target === input("bloomIntensity") || event.target === input("bloomColor") || event.target === input("bloomMode")) showBloom();
    if (event.target === input("palette") || event.target === input("surface") || event.target === input("surfaceOpacity")
      || event.target === input("bowlStyle") || event.target === input("bowlDensity")
      || event.target === input("layoutMode") || event.target === input("notchStyle")
      || event.target === input("notchIdleIndicator")) preview(surfaceAppearance());
  });

  form.addEventListener("submit", async event => {
    event.preventDefault();
    if (button.disabled) return;
    const invalid = form.querySelector<HTMLInputElement>("input:invalid");
    if (invalid) {
      switchTab(invalid.closest<HTMLElement>("[data-section]")!.dataset.section!);
      if (invalid.closest("tr")) paginate("model", invalid.closest("tr")!);
      invalid.reportValidity();
      notice.textContent = t("check_the_highlighted_values");
      return;
    }
    const prices = new Map<string, Price>();
    for (const row of form.querySelectorAll<HTMLTableRowElement>("tbody tr")) {
      const nameInput = row.querySelector<HTMLInputElement>("[name=model]")!;
      const name = nameInput.value.trim();
      if (!name || prices.has(name)) {
        switchTab("tokens");
        paginate("model", row);
        nameInput.focus();
        notice.textContent = name ? t("model_names_must_be_unique") : t("enter_a_model_name_first");
        return;
      }
      const price = Object.fromEntries(priceKeys.map(({ key }) =>
        [key, row.querySelector<HTMLInputElement>(`[name=${key}]`)!.valueAsNumber])) as unknown as Price;
      prices.set(name, price);
    }
    const mutedApps = new Map<string, string>();
    for (const line of value("mutedApps").split(";")) {
      const name = line.trim();
      if (name) mutedApps.set(appKey(name), name);
    }
    const appColors = new Map<string, [string, string]>();
    for (const row of form.querySelectorAll(".app-color-row")) {
      const field = row.querySelector<HTMLInputElement>("[data-app-name]")!;
      const name = field.value.trim();
      const color = hexGlow(row.querySelector<HTMLInputElement>("[data-app-color]")!.value)!;
      if (!name || appColors.has(appKey(name))) {
        switchTab("bloom");
        paginate("warna", row);
        field.focus();
        notice.textContent = name ? t("app_names_must_be_unique") : t("enter_an_app_name_for_this_color");
        return;
      }
      appColors.set(appKey(name), [name, color]);
    }
    const voiceOptions = voice.read();
    if (!voiceOptions) {
      switchTab("voice");
      voice.hotkeyError("hotkeyInvalid");
      return;
    }
    const result: Settings = {
      voice: voiceOptions,
      menu: menu(),
      launcher: { enabled: checked("launcherEnabled"), showTasks: checked("launcherTasks"), maxApps: initialLauncher.maxApps, apps: launcher.ids() },
      network: { enabled: checked("networkEnabled"), showSsid: checked("showSsid") },
      notifications: { enabled: checked("notificationsEnabled"), hideWindowsBanners: checked("hideWindowsBanners"), showBody: checked("showBody"),
        mutedApps: [...mutedApps.values()], durationSec: number("durationSec"), bloom: checked("bloom"),
        bloomColor: bloomColorRow.hidden ? "app" : hexGlow(value("bloomColor")) ?? "app",
        bloomIntensity: number("bloomIntensity"), appColors: Object.fromEntries(appColors.values()) },
      notes: { enabled: checked("notesEnabled"), reminderSound: checked("noteReminderSound"), snoozeMin: number("snoozeMin") },
      timer: { workMin: number("workMin"), shortBreakMin: number("shortBreakMin"), longBreakMin: number("longBreakMin"),
        cyclesBeforeLong: number("cyclesBeforeLong"), autoStartNext: checked("autoStartNext"), sound: checked("sound") },
      reminders: { eyeEnabled: checked("eyeEnabled"), eyeEveryMin: number("eyeEveryMin"),
        waterEnabled: checked("waterEnabled"), waterEveryMin: number("waterEveryMin"),
        prayerEnabled: checked("prayerEnabled"), prayerMethod: value("prayerMethod") as "kemenag", prayerAlertMin: number("prayerAlertMin") },
      shelf: { maxItems: number("maxItems") },
      clipboard: { enabled: checked("clipboardEnabled"), maxItems: Math.max(1, Math.min(50, number("clipboardLimit") || 50)) },
      appearance: {
        language: value("language") as Settings["appearance"]["language"],
        acrylic: false, palette: value("palette") as Settings["appearance"]["palette"], theme: value("theme") as Settings["appearance"]["theme"],
        position: value("position") as Settings["appearance"]["position"],
        idleStyle: value("idleStyle") as Settings["appearance"]["idleStyle"],
        glowColor: checked("glowAuto") ? null : hexGlow(value("glowColor")),
        ...surfaceAppearance(),
        scale: input("scale").valueAsNumber, showSeconds: checked("showSeconds"),
      },
      behavior: {
        autostart: checked("autostart"), hideOnFullscreen: checked("hideOnFullscreen"),
        openMode: value("openMode") as Settings["behavior"]["openMode"], expandOnHover: value("openMode") !== "drag",
      },
      media: { specialSkins: checked("specialSkins"), beatGlow: checked("beatGlow"), lyrics: checked("lyrics"), showGenericAudio: checked("showGenericAudio") },
      weather: {
        mode: value("weatherMode") as Settings["weather"]["mode"], units: value("weatherUnits") as Settings["weather"]["units"],
        lat: coord("lat"), lon: coord("lon"), city: value("city") || null,
      },
      tokens: {
        enabled: checked("tokensEnabled"), claudeDir: value("claudeDir") || null,
        codexDirs: value("codexDirs").split(/\r?\n/).map(dir => dir.trim()).filter(Boolean),
        pricing: Object.fromEntries(prices),
      },
    };
    const returnFocus = document.activeElement === button;
    button.disabled = true;
    button.setAttribute("aria-busy", "true");
    notice.textContent = t("saving");
    try {
      await submit(result);
      notice.textContent = t("settings_saved");
    } catch (error) {
      if (error === "hotkeyBusy" || error === "hotkeyInvalid") {
        switchTab("voice");
        voice.hotkeyError(error);
      }
      console.error("Gagal menyimpan pengaturan", error);
      notice.textContent = t("could_not_save_settings");
    } finally {
      button.disabled = false;
      button.removeAttribute("aria-busy");
      if (returnFocus && button.isConnected && document.activeElement === document.body) button.focus({ preventScroll: true });
    }
  });
}
