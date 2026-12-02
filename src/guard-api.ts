import type { AchievementId, BlockerSetArgs, BlockerStatus, GuardAlert, GuardState, ScreenTimeDay } from "./contract";

export type GuardEvents = {
  guardState: GuardState;
  guardAchievement: { id: AchievementId; unlockedAt: number };
  guardAlert: GuardAlert;
  guardBlocker: BlockerStatus;
};
export type GuardReceive = <K extends keyof GuardEvents>(key: K, value: GuardEvents[K]) => void;

export interface GuardApi {
  guardState(): Promise<GuardState>;
  guardSetStart(startAt: number): Promise<GuardState>;
  guardReset(): Promise<GuardState>;
  guardResisted(): Promise<GuardState>;
  guardCloseTab(): Promise<boolean>;
  blockerStatus(): Promise<BlockerStatus>;
  blockerInstall(): Promise<BlockerStatus>;
  blockerUninstall(): Promise<BlockerStatus>;
  blockerSet(change: BlockerSetArgs): Promise<BlockerStatus>;
  pendingCancel(id: string): Promise<BlockerStatus>;
  screentimeGet(days: number): Promise<ScreenTimeDay[]>;
}
