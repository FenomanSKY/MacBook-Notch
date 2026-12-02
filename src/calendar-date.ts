import { clock } from "./format";

const dayFormat = new Map<string, Intl.DateTimeFormat>();

export function localDay(at: number, zone?: string): string {
  const key = zone ?? "";
  let formatter = dayFormat.get(key);
  if (!formatter) {
    formatter = new Intl.DateTimeFormat("sv-SE", { year: "numeric", month: "2-digit", day: "2-digit", timeZone: zone });
    dayFormat.set(key, formatter);
  }
  return formatter.format(at);
}

export const dateTimeInput = (at: number, jakarta = false): string => {
  const date = new Date(at);
  const offset = jakarta ? 420 : -date.getTimezoneOffset();
  return new Date(at + offset * 60_000).toISOString().slice(0, 16);
};

export function parseDateTime(value: string, jakarta = false): number {
  return value ? Date.parse(jakarta ? value + "+07:00" : value) : NaN;
}

// A calendar date is independent of the machine's offset and daylight saving time.
export const dayStamp = (date: string): number => Date.parse(date + "T00:00:00Z");
export const dateLabel = (date: string, options: Intl.DateTimeFormatOptions): string =>
  clock(dayStamp(date), { ...options, timeZone: "UTC" }, false);

export function monthDays(date: string): { offset: number; dates: string[] } {
  const first = new Date(dayStamp(date.slice(0, 7) + "-01"));
  const offset = (first.getUTCDay() + 6) % 7;
  const prefix = first.toISOString().slice(0, 7);
  first.setUTCMonth(first.getUTCMonth() + 1, 0);
  const dates = Array.from({ length: first.getUTCDate() }, (_, index) =>
    prefix + "-" + String(index + 1).padStart(2, "0"));
  return { offset, dates };
}

export function shiftMonth(date: string, step: number): string {
  const month = new Date(dayStamp(date));
  const day = month.getUTCDate();
  month.setUTCDate(1);
  month.setUTCMonth(month.getUTCMonth() + step);
  const first = month.toISOString().slice(0, 10);
  return monthDays(first).dates.slice(0, day).at(-1)!;
}

export const shortDate: Intl.DateTimeFormatOptions = { weekday: "long", day: "numeric", month: "short" };
export const longDate: Intl.DateTimeFormatOptions = { weekday: "long", day: "numeric", month: "long", year: "numeric" };
