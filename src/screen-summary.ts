import type { ScreenTimeDay } from "./contract";

export function screenSummary(days: ScreenTimeDay[], today: string, weekStart: string) {
  const week = days.filter(day => day.date >= weekStart && day.date <= today);
  const current = week.find(day => day.date === today);
  const topApp = current?.apps.reduce<ScreenTimeDay["apps"][number] | undefined>(
    (top, app) => app.sec > (top?.sec ?? 0) ? app : top, undefined);
  const hours = Array.from({ length: 24 }, (_, hour) =>
    week.reduce((total, day) => total + (day.hours[hour] ?? 0), 0));
  const busiest = hours.reduce((best, sec, hour) => sec > (hours[best] ?? 0) ? hour : best, -1);
  return {
    current, topApp, busiest,
    average: Math.round(week.reduce((total, day) => total + day.totalSec, 0) / 7),
  };
}

function domainKey(domain: string) {
  return domain.trim().toLowerCase().replace(/\.+$/, "").replace(/^www\.(?=[^.]+\.)/, "");
}

export function visibleScreenSites(sites: ScreenTimeDay["sites"], blocked: readonly string[]) {
  const blockedDomains = blocked.map(domainKey);
  return sites.filter(site => {
    const key = domainKey(site.domain);
    return !site.blocked && !blockedDomains.some(domain => key === domain || key.endsWith("." + domain));
  });
}
