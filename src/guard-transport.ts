// [Diubah oleh Gemini - 2026-12-01] Buang ./mock-v7 pada build produksi Tauri (__GI_TAURI_BUILD__) tanpa top-level await.
import { COMMANDS } from "./contract";
import type { GuardApi } from "./guard-api";
import { MockGuard } from "./mock-v7";

export function mockGuardFor(clock: (() => number) | undefined): MockGuard | null {
  if (__GI_TAURI_BUILD__ || !clock) return null;
  return new MockGuard(clock, new URLSearchParams(location.search));
}

async function invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  const core = await import("@tauri-apps/api/core");
  return core.invoke(command, args);
}

export const nativeGuard: GuardApi = {
  guardState: () => invoke(COMMANDS.guardState),
  guardSetStart: startAt => invoke(COMMANDS.guardSetStart, { startAt }),
  guardReset: () => invoke(COMMANDS.guardReset),
  guardResisted: () => invoke(COMMANDS.guardResisted),
  guardCloseTab: () => invoke(COMMANDS.guardCloseTab),
  blockerStatus: () => invoke(COMMANDS.blockerStatus),
  blockerInstall: () => invoke(COMMANDS.blockerInstall),
  blockerUninstall: () => invoke(COMMANDS.blockerUninstall),
  blockerSet: change => invoke(COMMANDS.blockerSet, { ...change }),
  pendingCancel: id => invoke(COMMANDS.pendingCancel, { id }),
  screentimeGet: days => invoke(COMMANDS.screentimeGet, { days }),
};
