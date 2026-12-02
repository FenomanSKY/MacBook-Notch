// [Diubah oleh Gemini - 2026-12-01] Re-ekspor helper ringan dari guard-meta agar quotes.json & encouragement.json hanya dimuat saat Streak dibutuhkan.
import { currentLanguage, t, type MessageKey } from "./i18n";
import type { Quote, QuoteKind } from "./contract";
import quotes from "./data/quotes.json";
import encouragement from "./data/encouragement.json";
import { escape } from "./format";
import { dateKey, dayMs } from "./guard-meta";

export { achievementNames, countdown, dateKey, dayAchievements, dayMs, duration } from "./guard-meta";

const epochDay = Date.UTC(2026, 0, 1) / dayMs;

// "QS. An-Nur [24]: 30" -> "Qur'an 24:30 (An-Nur)" di luar Bahasa Indonesia.
const quoteSource = (quote: Quote): string => quote.kind !== "ayat" || currentLanguage() === "id" ? quote.source
  : quote.source.replace(/^QS\. (.+) \[(\d+)\]: (.+)$/, "Qur'an $2:$3 ($1)");

export function dailyQuote(at: number, kinds: QuoteKind[], offset = 0): Quote | undefined {
  const pool = (quotes as Quote[]).filter(quote => kinds.includes(quote.kind));
  if (!pool.length) return;
  const day = Date.parse(dateKey(at) + "T00:00:00Z") / dayMs;
  const index = day - epochDay + offset;
  const quote = pool[((index % pool.length) + pool.length) % pool.length];
  // [Claude 2026-11-30] Ayat ikut bahasa UI: en = Pickthall (1930, domain publik), id = Kemenag RI.
  return { ...quote, text: t(("quote_" + quote.id) as MessageKey), source: quoteSource(quote) };
}

export function quoteMarkup(quote: Quote): string {
  // Teks Arab sengaja tidak ditampilkan (permintaan user 2026-11-30): cukup terjemahan + surah:ayat.
  return `<blockquote class="guard-quote">
    <p>${escape(quote.text)}</p><cite>${escape(quote.source)}</cite></blockquote>`;
}

export function encouraging(when: "alert" | "pending" | "relapse" | "milestone", at: number): string {
  const options = encouragement.filter(item => item.when === when);
  const item = options[Math.floor(at / 1000) % options.length];
  return item ? t(("encouragement_" + item.id) as MessageKey) : "";
}
