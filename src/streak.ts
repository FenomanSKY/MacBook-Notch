// [Diubah oleh Gemini - 2026-12-01] Muat malas guard-content (quotes.json + encouragement.json, 48 KB) & streak-plant (SVG) hanya saat tampilan Streak/nudge dipakai.
import { t, th, locale, numberFormat } from "./i18n";
import { dayStamp } from "./calendar-date";
import { screenSummary, visibleScreenSites } from "./screen-summary";
import { ACHIEVEMENTS, type AchievementId, type BlockerStatus, type GuardAlert, type GuardState, type PendingChange, type ScreenTimeDay, type Settings } from "./contract";
import type { GuardApi } from "./guard-api";
import { achievementNames, countdown, dateKey, dayAchievements, dayMs, duration } from "./guard-meta";
import { escape, imageUrl } from "./format";
import { icon } from "./icons";
import { pageOf, pager } from "./paging";

type GuardContentMod = typeof import("./guard-content");
type StreakPlantMod = typeof import("./streak-plant");
let contentMod: GuardContentMod | undefined;
let plantMod: StreakPlantMod | undefined;
let assetsLoading: Promise<void> | undefined;

type Mode = "dashboard" | "support" | "confirm" | "alert";
type GuardOptions = NonNullable<Settings["guard"]>;
const nudgeInterval = 150_000;
const nudgeDuration = 15_000;
const setupKey = "gi.guard.started";
const button = (action: string, label: string, style = "minor-button") =>
  `<button type="button" class="${style}" data-guard-action="${action}">${label}</button>`;
const dateLabel = (at: number) => new Intl.DateTimeFormat(locale(), { dateStyle: "medium" }).format(at);
// [Claude 2026-11-30] Tujuh kolom sempit: tanggal panjang ("Nov 24, 2026") bertumpuk; tampilkan hari + tanggal
// dua baris, tanggal lengkap tetap di title.
const weekDay = (date: string, seconds: number) => {
  const at = Date.parse(date + "T12:00:00");
  const part = (options: Intl.DateTimeFormatOptions) => new Intl.DateTimeFormat(locale(), options).format(at);
  return `<li><time datetime="${date}" title="${escape(dateLabel(at))}"><span>${escape(part({ weekday: "short" }))}</span>` +
    `<span>${escape(part({ day: "numeric" }))}</span></time><strong>${escape(duration(seconds))}</strong></li>`;
};
const achievementHint = (id: AchievementId) => id === "best" ? t("beat_your_best")
  : t(id.startsWith("d") ? "days" : "refocuses", { count: Number(id.slice(1)) });

function achievements(state: GuardState): string {
  return `<section class="guard-achievements" aria-label="${th("achievements")}"><h2>${th("achievements")}</h2>
    <ul>${ACHIEVEMENTS.map(id => {
      const at = state.achievements.find(item => item.id === id)?.unlockedAt;
      const label = at ? dateLabel(at) : achievementHint(id);
      return `<li ${at ? "data-unlocked" : ""} title="${achievementNames[id]} · ${label}" aria-label="${achievementNames[id]} · ${label}">
        ${icon(at ? "check" : id.startsWith("d") ? "spark" : id.startsWith("r") ? "eye" : "bolt", 13)}<span>${at ? new Intl.DateTimeFormat(locale(), { day: "numeric", month: "numeric" }).format(at) : label}</span></li>`;
    }).join("")}</ul></section>`;
}

function activityLists(data: ScreenTimeDay, limit: number, offset = 0): string {
  return `<div class="guard-time-lists">
    <section><h3>${th("apps")}</h3><ul>${data.apps.slice(offset, offset + limit).map(app => {
      const image = imageUrl(app.icon);
      return `<li>${image ? `<img src="${escape(image)}" alt="">` : icon("chip", 13)}<span title="${escape(app.name)}">${escape(app.name)}</span><strong>${duration(app.sec)}</strong></li>`;
    }).join("") || `<li class='guard-empty'>${th("none_yet")}</li>`}</ul></section>
    <section><h3>${th("sites")}</h3><ul>${data.sites.slice(offset, offset + limit).map(site =>
      `<li>${icon("globe", 13)}<span title="${escape(site.domain)}">${escape(site.domain)}</span><strong>${duration(site.sec)}</strong></li>`
    ).join("") || `<li class='guard-empty'>${th("none_yet")}</li>`}</ul></section></div>`;
}

function hoursMarkup(data: ScreenTimeDay, currentHour: number): string {
  const max = Math.max(1, ...data.hours);
  return `<div class="guard-hour-chart" role="img" aria-label="${th("hourly_activity", { values: data.hours.map((sec, h) => `${h}:00 ${duration(sec)}`).join(", ") })}">
    ${data.hours.map((sec, h) => `<i ${h === currentHour ? "data-current" : ""} title="${h}:00 · ${duration(sec)}" style="--bar:${100 * sec / max}%"></i>`).join("")}</div>
    <div class="guard-hour-labels"><span>00</span><span>06</span><span>12</span><span>18</span><span>24</span></div>`;
}

// [Claude 2026-11-30] Potong di batas kalimat/klausa (bukan di tengah kalimat) dan tandai lanjutan dengan "…",
// supaya ayat/kutipan tidak terbaca terpotong. Kata tetap utuh bila satu kalimat lebih panjang dari batas.
export function textPages(text: string, max: number): string[] {
  const parts = text.trim().split(/(?<=[.!?;:,،۔](?:["”’)\]]*)?)\s+/u).filter(Boolean);
  const chunks: string[] = [];
  let current = "";
  const push = () => { if (current) chunks.push(current); current = ""; };
  for (const part of parts) {
    if (current && current.length + part.length + 1 > max) push();
    if (part.length <= max) { current += (current ? " " : "") + part; continue; }
    for (const word of part.split(/\s+/)) {
      if (current && current.length + word.length + 1 > max) push();
      current += (current ? " " : "") + word;
    }
  }
  push();
  return chunks.map((chunk, i) => (i > 0 ? "… " : "") + chunk + (i < chunks.length - 1 ? " …" : ""));
}

export class StreakUi {
  state?: GuardState;
  blocker?: BlockerStatus;
  alert?: GuardAlert;
  mode: Mode = "dashboard";
  #showHistory = false;
  #listPage = 0;
  #quoteOffset = 0;
  #quotePage = 0;
  #screenDays?: ScreenTimeDay[];
  #screenRead = -Infinity;
  #screenError = false;
  #screenRequest = false;
  #nudge?: PendingChange;
  #nextNudge = Infinity;
  #nudgeUntil = 0;
  #breathAt: number | null = null;
  #started = false;
  #busy = false;
  #installError = false;
  #notice = "";
  #relapseStarted = -Infinity;
  #plantStage?: string;
  #cache = new WeakMap<HTMLElement, string>();

  constructor(readonly api: GuardApi, readonly now: () => number,
    private options: () => GuardOptions, private changed: () => void) {
    try { this.#started = localStorage.getItem(setupKey) === "yes"; } catch { /* Session fallback. */ }
  }

  get nudge() { return this.#nudge; }

  get alertLockRemainingSec(): number {
    if (this.mode !== "alert" || !this.alert?.lockUntil) return 0;
    return Math.max(0, Math.ceil((this.alert.lockUntil - this.now()) / 1000));
  }

  get alertLocked(): boolean {
    return this.alertLockRemainingSec > 0;
  }

  async load(): Promise<void> {
    await Promise.all([
      this.api.guardState().then(state => { this.state = state; }, () => { this.#installError = true; }),
      this.api.blockerStatus().then(status => this.setBlocker(status), () => {}),
    ]);
    this.changed();
  }

  setBlocker(status: BlockerStatus): void {
    const before = this.blocker?.pending[0]?.id;
    this.blocker = status;
    this.#screenDays = this.#screenDays?.map(day => ({
      ...day, sites: visibleScreenSites(day.sites, status.domains),
    }));
    const first = status.pending.find(change => change.effectiveAt > this.now());
    if (this.#nudge && !status.pending.some(change => change.id === this.#nudge?.id)) this.#nudge = undefined;
    if (!first) this.#nextNudge = Infinity;
    else if (first.id !== before) this.#nextNudge = first.requestedAt + nudgeInterval;
  }

  showAlert(alert: GuardAlert): void {
    this.alert = alert;
    this.mode = "alert";
    this.#nudge = undefined;
    this.#notice = "";
    this.#quotePage = 0;
    this.#breathAt = performance.now();
  }

  leave(): void {
    this.alert = undefined;
    this.mode = "dashboard";
    this.#breathAt = null;
    this.#notice = "";
  }

  pollNudge(canShow: boolean): void {
    const now = this.now();
    const enabled = this.options().enabled && this.options().nudgeWhilePending;
    if (this.#nudge && (!canShow || !enabled || now >= this.#nudgeUntil || now >= this.#nudge.effectiveAt)) this.#nudge = undefined;
    if (!enabled || !canShow || this.#nudge || now < this.#nextNudge) return;
    this.#nextNudge = now + nudgeInterval;
    this.#nudge = this.blocker?.pending.find(change => change.effectiveAt > now);
    this.#nudgeUntil = now + nudgeDuration;
  }

  hideNudge(): void { this.#nudge = undefined; }

  refreshScreen(): void {
    if (!this.options().screenTime || this.#screenRequest || this.now() - this.#screenRead < 60_000) return;
    this.#screenRequest = true;
    this.#screenRead = this.now();
    void this.api.screentimeGet(7).then(days => {
      this.#screenDays = days.map(day => ({
        ...day, sites: visibleScreenSites(day.sites, this.blocker?.domains ?? []),
      })).sort((a, b) => b.date.localeCompare(a.date));
      this.#screenError = false;
    }, () => { this.#screenError = true; }).finally(() => {
      this.#screenRequest = false;
      this.changed();
    });
  }

  get assetsReady(): boolean {
    return Boolean(contentMod && plantMod);
  }

  ensureAssets(): Promise<void> {
    if (contentMod && plantMod) return Promise.resolve();
    assetsLoading ??= Promise.all([import("./guard-content"), import("./streak-plant")]).then(([c, p]) => {
      contentMod = c;
      plantMod = p;
      this.changed();
    });
    return assetsLoading;
  }

  #quoted(controls: boolean): string {
    if (!contentMod) {
      void this.ensureAssets();
      return "";
    }
    const quote = contentMod.dailyQuote(this.now(), this.options().quoteKinds, this.#quoteOffset);
    if (!quote) return "";
    const translation = textPages(quote.text, controls ? 108 : 170);
    const n = translation.length;
    const page = Math.min(this.#quotePage, n - 1);
    const sectionButton = (action: string, label: string, symbol: string, disabled: boolean) =>
      `<button type="button" class="minor-button" data-guard-action="${action}" aria-label="${label}" ${disabled ? "disabled" : ""}>${symbol}</button>`;
    const pages = n > 1 ? `<div class="guard-quote-pages">
      ${sectionButton("quote-prev", t("previous_quote_page"), "‹", page === 0)}
      <span>${page + 1}/${n}</span>
      ${sectionButton("quote-more", t("next_quote_page"), "›", page === n - 1)}</div>` : "";
    return `<section class="guard-quotation">
      <header><h2>${th("quote_of_the_day")}</h2><div class="guard-quote-tools">${pages}${controls ? button("quote-next", t("another_quote")) : ""}</div></header>
      ${contentMod.quoteMarkup({ ...quote, text: translation[page] ?? "" })}
    </section>`;
  }

  renderScreen(container: HTMLElement): void {
    this.refreshScreen();
    const markup = this.#screen();
    if (this.#cache.get(container) === markup && container.querySelector(".guard-screentime")) return;
    const action = (document.activeElement as HTMLElement | null)?.dataset.guardAction;
    this.#cache.set(container, markup);
    container.innerHTML = markup;
    if (action === "screen-page") container.querySelector<HTMLElement>('[data-guard-action="screen-page"]')?.focus({ preventScroll: true });
  }

  #screen(): string {
    const date = dateKey(this.now());
    const weekStart = new Date(dayStamp(date) - 6 * dayMs).toISOString().slice(0, 10);
    const { current: today, topApp, busiest, average } = screenSummary(this.#screenDays ?? [], date, weekStart);
    const card = (label: string, value: string, detail = "") =>
      '<div><span>' + label + '</span><strong' + (detail ? ' title="' + escape(detail) + '"' : "") + '>' +
      escape(value) + '</strong>' + (detail ? '<small>' + escape(detail) + '</small>' : "") + '</div>';
    const stats = this.#screenDays ? '<div class="screen-stat-grid">' +
      card(t("today"), duration(today?.totalSec ?? 0)) +
      card(t("most_used"), topApp ? duration(topApp.sec) : "—", topApp?.name) +
      card(t("7_day_average"), duration(average)) +
      card(t("busiest_hour"), busiest < 0 ? "—" : String(busiest).padStart(2, "0") + ":00", busiest < 0 ? "" : t("last_7_days")) +
      '</div>' : "";
    const fallback = this.#screenError ? t("could_not_load_screen_time")
      : this.#screenRequest ? t("loading_screen_time") : t("no_activity_today");
    const page = today ? pageOf(Math.max(today.apps.length, today.sites.length), this.#listPage, 5) : null;
    return `<section class="guard-screentime" aria-label="${th("screen_time")}">
      <header><h2>${th("screen_time")}</h2>${button("screen-page", this.#showHistory ? t("today") : t("view_history"))}</header>
      <div aria-busy="${this.#screenRequest}">
      ${stats}
      ${today ? this.#showHistory && page ? activityLists(today, 5, page.start) + pager(page, "guard-time") : activityLists(today, 3) + hoursMarkup(today, new Date(this.now()).getHours())
        : ""}
      ${this.#showHistory && this.#screenDays?.length ? `<section class="guard-week"><h3>${th("last_7_days")}</h3><ul>${this.#screenDays.map(day =>
        weekDay(day.date, day.totalSec)
      ).join("")}</ul></section>` : ""}</div>
      ${today ? "" : `<p class="guard-empty" role="status">${fallback}</p>`}
    </section>`;
  }

  #dashboard(): string {
    if (!this.state) return `<p class="guard-empty" role="status">${this.#installError ? t("streak_data_unavailable") : t("loading_streak")}</p>`;
    const { streak } = this.state;
    if (!this.#started && streak.days === 0 && streak.resets === 0 && this.state.resistedTotal === 0) {
      return `<form class="guard-setup" data-guard-start><h2>${th("how_many_days_have_you_stayed_clean")}</h2>
        <div><label>${th("number_of_days")} <input name="days" type="number" min="0" max="36500" step="1" value="0"></label>
        <label>${th("or_start_date")} <input name="date" type="date" max="${dateKey(this.now())}"></label></div>
        <button type="submit" class="primary-button" ${this.#busy ? "disabled" : ""}>${th("save_streak_start")}</button></form>`;
    }
    const next = dayAchievements.find(day => day > streak.days);
    const progress = next ? Math.min(1, streak.days / next) : 1;
    return `<div class="guard-overview"><div class="guard-streak-summary">
      <div class="guard-streak-count"><strong>${numberFormat(streak.days)}</strong><span>${th("days_clean")}</span><span>${th("best")} <b>${th("days", { count: streak.bestDays })}</b></span></div>
      <progress value="${progress}" max="1" aria-label="${th("achievement_progress")}"></progress>
      <small>${next ? th("next_achievement", { name: achievementNames[`d${next}` as AchievementId], duration: t("days", { count: next }) }) : t("all_day_milestones_earned")}</small>
      <div class="guard-actions">${button("support", t("im_tempted"), "primary-button")}${button("ask-reset", t("i_relapsed"))}</div>

      ${achievements(this.state)}</div>
      <div class="guard-reflection">${this.#quoted(true)}
        ${plantMod ? plantMod.plantMarkup(streak.days, streak.bestDays, streak.resets > 0, performance.now() - this.#relapseStarted < 900) : ""}
      </div>
      ${this.options().screenTime ? `<div class="streak-screen-line">${icon("chart", 15)}
        <span>${th("screen_time_today")} <strong>${this.#screenDays ? duration(this.#screenDays.find(day => day.date === dateKey(this.now()))?.totalSec ?? 0) : "—"}</strong></span>
        <button type="button" class="minor-button" data-action="streak-screen" aria-label="${th("view_screen_time")}">${th("view")}</button></div>` : ""}
      </div>`;
  }

  #support(): string {
    const alert = this.mode === "alert";
    const autoClosed = Boolean(alert && this.alert?.autoClosed);
    const lockSec = alert ? this.alertLockRemainingSec : 0;
    const locked = lockSec > 0;
    const days = this.state?.streak.days ?? 0;
    const when = this.alert?.at ?? this.now();
    const heading = alert
      ? (locked ? t("access_locked_title") : autoClosed ? t("tab_closed_automatically") : t("pause_for_a_moment"))
      : t("take_a_short_break");
    const maskedPrefix = locked
      ? `${th("access_locked_notice", { seconds: lockSec })} · `
      : autoClosed ? `${th("tab_closed_notice")} · ` : "";
    const closeBtn = button(alert ? "alert-close" : "back", icon("remove", 14), "icon-button")
      .replace("data-guard-action", `aria-label="${th("dismiss_support")}" ${locked ? "disabled " : ""}data-guard-action`);
    const resistBtn = locked
      ? `<button type="button" class="primary-button" data-guard-action="resisted" disabled>${th("wait_seconds", { seconds: lockSec })}</button>`
      : button("resisted", t("im_back_on_track"), "primary-button");
    return `<section class="guard-support" ${alert ? 'role="alert" data-guard-alert' : "data-guard-support"} ${locked ? "data-guard-locked" : ""} aria-labelledby="guard-support-title">
      <header><div><h2 id="guard-support-title" tabindex="-1">${heading}</h2>
      <p class="guard-day-label">${th("streak_day", { count: days })}${alert ? " " + th("keep_it_going") : ""}</p></div>
      ${closeBtn}</header>
      ${alert && this.alert ? `<small class="guard-masked">${maskedPrefix}${escape(this.alert.match.includes("*") ? this.alert.match : "•••")}</small>` : ""}
      <p>${escape(contentMod ? contentMod.encouraging("alert", when) : "")}</p>
      <div class="guard-support-grid"><div class="guard-breath">
        <span class="guard-orb" aria-hidden="true"></span><strong data-breath-phase>${th("breathe_in")}</strong>
        <span>${th("4_in_4_hold_6_out")}</span><span data-breath-count hidden></span>
        ${button("breath", this.#breathAt === null ? t("start_exercise") : t("stop"))}</div>
        ${this.#quoted(false)}</div>
      ${alert ? `<div class="guard-actions">${resistBtn}${autoClosed || locked ? "" : button("close-tab", t("close_tab"))}</div>` : ""}
    </section>`;
  }

  render(container: HTMLElement): void {
    const markup = this.mode === "dashboard" ? this.#dashboard() : this.mode === "confirm"
      ? `<section class="guard-confirm"><h2>${th("start_a_new_streak")}</h2><p>${th("take_a_moment_your_best_streak_is_saved")}</p>
        <div class="guard-actions">${button("back", t("back"))}${button("reset", t("yes_start_over"), "primary-button")}</div></section>` : this.#support();
    const full = `<div data-streak aria-busy="${!this.state && !this.#installError}">${markup}${this.#notice ? `<p class="guard-notice" role="status">${escape(this.#notice)}</p>` : ""}</div>`;
    if (this.#cache.get(container) !== full || !container.firstElementChild?.hasAttribute("data-streak")) {
      const active = container.contains(document.activeElement) ? document.activeElement as HTMLElement : null;
      const selector = active?.dataset.guardAction ? `[data-guard-action="${active.dataset.guardAction}"]` : null;
      container.innerHTML = full;
      this.#cache.set(container, full);
      const plant = container.querySelector<HTMLElement>("[data-plant-stage]");
      if (plant) {
        if (this.#plantStage !== undefined && this.#plantStage !== plant.dataset.plantStage) {
          plant.setAttribute("data-stage-changed", "");
        }
        this.#plantStage = plant.dataset.plantStage;
      }
      if (selector) container.querySelector<HTMLElement>(selector)?.focus({ preventScroll: true });
    }
    const orb = container.querySelector(".guard-orb");
    const label = container.querySelector("[data-breath-phase]");
    if (orb && label) {
      const elapsed = this.#breathAt === null ? 56 : (performance.now() - this.#breathAt) / 1000;
      if (elapsed >= 56 && this.#breathAt !== null) {
        this.#breathAt = null;
        this.changed();
        return;
      }
      const running = elapsed < 56;
      if (orb.hasAttribute("data-breathing") !== running) orb.toggleAttribute("data-breathing", running);
      const phase = elapsed % 14;
      const text = running ? phase < 4 ? t("breathe_in") : phase < 8 ? t("hold") : t("breathe_out") : t("take_it_easy");
      if (label.textContent !== text) label.textContent = text;
      const count = container.querySelector<HTMLElement>("[data-breath-count]")!;
      const remaining = running ? t("breath_seconds_remaining", { count: Math.ceil((phase < 4 ? 4 : phase < 8 ? 8 : 14) - phase) }) : "";
      if (count.hidden === running) count.hidden = !running;
      if (count.textContent !== remaining) count.textContent = remaining;
    }
  }

  renderNudge(slot: HTMLElement): void {
    const pending = this.#nudge;
    if (slot.hidden !== !pending) slot.hidden = !pending;
    if (!pending) return;
    const question = pending.op === "disable" ? t("blocking_ends_in") : t("changes_take_effect_in");
    if (!contentMod) {
      void this.ensureAssets();
      return;
    }
    const quote = contentMod.dailyQuote(this.now(), this.options().quoteKinds);
    const markup = `<div class="guard-nudge-card"><div><strong>${question} <time data-nudge-time></time> ${th("are_you_sure")}</strong>
      <small>${th("streak_day", { count: this.state?.streak.days ?? 0 })} · <span>${escape(quote?.text ?? contentMod.encouraging("pending", this.now()))}</span></small></div>
      ${button("nudge-cancel", t("cancel_change"))} ${button("nudge-hide", icon("remove", 13), "icon-button").replace("data-guard-action", `aria-label="${th("dismiss_reminder")}" data-guard-action`)}</div>`;
    if (this.#cache.get(slot) !== markup) {
      slot.innerHTML = markup;
      this.#cache.set(slot, markup);
    }
    const time = slot.querySelector("time")!;
    const label = countdown(pending.effectiveAt, this.now());
    if (time.textContent !== label) time.textContent = label;
  }

  async start(form: HTMLFormElement): Promise<void> {
    if (this.#busy || !form.reportValidity()) return;
    const days = form.elements.namedItem("days") as HTMLInputElement;
    const date = form.elements.namedItem("date") as HTMLInputElement;
    const at = date.value ? Date.parse(date.value + "T00:00:00") : this.now() - (days.valueAsNumber || 0) * dayMs;
    await this.#run(async () => {
      this.state = await this.api.guardSetStart(at);
      this.#started = true;
      try { localStorage.setItem(setupKey, "yes"); } catch { /* Session fallback. */ }
    }, t("could_not_save_streak_start"));
  }

  async #run(task: () => Promise<void>, failure: string): Promise<void> {
    if (this.#busy) return;
    this.#busy = true;
    this.#notice = "";
    try { await task(); }
    catch { this.#notice = failure; }
    finally { this.#busy = false; this.changed(); }
  }

  async action(action: string): Promise<"close" | "focus" | void> {
    switch (action) {
      case "support":
        this.mode = "support";
        this.#quotePage = 0;
        this.#breathAt = performance.now();
        break;
      case "alert-close":
        if (this.alertLocked) return;
        this.leave();
        return "close";
      case "back": this.leave(); break;
      case "ask-reset": this.mode = "confirm"; break;
      case "quote-next": this.#quoteOffset++; this.#quotePage = 0; break;
      case "quote-prev": this.#quotePage = Math.max(0, this.#quotePage - 1); break;
      case "quote-more": this.#quotePage++; break;
      case "screen-page": this.#showHistory = !this.#showHistory; this.#listPage = 0; break;
      case "breath": this.#breathAt = this.#breathAt === null ? performance.now() : null; break;
      case "reset":
        await this.#run(async () => {
          this.state = await this.api.guardReset();
          this.#relapseStarted = performance.now();
          this.leave();
        }, t("could_not_restart_streak"));
        return;
      case "resisted":
      case "close-tab": {
        const alert = this.alert;
        let closed = false;
        if (!alert) return;
        await this.#run(async () => {
          if (action === "resisted") this.state = await this.api.guardResisted();
          else if (!await this.api.guardCloseTab()) { this.#notice = t("tab_is_no_longer_active_close_it_in_the_browser"); return; }
          if (this.alert === alert) { this.leave(); closed = true; }
        }, action === "resisted" ? t("could_not_save_refocus_choice") : t("could_not_close_tab"));
        if (closed) return "close";
        return;
      }
      case "nudge-hide": this.hideNudge(); break;
      case "nudge-cancel": {
        const id = this.#nudge?.id;
        if (!id) return;
        await this.#run(async () => { this.setBlocker(await this.api.pendingCancel(id)); }, t("could_not_cancel_change"));
        return;
      }
    }
    this.changed();
    if (action === "support" || action === "ask-reset") return "focus";
  }

  page(step: number): void {
    this.#listPage = Math.max(0, this.#listPage + step);
    this.changed();
  }
}
