// [Diubah oleh Gemini - 2026-11-29] Dipindahkan dari src/v6/preferences.ts untuk menyatukan satu sumber kebenaran di src/.
import type { Settings } from "./contract";

type PreferenceKey = "network" | "timer" | "reminders" | "shelf" | "notes" | "launcher";
export type Preferences = { [K in PreferenceKey]-?: NonNullable<Settings[K]> } & {
  notifications: Required<NonNullable<Settings["notifications"]>>;
};

const defaults: Preferences = {
  network: { enabled: true, showSsid: true },
  notifications: { enabled: true, hideWindowsBanners: true, showBody: true, mutedApps: [], durationSec: 6, bloom: true, bloomColor: "app", bloomIntensity: .7, appColors: {} },
  timer: { workMin: 25, shortBreakMin: 5, longBreakMin: 15, cyclesBeforeLong: 4, autoStartNext: false, sound: true },
  reminders: { eyeEnabled: true, eyeEveryMin: 20, waterEnabled: false, waterEveryMin: 60,
    prayerEnabled: true, prayerMethod: "kemenag", prayerAlertMin: 5 },
  shelf: { maxItems: 20 },
  launcher: { enabled: true, apps: [], maxApps: 8, showTasks: true },
  notes: { enabled: true, reminderSound: true, snoozeMin: 10 },
};

export function preferences(settings: Partial<Settings>): Preferences {
  const launcher = { ...defaults.launcher, ...settings.launcher };
  launcher.maxApps = Number.isFinite(launcher.maxApps) ? Math.max(0, Math.min(8, Math.floor(launcher.maxApps))) : 8;
  launcher.apps = [...new Set(launcher.apps)].slice(0, launcher.maxApps);
  return {
    launcher,
    network: { ...defaults.network, ...settings.network },
    notifications: { ...defaults.notifications, ...settings.notifications },
    timer: { ...defaults.timer, ...settings.timer },
    reminders: { ...defaults.reminders, ...settings.reminders },
    shelf: { ...defaults.shelf, ...settings.shelf },
    notes: { ...defaults.notes, ...settings.notes },
  };
}

export function appKey(name: string): string { return name.trim().toLocaleLowerCase("id-ID"); }
