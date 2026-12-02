import { t, th } from "./i18n";
import { localDay } from "./calendar-date";
import { icon } from "./icons";
import { Chime } from "./chime";
import { clamp, textTime } from "./format";
import type { Preferences } from "./preferences";

type Mode = "timer" | "stopwatch" | "pomodoro";
type Phase = "work" | "shortBreak" | "longBreak";
type Status = "ready" | "running" | "paused" | "done";
type State = { mode: Mode; phase: Phase; status: Status; cycle: number; timerMin: number;
  duration: number; value: number; startedAt: number };
const modes: Record<Mode, string> = { get timer() { return t("timer"); }, get stopwatch() { return t("stopwatch"); }, get pomodoro() { return t("pomodoro"); } };
const phases: Record<Phase, string> = { get work() { return t("focus"); }, get shortBreak() { return t("short_break"); }, get longBreak() { return t("long_break"); } };
const minute = 60000;
const storage = "glass-island:focus-v4";

export class Focus {
  #state: State = { mode: "pomodoro", phase: "work", status: "ready", cycle: 0,
    timerMin: 25, duration: 25 * minute, value: 0, startedAt: 0 };
  #sound = new Chime();
  #days: Record<string, number> = {};

  constructor(private config: () => Preferences["timer"], private completed: (title: string, body: string) => void, private zone?: string) {
    try {
      const stored = JSON.parse(localStorage.getItem(storage) ?? "null") as (State & { days?: Record<string, number> }) | null;
      if (stored && Object.hasOwn(modes, stored.mode) && Object.hasOwn(phases, stored.phase)
        && ["ready", "running", "paused", "done"].includes(stored.status)
        && [stored.cycle, stored.timerMin, stored.duration, stored.value, stored.startedAt].every(n => Number.isFinite(n) && n >= 0)
        && stored.timerMin >= 1 && stored.timerMin <= 1440) {
        const { days, ...state } = stored;
        this.#state = state;
        this.#days = Object.fromEntries(Object.entries(days ?? {}).filter(([date, count]) =>
          /^\d{4}-\d{2}-\d{2}$/.test(date) && Number.isSafeInteger(count) && count > 0));
      }
    } catch { /* Storage may be unavailable. */ }
  }

  #save(): void {
    try { localStorage.setItem(storage, JSON.stringify({ ...this.#state, days: this.#days })); } catch { /* Keep the session in memory. */ }
  }

  sessions(): Readonly<Record<string, number>> { return this.#days; }

  #completeSession(at: number): void {
    const date = localDay(at, this.zone);
    this.#days[date] = (this.#days[date] ?? 0) + 1;
    const oldest = Object.keys(this.#days).sort().slice(0, -366);
    for (const day of oldest) delete this.#days[day];
  }

  #duration(): number {
    const { mode, phase, timerMin } = this.#state;
    return mode === "timer" ? timerMin * minute : mode === "stopwatch" ? 0 : this.config()[
      phase === "work" ? "workMin" : phase === "shortBreak" ? "shortBreakMin" : "longBreakMin"
    ] * minute;
  }

  #elapsed(now: number): number {
    const { status, value, startedAt } = this.#state;
    return value + (status === "running" ? Math.max(0, now - startedAt) : 0);
  }

  get running(): boolean { return this.#state.status === "running"; }
  get working(): boolean { return this.running && this.#state.phase === "work"; }

  display(now: number): { text: string; progress: number; ringOffset: number; running: boolean } {
    const { mode, status, duration } = this.#state;
    const elapsed = this.#elapsed(now);
    const total = status === "ready" ? this.#duration() : duration;
    const seconds = mode === "stopwatch" ? Math.floor(elapsed / 1000) : Math.ceil(Math.max(0, total - elapsed) / 1000);
    const progress = mode === "stopwatch" ? seconds % 60 / 60 : clamp(1 - seconds * 1000 / Math.max(1000, total), 0, 1);
    return { text: textTime(seconds * 1000).padStart(5, "0"), progress, ringOffset: mode === "stopwatch" ? 1 - progress : progress, running: this.running };
  }

  action(action: string, now: number, custom?: number): boolean {
    const state = this.#state;
    if (action.startsWith("mode:")) {
      const mode = action.slice(5) as Mode;
      if (!Object.hasOwn(modes, mode) || mode === state.mode) return false;
      Object.assign(state, { mode, phase: "work", cycle: 0, status: "ready", value: 0 });
    } else if (action === "quick-25") {
      Object.assign(state, { mode: "timer", phase: "work", cycle: 0, status: "ready", timerMin: 25, value: 0 });
      return this.action("toggle", now);
    } else if (action.startsWith("phase:")) {
      const phase = action.slice(6);
      if (state.mode !== "pomodoro" || (phase !== "work" && phase !== "shortBreak") || this.running) return false;
      Object.assign(state, { phase, status: "ready", value: 0 });
    } else if (action.startsWith("preset:") || action === "custom") {
      const value = action === "custom" ? custom : Number(action.slice(7));
      if (state.mode !== "timer" || value === undefined || !Number.isInteger(value) || value < 1 || value > 1440) return false;
      Object.assign(state, { timerMin: value, status: "ready", value: 0 });
    } else if (action === "reset") {
      Object.assign(state, { phase: "work", cycle: 0, status: "ready", value: 0 });
    } else if (action === "toggle") {
      if (this.running) Object.assign(state, { value: this.#elapsed(now), status: "paused" });
      else {
        if (state.status !== "paused") Object.assign(state, { duration: this.#duration(), value: 0 });
        Object.assign(state, { startedAt: now, status: "running" });
        if (this.config().sound) this.#sound.arm();
      }
    } else return false;
    this.#save();
    return true;
  }

  tick(now: number): boolean {
    const state = this.#state;
    if (!this.running || state.mode === "stopwatch" || this.#elapsed(now) < state.duration) return false;
    if (state.phase === "work") this.#completeSession(state.startedAt + Math.max(0, state.duration - state.value));
    if (state.mode === "timer") {
      Object.assign(state, { value: state.duration, status: "done" });
      this.completed(t("timer_finished"), "");
    } else {
      const ended = state.phase;
      if (ended === "work") {
        state.cycle++;
        state.phase = state.cycle >= this.config().cyclesBeforeLong ? "longBreak" : "shortBreak";
      } else {
        if (ended === "longBreak") state.cycle = 0;
        state.phase = "work";
      }
      const auto = this.config().autoStartNext;
      Object.assign(state, { value: 0, startedAt: now, duration: this.#duration(), status: auto ? "running" : "ready" });
      this.completed(t("phase_finished", { phase: phases[ended] }), t(auto ? "phase_started" : "phase_ready", { phase: phases[state.phase] }));
    }
    this.#save();
    if (this.config().sound) this.#sound.play();
    return true;
  }

  seed(mode: "timer" | "pomodoro", now: number): void {
    Object.assign(this.#state, { mode, phase: mode === "timer" ? "work" : "shortBreak",
      cycle: mode === "timer" ? 0 : 2, timerMin: 25, startedAt: now, status: "running" });
    Object.assign(this.#state, { duration: this.#duration(), value: (mode === "timer" ? 7 : 2) * minute });
  }

  markup(now: number): string {
    const { mode, phase, status, cycle, timerMin } = this.#state;
    const display = this.display(now);
    const caption = mode === "pomodoro" ? t("cycle", { phase: phases[phase], current: Math.min(this.config().cyclesBeforeLong, cycle + Number(phase === "work")), total: this.config().cyclesBeforeLong })
      : status === "done" ? t("done") : status === "paused" ? t("paused") : modes[mode];
    const label = this.running ? t("pause") : status === "paused" ? t("resume") : t("start");
    const sessions = this.#days[localDay(now, this.zone)] ?? 0;
    const target = this.config().cyclesBeforeLong;
    const phasesMarkup = mode === "pomodoro" ? `<div class="focus-segments" role="group" aria-label="${th("pomodoro_phase")}">` +
      '<button type="button" data-focus="phase:work" aria-pressed="' + (phase === "work") + '"' +
      (this.running ? " disabled" : "") + '>' + th("focus") + ' ' + this.config().workMin + '</button>' +
      '<button type="button" data-focus="phase:shortBreak" aria-pressed="' + (phase !== "work") + '"' +
      (this.running ? " disabled" : "") + '>' + th("short_pause") + ' ' + (phase === "longBreak" ? this.config().longBreakMin : this.config().shortBreakMin) +
      '</button></div>' : "";
    return '<div class="focus-panel">' +
      `<nav class="mode-switch" aria-label="${th("focus_mode")}">` + Object.entries(modes).map(([key, name]) =>
        '<button type="button" data-focus="mode:' + key + '" aria-pressed="' + (key === mode) + '">' + name + '</button>').join("") + '</nav>' +
      '<div class="focus-readout"><div class="focus-ring"><svg viewBox="0 0 120 120" aria-hidden="true">' +
      '<circle cx="60" cy="60" r="54"/><circle data-focus-ring cx="60" cy="60" r="54" pathLength="1" stroke-dasharray="1" stroke-dashoffset="' +
      display.ringOffset + '"/></svg><output data-focus-time aria-live="off">' + display.text +
      '</output></div><p>' + caption + '</p></div>' + phasesMarkup +
      (mode === "timer" ? `<form class="focus-durations" data-focus-custom><div aria-label="${th("presets")}">` +
        [5, 10, 25].map(n => '<button type="button" class="minor-button" data-focus="preset:' + n +
          '" aria-pressed="' + (timerMin === n) + '">' + th("minutes", { count: n }) + '</button>').join("") +
        `</div><label><span>${th("custom")}</span><input name="minutes" type="number" min="1" max="1440" required value="` +
        timerMin + `"><span class="sr-only">${th("min")}</span></label><button class="minor-button" type="submit">${th("apply")}</button></form>` : '') +
      '<div class="focus-controls"><button type="button" class="primary-button" data-focus="toggle">' + label +
      `</button><button type="button" class="icon-button focus-reset" data-focus="reset" aria-label="${th("reset_timer")}" title="${th("reset_timer")}">` + icon("reset", 19) + '</button></div>' +
      `<div class="focus-sessions" aria-label="${th("sessions_done", { count: sessions })}"><span>${th("sessions_today")}</span>` +
      Array.from({ length: target }, (_, i) => '<i aria-hidden="true"' + (i < sessions ? " data-done" : "") + "></i>").join("") +
      (sessions > target ? " +" + (sessions - target) : "") + "</div></div>";
  }
}
