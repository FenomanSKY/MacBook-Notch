import { t, th } from "./i18n";
import type { BlockerStatus, PendingChange, StrictMode } from "./contract";
import type { GuardApi } from "./guard-api";
import { escape } from "./format";
// [Diubah oleh Gemini - 2026-12-01] Impor countdown dari guard-meta + kontrol aturan ketat 3 tingkat (Peringatan | Tutup paksa | Kunci akses; turun level pending 10 menit).
import { countdown } from "./guard-meta";
import { pageOf, pager } from "./paging";

const actions = { get disable() { return t("turn_off_blocking"); }, get remove_domain() { return t("remove_domain"); }, get remove_keyword() { return t("remove_keyword"); },
  get default_off() { return t("turn_off_default_list"); }, get auto_close_off() { return t("turn_off_auto_close_tab"); }, get lower_strictness() { return t("lower_strictness"); }, get uninstall() { return t("uninstall_blocker"); } };
const modeRank: Record<StrictMode, number> = { warn: 0, force_close: 1, lock: 2 };
const modeLabel = (mode: StrictMode): string => mode === "lock" ? t("mode_lock") : mode === "force_close" ? t("mode_force_close") : t("mode_warn");
const effectiveMode = (status: BlockerStatus): StrictMode => status.strictMode ?? ((status.autoCloseTab ?? true) ? "force_close" : "warn");
const tabs = { get status() { return t("status"); }, get domains() { return t("domains"); }, get keywords() { return t("keywords"); }, get pending() { return t("pending"); } };
type Tab = keyof typeof tabs;
type Action = { label: string; run: () => Promise<BlockerStatus> };
const button = (key: string, label: string, attrs = "") =>
  `<button type="button" class="minor-button" data-blocker-action="${key}" ${attrs}>${label}</button>`;

export function bindBlocker(container: HTMLElement, api: GuardApi, getStatus: () => BlockerStatus | undefined,
  update: (status: BlockerStatus) => void, now: () => number, installing: (pending: boolean) => void): () => void {
  let tab: Tab = "status";
  let index = 0;
  let busy = false;
  let decision: Action | undefined;
  let notice = "";
  let drawn = "";
  const pendingValue = (change: PendingChange) => change.op === "lower_strictness" && change.value
    ? modeLabel(change.value as StrictMode) : (change.value ?? "");
  const renderPending = (change: PendingChange) => {
    const val = pendingValue(change);
    return `<li><span title="${escape(val)}">${actions[change.op]}${val ? " " + escape(val) : ""}</span>
    <time data-guard-countdown="${change.effectiveAt}"></time>${button("cancel", t("cancel_change"), `data-id="${escape(change.id)}"`)}</li>`;
  };

  function render(): void {
    if (!container.isConnected) return;
    const status = getStatus();
    let content = `<p>${th("blocker_status_unavailable")}</p>`;
    if (status && tab === "status") {
      const mode = effectiveMode(status);
      content = `<div class="blocker-status"><strong>${status.helperInstalled ? t("installed") : t("not_installed")}</strong>
        <span>${status.enabled ? t("on") : t("off")}</span><span>${status.applied ? t("hosts_file_verified") : t("hosts_file_unverified")}</span></div>
        <div class="guard-actions">${status.helperInstalled
          ? button("enabled", status.enabled ? t("turn_off_blocking") : t("turn_on_blocking"), `role="switch" aria-label="${th("blocking_enabled")}" aria-checked="${status.enabled}"`) + button("uninstall", t("uninstall_blocker"))
          : button("install", t("install_blocker_requires_admin_once"))}</div>
        <div class="blocker-status"><span>${th("default_domains", { count: status.defaultCount })}</span>
          ${button("default", status.defaultList ? t("disable_list") : t("enable_list"), `role="switch" aria-label="${th("default_list_enabled")}" aria-checked="${status.defaultList}"`)}</div>
        <div class="blocker-status"><span>${th("strict_action")}</span>
          <div class="blocker-modes" role="radiogroup" aria-label="${th("strict_action")}">
            ${(["warn", "force_close", "lock"] as const).map(item =>
              button("mode", modeLabel(item), `data-mode="${item}" role="radio" aria-checked="${mode === item}"`)
            ).join("")}
          </div></div>
        ${status.dohWarning.includes("firefox") ? `<p class="guard-notice">${th("turn_off_dns_over_https_in_firefox_to_apply_blocking")}</p>` : ""}`;
    } else if (status && tab !== "status") {
      const entries = status[tab];
      const page = pageOf(entries.length, index, 3);
      index = page.index;
      if (tab === "pending") {
        content = entries.length ? `<ul class="blocker-entries">${status.pending.slice(page.start, page.end).map(renderPending).join("")}</ul>`
          : `<p>${th("no_pending_changes")}</p>`;
      } else {
        content = `<div class="blocker-add"><input data-blocker-input aria-label="${th(tab === "domains" ? "add_domain" : "add_keyword")}" placeholder="${tab === "domains" ? "example.com" : t("keywords")}" maxlength="253">
          ${button("add", t("add"))}</div>
          ${entries.length ? `<ul class="blocker-entries">${status[tab].slice(page.start, page.end).map(value =>
            `<li><span title="${escape(value)}">${escape(value)}</span>${button("remove", t("delete"), `data-value="${escape(value)}" aria-label="${th("remove_named", { name: value })}"`)}</li>`
          ).join("")}</ul>` : `<p>${th(tab === "domains" ? "no_domains" : "no_keywords")}</p>`}`;
      }
      content += pager(page, "guard-blocker");
    }

    const markup = `<h2>${th("blocker")}</h2><nav class="blocker-tabs" aria-label="${th("blocker_sections")}">
      ${Object.entries(tabs).map(([key, label]) => button("tab", label + (key === "pending" && status?.pending.length ? ` (${status.pending.length})` : ""),
        `data-blocker-tab="${key}" ${tab === key ? 'aria-current="true"' : ""}`)).join("")}</nav>
      ${decision ? `<div class="blocker-confirm"><strong>${escape(decision.label)}</strong>
        <p>${th("changes_take_effect_after_10_minutes_you_can_cancel_them_while_you_wait")}</p>
        <div class="guard-actions">${button("back", t("back"))}${button("confirm", t("schedule"))}</div></div>` : content}
      ${notice ? `<p class="guard-notice" role="status">${escape(notice)}</p>` : ""}`;
    if (drawn !== markup) {
      const field = container.querySelector<HTMLInputElement>("[data-blocker-input]");
      const value = field?.value;
      const wasField = document.activeElement === field;
      const focused = container.contains(document.activeElement) ? document.activeElement as HTMLElement : null;
      const key = focused?.dataset.blockerAction;
      container.innerHTML = markup;
      drawn = markup;
      const next = container.querySelector<HTMLInputElement>("[data-blocker-input]");
      if (next && value) next.value = value;
      if (wasField) next?.focus({ preventScroll: true });
      if (key) {
        const selector = key === "tab" ? `[data-blocker-tab="${tab}"]` : `[data-blocker-action="${key}"]`;
        (container.querySelector<HTMLElement>(selector) ?? container.querySelector<HTMLElement>('[aria-current="true"]'))?.focus({ preventScroll: true });
      }
    }
    if (container.closest<HTMLElement>("[data-section]")?.hidden) return;
    for (const item of container.querySelectorAll<HTMLElement>("[data-guard-countdown]")) {
      const value = countdown(Number(item.dataset.guardCountdown), now());
      if (item.textContent !== value) item.textContent = value;
    }
  }

  async function perform(run: () => Promise<BlockerStatus>): Promise<void> {
    if (busy) return;
    busy = true;
    notice = "";
    try {
      const status = await run();
      update(status);
      notice = status.pending.length ? t("pending_changes_can_be_canceled") : "";
    } catch (error) {
      notice = String(error).includes("uac_denied") ? t("admin_access_denied_choose_install_blocker_to_try_again")
        : String(error).toLowerCase().includes("domain") ? t("check_the_domain_name")
        : t("could_not_update_blocker");
    } finally {
      busy = false;
      render();
    }
  }

  container.addEventListener("click", event => {
    const target = (event.target as Element).closest<HTMLButtonElement>("button:not(:disabled)");
    if (!target || busy) return;
    const status = getStatus();
    if (target.dataset.page === "guard-blocker") { index += Number(target.dataset.step); render(); return; }
    const action = target.dataset.blockerAction;
    if (action === "tab") {
      tab = target.dataset.blockerTab as Tab;
      index = 0;
      notice = "";
      decision = undefined;
    } else if (status) {
      if (action === "install") void perform(async () => {
        installing(true);
        try { return await api.blockerInstall(); } finally { installing(false); }
      });
      if (action === "enabled") {
        if (status.enabled) decision = { label: actions.disable, run: () => api.blockerSet({ enabled: false }) };
        else void perform(() => api.blockerSet({ enabled: true }));
      }
      if (action === "default") {
        if (status.defaultList) decision = { label: actions.default_off, run: () => api.blockerSet({ defaultList: false }) };
        else void perform(() => api.blockerSet({ defaultList: true }));
      }
      if (action === "mode" && target.dataset.mode) {
        const next = target.dataset.mode as StrictMode;
        const current = effectiveMode(status);
        if (next !== current) {
          if (modeRank[next] < modeRank[current]) {
            decision = { label: `${actions.lower_strictness} ${modeLabel(next)}`, run: () => api.blockerSet({ strictMode: next }) };
          } else {
            void perform(() => api.blockerSet({ strictMode: next }));
          }
        }
      }
      if (action === "uninstall") decision = { label: actions.uninstall, run: () => api.blockerUninstall() };
      if (action === "cancel" && target.dataset.id) void perform(() => api.pendingCancel(target.dataset.id!));
      if (action === "remove" && target.dataset.value) {
        const value = target.dataset.value;
        const change = tab === "domains" ? { removeDomains: [value] } : { removeKeywords: [value] };
        decision = { label: t("remove_value", { value }), run: () => api.blockerSet(change) };
      }
      if (action === "add") {
        const input = container.querySelector<HTMLInputElement>("[data-blocker-input]")!;
        const value = input.value.trim();
        if (!value) { input.focus(); return; }
        const change = tab === "domains" ? { addDomains: [value] } : { addKeywords: [value] };
        void perform(async () => {
          const result = await api.blockerSet(change);
          const current = container.querySelector<HTMLInputElement>("[data-blocker-input]");
          if (current?.value.trim() === value) current.value = "";
          return result;
        });
      }
      if (action === "confirm" && decision) {
        const { run } = decision;
        decision = undefined;
        tab = "pending";
        index = 0;
        void perform(run);
      }
      if (action === "back") decision = undefined;
    }
    render();
  });
  container.addEventListener("keydown", event => {
    if (event.key !== "Enter" || !(event.target as HTMLElement)?.matches("[data-blocker-input]")) return;
    event.preventDefault();
    container.querySelector<HTMLButtonElement>('[data-blocker-action="add"]')?.click();
  });
  render();
  return render;
}
