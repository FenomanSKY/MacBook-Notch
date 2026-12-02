import { ambienceLabel } from "./i18n/ambience";
import { t, th } from "./i18n";
import "./focus-sound.css";
import { icon } from "./icons";
import { AmbiencePlayer, loadAmbience, type Ambience } from "./focus-ambience";
import { defaultTrack, lengths, maxCustom, parseYouTubeId, presets, readSoundPrefs, soundKey, watchUrl } from "./focus-sound-prefs";
import { openInBrowser, videoTitle, YouTubeMini, type Playback } from "./focus-youtube";

type Choice = { key: string; title: string; author: string; kind: "yt" | "alam" | "musik"; id: string; file?: string };
type Owner = "focus" | "manual";
type Session = {
  choice: Choice;
  owner: Owner;
  yt?: ReturnType<YouTubeMini["open"]>;
  nature?: AmbiencePlayer;
  started?: boolean;
};
const closePickers = (root: HTMLElement) => root.querySelectorAll<HTMLDetailsElement>("details[open]").forEach(item => { item.open = false; });

function loadPrefs() {
  let raw: string | null = null;
  try { raw = localStorage.getItem(soundKey); } catch { /* Pakai nilai bawaan. */ }
  const prefs = readSoundPrefs(raw);
  const normalized = JSON.stringify(prefs);
  try { if (raw && raw !== normalized) localStorage.setItem(soundKey, normalized); }
  catch { /* Tetap gunakan preferensi yang telah dibaca. */ }
  return prefs;
}

export class FocusSound {
  #prefs = loadPrefs();
  #ambience: Ambience[] = [];
  #checked = false;
  #check?: Promise<void>;
  #session: Session | null = null;
  #mini = new YouTubeMini();
  #timer = 0;
  #startup = 0;
  #focused = false;
  #root: HTMLElement | null = null;
  #state: Playback = "idle";
  #failed: Choice | null = null;
  #adding = false;

  focus(isWorking: boolean): void {
    if (this.#focused === isWorking) return;
    this.#focused = isWorking;
    if (isWorking && this.#prefs.linked && !this.#session) {
      void this.#load().then(() => {
        if (this.#focused && this.#prefs.linked && !this.#session) this.#start("focus");
      });
    }
    if (!isWorking && this.#session?.owner === "focus") this.#stop();
  }

  relocalize(): void {
    const before = this.#root;
    if (!before) return;
    const picker = before.querySelector<HTMLDetailsElement>("[data-sound-picker]")!.open;
    const duration = before.querySelector<HTMLDetailsElement>("[data-sound-duration]")!.open;
    const draft = before.querySelector<HTMLInputElement>("#sound-url")!.value;
    const adding = !before.querySelector<HTMLFormElement>("[data-sound-form]")!.hidden;
    const after = this.#create();
    after.querySelector<HTMLDetailsElement>("[data-sound-picker]")!.open = picker;
    after.querySelector<HTMLDetailsElement>("[data-sound-duration]")!.open = duration;
    after.querySelector<HTMLInputElement>("#sound-url")!.value = draft;
    after.querySelector<HTMLFormElement>("[data-sound-form]")!.hidden = !adding;
    before.replaceWith(after);
    this.#choices();
    this.#paint();
  }

  mount(container: HTMLElement): void {
    if (!this.#root) this.#root = this.#create();
    container.append(this.#root);
    void this.#load();
  }

  #load(): Promise<void> {
    return this.#check ??= loadAmbience().then(tracks => {
      this.#ambience = tracks;
      this.#checked = true;
      this.#choices();
      this.#paint();
    });
  }

  #available(): Choice[] {
    return [
      // [Claude 2026-11-30] Musik chill offline lebih dulu (pilihan user), YouTube terakhir.
      ...this.#ambience.map(track => ({
        id: track.id, title: ambienceLabel(track.id), author: track.author, kind: track.group, key: track.group + ":" + track.id, file: track.file,
      })),
      ...presets.filter(video => !this.#prefs.hidden.includes(video.id)).map(video => ({ ...video, kind: "yt" as const, key: "yt:" + video.id })),
      ...this.#prefs.custom.map(video => ({ ...video, author: "", kind: "yt" as const, key: "yt:" + video.id })),
    ];
  }

  #selected(choices = this.#available()): Choice | undefined {
    return choices.find(choice => choice.key === this.#prefs.track) ??
      choices.find(choice => choice.key === defaultTrack) ?? choices[0];
  }

  #create(): HTMLElement {
    const root = document.createElement("section");
    root.className = "focus-sound";
    root.setAttribute("aria-labelledby", "focus-sound-title");
    root.innerHTML = `<div class="focus-sound-heading"><h2 id="focus-sound-title">${th("background_sound")}</h2>` +
      `<label class="focus-sound-link"><input type="checkbox" data-sound-link> ${th("start_with_focus_session")}</label>` +
      '<button type="button" class="icon-button" data-sound-stop hidden></button>' +
      '<button type="button" class="icon-button" data-sound-play></button></div>' +
      '<p class="sound-status" role="status" aria-live="polite"></p>' +
      `<button type="button" class="sound-action" data-sound-browser hidden>${th("open_in_browser")}</button>` +
      '<div class="focus-sound-options">' +
      `<details data-sound-picker><summary><span>${th("sound_type")}</span><strong data-sound-choice></strong></summary>` +
      '<div class="sound-picker-body"><div data-sound-groups></div>' +
      `<p class="sound-note">${th("plays_from_youtube_youtube_nocookie_com")}</p>` +
      `<button type="button" class="sound-action" data-sound-add>${th("add_link")}</button>` +
      `<form data-sound-form hidden><label for="sound-url">${th("youtube_link_or_video_id")}</label>` +
      `<div><input id="sound-url" name="url" type="text" autocomplete="off" spellcheck="false" required placeholder="${th("paste_a_youtube_link")}">` +
      `<button class="sound-action" type="submit">${th("add")}</button></div></form>` +
      '<p class="sound-note" role="status" data-sound-message hidden></p>' +
      `<details class="sound-nested" data-sound-hidden hidden><summary>${th("hidden_presets")}</summary><div></div></details>` +
      `<details class="sound-nested" data-sound-licenses hidden><summary>${th("sound_licenses")}</summary><div></div></details></div></details>` +
      `<details data-sound-duration><summary><span>${th("stop_after")}</span><strong></strong></summary>` +
      `<fieldset class="sound-pick-time" aria-label="${th("stop_after")}">` +
      lengths.map(min => '<label class="sound-option"><input type="radio" name="sound-minutes" value="' + min + '"><span>' +
        this.#durationLabel(min) + '</span></label>').join("") + '</fieldset></details>' +
      `<label class="sound-volume">${th("volume")}<input type="range" data-sound-volume min="0" max="100"></label></div>`;
    this.#root = root;
    root.querySelector<HTMLInputElement>("[data-sound-link]")!.checked = this.#prefs.linked;
    root.querySelector<HTMLInputElement>("[data-sound-volume]")!.value = String(Math.round(this.#prefs.volume * 100));

    root.addEventListener("click", event => this.#click(event));
    root.addEventListener("input", event => {
      const input = event.target as HTMLInputElement;
      if (!input.hasAttribute("data-sound-volume")) return;
      this.#prefs.volume = input.valueAsNumber / 100;
      this.#session?.yt?.setVolume(input.valueAsNumber);
      this.#session?.nature?.volume(this.#prefs.volume);
      this.#save();
    });
    root.addEventListener("change", event => {
      const input = event.target as HTMLInputElement;
      if (input.name === "sound-track") {
        this.#select(input.value);
        // Tombol radio tetap terlihat saat navigasi panah dalam daftar.
        this.#paint();
      }
      if (input.name === "sound-minutes") {
        this.#prefs.minutes = Number(input.value);
        if (this.#session?.started) this.#schedule(this.#session);
        this.#paint();
      }
      if (input.hasAttribute("data-sound-link")) this.#prefs.linked = input.checked;
      this.#save();
    });
    root.addEventListener("toggle", event => {
      const details = event.target;
      if (details instanceof HTMLDetailsElement && details.parentElement?.classList.contains("focus-sound-options") && details.open) {
        for (const other of details.parentElement.querySelectorAll<HTMLDetailsElement>(":scope > details[open]")) {
          if (other !== details) other.open = false;
        }
      }
    }, true);
    root.addEventListener("keydown", event => {
      const target = (event.target as HTMLElement).closest<HTMLDetailsElement>("details[open]");
      if (event.key !== "Escape" || !target) return;
      event.stopPropagation();
      target.open = false;
      target.querySelector<HTMLElement>("summary")?.focus();
    });
    root.querySelector("form")!.addEventListener("submit", event => {
      event.preventDefault();
      void this.#addLink();
    });
    this.#choices();
    this.#paint();
    return root;
  }

  #durationLabel(min: number): string { return min ? t("minutes", { count: min }) : t("no_limit"); }

  #choices(): void {
    if (!this.#root) return;
    const groups = this.#root.querySelector<HTMLElement>("[data-sound-groups]")!;
    const choices = this.#available();
    groups.replaceChildren();
    for (const [kind, title] of [["musik", t("chill_music")], ["alam", t("nature_sounds")], ["yt", t("from_youtube")]] as const) {
      const tracks = choices.filter(choice => choice.kind === kind);
      if (!tracks.length && kind !== "yt") continue;
      const group = document.createElement("section");
      group.setAttribute("aria-labelledby", "sound-group-" + kind);
      const heading = document.createElement("h3");
      heading.id = "sound-group-" + kind;
      heading.textContent = title;
      group.append(heading);
      for (const track of tracks) {
        const row = document.createElement("div");
        row.className = "sound-row";
        const option = document.createElement("label");
        option.className = "sound-option";
        const input = document.createElement("input");
        input.type = "radio";
        input.name = "sound-track";
        input.value = track.key;
        input.checked = this.#selected(choices)?.key === track.key;
        const text = document.createElement("span");
        text.textContent = track.title;
        option.append(input, text);
        if (track.author && (kind === "yt" || kind === "musik")) {
          const author = document.createElement("small");
          author.textContent = track.author;
          text.append(author);
        }
        row.append(option);
        if (kind === "yt") {
          const custom = !track.author;
          const button = document.createElement("button");
          button.type = "button";
          button.className = "sound-icon";
          button.dataset[custom ? "soundRemove" : "soundHide"] = track.id;
          button.title = t(custom ? "delete_link" : "hide_preset", { title: track.title });
          button.setAttribute("aria-label", button.title);
          button.textContent = custom ? "×" : "−";
          row.append(button);
        }
        group.append(row);
      }
      groups.append(group);
    }

    const hidden = this.#root.querySelector<HTMLDetailsElement>("[data-sound-hidden]")!;
    const restores = hidden.querySelector("div")!;
    restores.replaceChildren();
    for (const preset of presets.filter(video => this.#prefs.hidden.includes(video.id))) {
      const restore = document.createElement("button");
      restore.type = "button";
      restore.className = "sound-action";
      restore.dataset.soundRestore = preset.id;
      restore.textContent = t("show_preset", { title: preset.title });
      restores.append(restore);
    }
    hidden.hidden = !restores.childElementCount;

    const licenses = this.#root.querySelector<HTMLDetailsElement>("[data-sound-licenses]")!;
    const details = licenses.querySelector("div")!;
    details.replaceChildren();
    for (const { id, author, license, licenseUrl } of this.#ambience) {
      const line = document.createElement("p");
      const link = document.createElement("a");
      link.href = licenseUrl;
      link.dataset.soundLicense = "";
      link.textContent = license;
      line.append(ambienceLabel(id) + " · " + author + " · ", link);
      details.append(line);
    }
    licenses.hidden = this.#ambience.length === 0;
  }

  #click(event: MouseEvent): void {
    const target = event.target as HTMLElement;
    const license = target.closest<HTMLAnchorElement>("[data-sound-license]");
    if (license) {
      event.preventDefault();
      void openInBrowser(license.href).catch(() => this.#message(t("could_not_open_license")));
      return;
    }
    const button = target.closest<HTMLButtonElement>("button");
    if (!button || !this.#root) return;
    const { soundPlay, soundStop, soundBrowser, soundAdd, soundRemove, soundHide, soundRestore } = button.dataset;
    if (soundPlay !== undefined) {
      closePickers(this.#root);
      this.#toggle();
    } else if (soundStop !== undefined) {
      this.#stop();
      this.#root.querySelector<HTMLButtonElement>("[data-sound-play]")?.focus();
    } else if (soundBrowser !== undefined && this.#failed) {
      void openInBrowser(watchUrl(this.#failed.id)).catch(() => this.#message(t("could_not_open_browser")));
    } else if (soundAdd !== undefined) {
      const form = this.#root.querySelector<HTMLFormElement>("[data-sound-form]")!;
      if (this.#prefs.custom.length >= maxCustom) {
        this.#message(t("link_limit_reached_remove_one_before_adding_another"));
        return;
      }
      form.hidden = !form.hidden;
      if (!form.hidden) form.querySelector("input")?.focus();
    } else if (soundRemove || soundHide || soundRestore) {
      if (soundRemove) this.#prefs.custom = this.#prefs.custom.filter(video => video.id !== soundRemove);
      if (soundHide) this.#prefs.hidden.push(soundHide);
      if (soundRestore) this.#prefs.hidden = this.#prefs.hidden.filter(id => id !== soundRestore);
      const removed = "yt:" + (soundRemove || soundHide);
      if (this.#session?.choice.key === removed || this.#failed?.key === removed) this.#stop();
      if (this.#prefs.track === removed) this.#prefs.track = defaultTrack;
      this.#save();
      this.#choices();
      this.#paint();
      this.#message("");
      this.#root.querySelector<HTMLElement>("[data-sound-picker] > summary")?.focus({ preventScroll: true });
    }
  }

  async #addLink(): Promise<void> {
    if (this.#adding || !this.#root) return;
    const form = this.#root.querySelector<HTMLFormElement>("[data-sound-form]")!;
    const input = form.elements.namedItem("url") as HTMLInputElement;
    const id = parseYouTubeId(input.value);
    if (!id) { this.#message(t("enter_a_valid_youtube_link_or_video_id")); return; }
    if ([...presets, ...this.#prefs.custom].some(video => video.id === id)) {
      if (this.#prefs.hidden.includes(id)) {
        this.#prefs.hidden = this.#prefs.hidden.filter(preset => preset !== id);
        this.#save();
        this.#choices();
      }
      this.#select("yt:" + id);
      this.#paint();
      form.reset();
      form.hidden = true;
      this.#message(t("video_is_already_in_the_list"));
      this.#root.querySelector<HTMLElement>("[data-sound-picker] > summary")?.focus({ preventScroll: true });
      return;
    }
    if (this.#prefs.custom.length >= maxCustom) { this.#message(t("limit_of_20_links_reached")); return; }
    this.#adding = true;
    this.#message(t("getting_video_title"));
    const title = await videoTitle(id);
    this.#adding = false;
    this.#prefs.custom.push({ id, title });
    this.#select("yt:" + id);
    this.#choices();
    this.#paint();
    form.reset();
    form.hidden = true;
    this.#message(t("link_added"));
    this.#root.querySelector<HTMLElement>("[data-sound-picker] > summary")?.focus({ preventScroll: true });
  }

  #message(text: string): void {
    const line = this.#root?.querySelector<HTMLElement>("[data-sound-message]");
    if (!line) return;
    line.textContent = text;
    line.hidden = !text;
  }

  #select(key: string): void {
    const previous = this.#session;
    if (previous?.choice.key === key) return;
    const restart = !!previous && this.#state !== "paused";
    this.#stop();
    this.#prefs.track = key;
    this.#save();
    if (restart) this.#start(previous.owner);
  }

  #save(): void {
    try { localStorage.setItem(soundKey, JSON.stringify(this.#prefs)); }
    catch { /* Preferensi sesi tetap tersedia. */ }
  }

  #toggle(): void {
    const session = this.#session;
    if (!session) { this.#start("manual"); return; }
    if (this.#state === "paused") {
      session.owner = "manual";
      this.#setState("loading");
      if (session.yt) session.yt.control("play");
      else this.#playNature(session);
    } else if (this.#state === "loading") {
      this.#stop();
    } else if (session.yt) {
      session.yt.control("pause");
    } else {
      session.nature?.pause();
      this.#setState("paused");
    }
  }

  #start(owner: Owner): void {
    if (this.#session || !this.#checked) return;
    const choice = this.#selected();
    if (!choice) return;
    this.#failed = null;
    const session: Session = { choice, owner };
    this.#session = session;
    this.#setState("loading");
    if (choice.kind === "yt") {
      this.#startup = window.setTimeout(() => this.#error(session), 12_000);
      session.yt = this.#mini.open({ id: choice.id, title: choice.title }, Math.round(this.#prefs.volume * 100),
        this.#prefs.alwaysOnTop, this.#prefs.position, event => {
          if ("position" in event) { this.#prefs.position = event.position; this.#save(); return; }
          if ("alwaysOnTop" in event) { this.#prefs.alwaysOnTop = event.alwaysOnTop; this.#save(); return; }
          if (this.#session !== session) return;
          if (event.state === "error") this.#error(session);
          else if (event.state === "closed" || event.state === "idle") this.#stop();
          else if (event.state !== "connected") {
            this.#setState(event.state);
            if (event.state === "playing" || event.state === "paused") clearTimeout(this.#startup);
            if (event.state === "playing") this.#beginTimer(session);
          }
        });
    } else if (choice.file) {
      session.nature = new AmbiencePlayer(choice.file, this.#prefs.volume, () => this.#error(session));
      this.#playNature(session);
    }
  }

  #playNature(session: Session): void {
    void session.nature?.play().then(playing => {
      if (playing && this.#session === session) {
        this.#setState("playing");
        this.#beginTimer(session);
      }
    }).catch(() => this.#error(session));
  }

  #beginTimer(session: Session): void {
    if (session.started) return;
    session.started = true;
    this.#schedule(session);
  }

  #schedule(session: Session): void {
    clearTimeout(this.#timer);
    if (!this.#prefs.minutes) return;
    const seconds = session.yt?.testSeconds() ?? this.#prefs.minutes * 60;
    this.#timer = window.setTimeout(() => this.#stop(), seconds * 1000);
  }

  #error(session: Session): void {
    if (this.#session !== session) return;
    this.#stop();
    this.#failed = session.choice;
    this.#setState("error");
  }

  #stop(): void {
    const session = this.#session;
    this.#session = null;
    this.#failed = null;
    clearTimeout(this.#timer);
    clearTimeout(this.#startup);
    session?.yt?.stop();
    session?.nature?.stop();
    this.#setState("idle");
  }

  #setState(state: Playback): void {
    this.#state = state;
    this.#paint();
  }

  #paint(): void {
    if (!this.#root) return;
    const choice = this.#selected();
    const active = this.#session?.choice;
    const root = this.#root;
    root.dataset.state = this.#state;
    root.querySelector("[data-sound-choice]")!.textContent = choice?.title ?? t("choose_a_sound");
    for (const input of root.querySelectorAll<HTMLInputElement>('input[name="sound-track"]')) input.checked = choice?.key === input.value;
    root.querySelector("[data-sound-duration] strong")!.textContent = this.#durationLabel(this.#prefs.minutes);
    root.querySelector<HTMLInputElement>('input[name="sound-minutes"][value="' + this.#prefs.minutes + '"]')!.checked = true;

    const play = root.querySelector<HTMLButtonElement>("[data-sound-play]")!;
    const stop = root.querySelector<HTMLButtonElement>("[data-sound-stop]")!;
    const browser = root.querySelector<HTMLButtonElement>("[data-sound-browser]")!;
    const status = root.querySelector("[aria-live]")!;
    root.querySelector(".focus-sound-options")?.setAttribute("aria-busy", String(this.#state === "loading"));
    const action = this.#state === "playing" ? t("pause_background_sound") :
      this.#state === "loading" ? t("cancel_loading_background_sound") : t("play_background_sound");
    this.#button(play, action, this.#state === "playing" ? "pause" : this.#state === "loading" ? "remove" : "play");
    this.#button(stop, t("stop_background_sound"), "remove");
    play.disabled = !choice || !this.#checked;
    stop.hidden = !active || this.#state === "loading";
    browser.hidden = this.#failed?.kind !== "yt";
    const sound = active ?? this.#failed;
    const title = sound?.kind === "yt" ? sound.title : sound ? ambienceLabel(sound.id) : undefined;
    const text = this.#state === "playing" ? t("playing")
      : this.#state === "paused" ? t("paused")
        : this.#state === "loading" ? t("loading")
          : this.#state === "error" ? (browser.hidden ? t("could_not_play_background_sound") : t("this_video_cannot_play_in_the_app")) : "";
    status.textContent = title && text ? text + " · " + title : text;
    status.toggleAttribute("hidden", !text);
  }

  #button(button: HTMLButtonElement, label: string, glyph: "pause" | "play" | "remove"): void {
    if (button.getAttribute("aria-label") === label) return;
    button.setAttribute("aria-label", label);
    button.title = label;
    button.innerHTML = icon(glyph, 16);
  }
}
