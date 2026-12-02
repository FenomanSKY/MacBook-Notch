import { ACHIEVEMENTS, type BlockerSetArgs, type BlockerStatus, type GuardAlert, type GuardState, type PendingOp, type ScreenTimeDay } from "./contract";
// [Diubah oleh Gemini - 2026-12-01] Impor dayMs & dateKey dari guard-meta.
import { dayMs, dateKey } from "./guard-meta";
import type { GuardApi, GuardReceive } from "./guard-api";

export class MockGuard implements GuardApi {
  #state: GuardState;
  #blocker: BlockerStatus;
  #receive?: GuardReceive;
  #lastAlert = false;
  #id = 0;
  #offset = 0;
  #fixtureDays?: number;

  constructor(private clock: () => number, private params: URLSearchParams) {
    const seeded = params.get("guard") !== "new";
    const now = this.now();
    if (seeded && params.has("plantDays")) this.#fixtureDays = Number(params.get("plantDays"));
    const fixtureDays = this.#fixtureDays ?? 12;
    this.#state = {
      streak: { startAt: seeded ? now - dayMs * fixtureDays : 0, days: seeded ? fixtureDays : 0, bestDays: seeded ? 40 : 0, resets: 0, lastResetAt: null },
      achievements: ACHIEVEMENTS.map(id => ({ id, unlockedAt: seeded && /^(d1|d3|d7|r1)$/.test(id) ? now - dayMs : null })),
      resistedToday: seeded ? 2 : 0, resistedTotal: seeded ? 5 : 0,
    };
    this.#blocker = { helperInstalled: !params.has("guardUninstalled"), enabled: !params.has("guardUninstalled"),
      applied: !params.has("guardUninstalled"), defaultList: true, defaultCount: 412, autoCloseTab: true, strictMode: "force_close",
      domains: ["example.com", "example.org"], keywords: ["contoh"], pending: [], dohWarning: params.has("doh") ? ["firefox"] : [] };
    if (params.has("guardPending")) this.#queue("disable");
  }

  now = (): number => this.clock() + this.#offset;

  options(fallback: import("./contract").Settings["guard"]): typeof fallback {
    if (fallback) return fallback;
    try { return JSON.parse(localStorage.getItem("gi.mock.guard-options") ?? "null") ?? fallback; }
    catch { return fallback; }
  }

  saveOptions(options: import("./contract").Settings["guard"]): void {
    try { localStorage.setItem("gi.mock.guard-options", JSON.stringify(options)); } catch { /* Session fallback. */ }
  }

  connect(receive: GuardReceive): void {
    this.#receive = receive;
    if (!this.params.has("diagnostics")) return;
    window.addEventListener("glass-island:mock-guard-alert", event => {
      this.#lastAlert = true;
      this.#receive?.("guardAlert", (event as CustomEvent<GuardAlert>).detail);
    });
    window.addEventListener("glass-island:mock-guard-clock", event => {
      this.#offset += Number((event as CustomEvent<number>).detail);
      this.#updateState();
      this.#settlePending();
    });
  }

  #updateState(): GuardState {
    const now = this.now();
    const { streak } = this.#state;
    if (this.#fixtureDays !== undefined) {
      streak.startAt = now - dayMs * (this.#fixtureDays + .5);
      this.#fixtureDays = undefined;
    }
    streak.days = streak.startAt ? Math.max(0, Math.floor((now - streak.startAt) / dayMs)) : 0;
    const brokeRecord = streak.days > streak.bestDays;
    streak.bestDays = Math.max(streak.bestDays, streak.days);
    for (const item of this.#state.achievements) {
      const [kind, threshold] = [item.id[0], Number(item.id.slice(1))];
      if (item.unlockedAt === null && (kind === "d" && streak.days >= threshold
        || kind === "r" && this.#state.resistedTotal >= threshold || item.id === "best" && brokeRecord)) {
        item.unlockedAt = now;
        this.#receive?.("guardAchievement", { id: item.id, unlockedAt: now });
      }
    }
    const data = structuredClone(this.#state);
    this.#receive?.("guardState", data);
    return data;
  }

  #queue(op: PendingOp, value: string | null = null): void {
    if (this.#blocker.pending.some(change => change.op === op && change.value === value)) return;
    const now = this.now();
    this.#blocker.pending.push({ id: "mock-" + ++this.#id, op, value, requestedAt: now, effectiveAt: now + 600_000 });
  }

  #settlePending(): BlockerStatus {
    const blocker = this.#blocker;
    const now = this.now();
    blocker.pending = blocker.pending.filter(change => {
      if (change.effectiveAt > now) return true;
      if (change.op === "disable" || change.op === "uninstall") blocker.enabled = blocker.applied = false;
      if (change.op === "uninstall") blocker.helperInstalled = false;
      if (change.op === "default_off") blocker.defaultList = false;
      if (change.op === "auto_close_off") { blocker.autoCloseTab = false; blocker.strictMode = "warn"; }
      if (change.op === "lower_strictness" && change.value) {
        blocker.strictMode = change.value as NonNullable<BlockerStatus["strictMode"]>;
        blocker.autoCloseTab = blocker.strictMode !== "warn";
      }
      if (change.op === "remove_domain") blocker.domains = blocker.domains.filter(item => item !== change.value);
      if (change.op === "remove_keyword") blocker.keywords = blocker.keywords.filter(item => item !== change.value);
      return false;
    });
    const data = structuredClone(blocker);
    this.#receive?.("guardBlocker", data);
    return data;
  }

  async guardState() { return this.#updateState(); }
  async guardSetStart(startAt: number) {
    if (!Number.isFinite(startAt) || startAt > this.now() || startAt <= 0) throw new Error("Tanggal mulai tidak valid");
    this.#state.streak.startAt = startAt;
    return this.#updateState();
  }
  async guardReset() {
    const now = this.now();
    Object.assign(this.#state.streak, { startAt: now, resets: this.#state.streak.resets + 1, lastResetAt: now });
    return this.#updateState();
  }
  async guardResisted() {
    this.#state.resistedToday++;
    this.#state.resistedTotal++;
    return this.#updateState();
  }
  async guardCloseTab() {
    const wasForeground = this.#lastAlert;
    this.#lastAlert = false;
    return wasForeground && !this.params.has("guardCloseFails");
  }
  pollBlocker(): void {
    if (this.#blocker.pending.some(change => change.effectiveAt <= this.now())) this.#settlePending();
  }
  async blockerStatus() { return this.#settlePending(); }
  async blockerInstall() {
    if (this.params.has("uacDenied")) throw "uac_denied";
    this.#blocker.helperInstalled = true;
    return this.#settlePending();
  }
  async blockerUninstall() {
    this.#queue("uninstall");
    return this.#settlePending();
  }
  async blockerSet(change: BlockerSetArgs) {
    const domains = (change.addDomains ?? []).map(item => item.toLowerCase().trim());
    if (domains.some(domain => !/^(?:[a-z0-9-]+\.)+[a-z][a-z0-9-]*$/.test(domain))) throw new Error("Domain tidak valid");
    this.#blocker.domains = [...new Set([...this.#blocker.domains, ...domains])];
    this.#blocker.keywords = [...new Set([...this.#blocker.keywords, ...(change.addKeywords ?? []).map(item => item.trim().toLowerCase()).filter(Boolean)])];
    if (change.enabled === true) this.#blocker.enabled = this.#blocker.applied = this.#blocker.helperInstalled;
    if (change.enabled === false) this.#queue("disable");
    if (change.defaultList === true) this.#blocker.defaultList = true;
    if (change.defaultList === false) this.#queue("default_off");
    const modeRank = { warn: 0, force_close: 1, lock: 2 } as const;
    const targetMode = change.strictMode ?? (change.autoCloseTab === undefined ? undefined : (change.autoCloseTab ? "force_close" : "warn"));
    if (targetMode) {
      const current = this.#blocker.strictMode ?? "force_close";
      this.#blocker.pending = this.#blocker.pending.filter(item => item.op !== "auto_close_off" && item.op !== "lower_strictness");
      if (modeRank[targetMode] >= modeRank[current]) {
        this.#blocker.strictMode = targetMode;
        this.#blocker.autoCloseTab = targetMode !== "warn";
      } else {
        this.#queue("lower_strictness", targetMode);
      }
    }
    for (const value of change.removeDomains ?? []) this.#queue("remove_domain", value);
    for (const value of change.removeKeywords ?? []) this.#queue("remove_keyword", value);
    return this.#settlePending();
  }
  async pendingCancel(id: string) {
    this.#blocker.pending = this.#blocker.pending.filter(change => change.id !== id);
    return this.#settlePending();
  }
  async screentimeGet(days: number): Promise<ScreenTimeDay[]> {
    const apps: ScreenTimeDay["apps"] = [
      { exe: "code.exe", name: "Visual Studio Code", icon: null, sec: 4710 },
      { exe: "chrome.exe", name: "Google Chrome", icon: null, sec: 3650 },
      { exe: "explorer.exe", name: "File Explorer", icon: null, sec: 980 },
      { exe: "terminal.exe", name: "Terminal", icon: null, sec: 820 },
      { exe: "notepad.exe", name: "Notepad", icon: null, sec: 390 },
    ];
    const sites: ScreenTimeDay["sites"] = [
      { domain: "docs.example", sec: 1540, blocked: false }, { domain: "journal.example", sec: 890, blocked: false },
      { domain: "example.com", sec: 420, blocked: true }, { domain: "forum.example", sec: 340, blocked: false },
      { domain: "calendar.example", sec: 240, blocked: false },
    ];
    return Array.from({ length: days }, (_, i) => ({
      date: dateKey(this.now() - i * dayMs), totalSec: 10550 - i * 361, idleExcluded: true, apps, sites,
      hours: Array.from({ length: 24 }, (_, hour) => hour < 7 || hour > 16 ? 0 : (hour * 973 + i * 123) % 2110 + 240),
    }));
  }
}
