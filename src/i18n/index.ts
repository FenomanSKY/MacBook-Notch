// [Diubah oleh Gemini - 2026-12-01] Muat malas katalog Bahasa Indonesia di browser (hemat 53 KB tiap WebView2) sambil menjaga uji Node tetap sinkron.
import { en, type Catalog, type MessageKey } from "./en";

const locales = {
  en: "en-US",
  id: "id-ID",
} as const;

export type Language = keyof typeof locales;
export type { MessageKey };

const catalogs: Partial<Record<Language, Catalog>> = { en };
let loadingId: Promise<Catalog> | undefined;

// Di Node unit test (di luar bundler Vite), muat katalog id secara sinkron agar setLanguage("id") langsung siap.
if (!import.meta.env) {
  catalogs.id = (await import("./id")).id;
}

export function hasLanguage(value: Language): boolean {
  return Boolean(catalogs[value]);
}

export async function ensureLanguage(value: unknown): Promise<Language> {
  const next = normalizeLanguage(value);
  if (next === "id" && !catalogs.id) {
    loadingId ??= import("./id").then(mod => {
      catalogs.id = mod.id;
      return mod.id;
    });
    await loadingId;
  }
  return next;
}

type Params = Record<string, string | number>;
let language: Language = "en";

export function normalizeLanguage(value: unknown): Language {
  return typeof value === "string" && Object.hasOwn(locales, value) ? value as Language : "en";
}

export const currentLanguage = () => language;
export const locale = () => locales[language];

export function setLanguage(value: unknown): boolean {
  const next = normalizeLanguage(value);
  const changed = language !== next;
  language = next;
  if (next === "id" && !catalogs.id) {
    void ensureLanguage("id");
  } else if (typeof document !== "undefined") {
    document.documentElement.lang = next;
  }
  return changed;
}

const numberFormats = new Map<string, Intl.NumberFormat>();
export function numberFormat(value: number, options: Intl.NumberFormatOptions = {}): string {
  const key = JSON.stringify([locale(), options]);
  let formatter = numberFormats.get(key);
  if (!formatter) {
    formatter = new Intl.NumberFormat(locale(), options);
    numberFormats.set(key, formatter);
  }
  return formatter.format(value);
}

const plurals = new Map<Language, Intl.PluralRules>();
export function t(key: MessageKey, params: Params = {}): string {
  const catalog: Catalog = catalogs[language] ?? en;
  const message = catalog[key];
  let text: string;
  if (typeof message === "string") text = message;
  else {
    let rules = plurals.get(language);
    if (!rules) {
      rules = new Intl.PluralRules(locale());
      plurals.set(language, rules);
    }
    text = message[rules.select(Number(params.count))] ?? message.other;
  }
  return text.replace(/\{(\w+)\}/g, (token, name: string) => {
    const value = params[name];
    return typeof value === "number" ? numberFormat(value) : value ?? token;
  });
}

const entities: Record<string, string> = { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" };
export const escapeHtml = (value: string | number): string => String(value).replace(/[&<>"']/g, entry => entities[entry]);
export const th = (key: MessageKey, params?: Params): string => escapeHtml(t(key, params));
