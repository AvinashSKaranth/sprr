// Minimal i18n: flat key → string dictionaries, `{var}` interpolation, English fallback.
// Add a language: drop a JSON file in ./locales and list it in LOCALES.
import en from './locales/en.json';
import es from './locales/es.json';
import hi from './locales/hi.json';
import zh from './locales/zh.json';
import de from './locales/de.json';

type Dict = Record<string, string>;
const dicts: Record<string, Dict> = { en, es, hi, zh, de };
export const LOCALES = [
  { code: 'en', name: 'English' },
  { code: 'es', name: 'Español' },
  { code: 'hi', name: 'हिन्दी' },
  { code: 'zh', name: '中文' },
  { code: 'de', name: 'Deutsch' },
];

function initial(): string {
  try {
    const saved = localStorage.getItem('sprr_locale');
    if (saved && dicts[saved]) return saved;
  } catch {
    // storage blocked
  }
  const nav = (typeof navigator !== 'undefined' ? navigator.language : 'en').slice(0, 2);
  return dicts[nav] ? nav : 'en';
}

export const i18n = $state({ locale: initial() });

export function setLocale(code: string) {
  i18n.locale = code;
  document.documentElement.lang = code;
  try {
    localStorage.setItem('sprr_locale', code);
  } catch {
    // storage blocked
  }
}

/** Reactive in templates: reads `i18n.locale`. */
export function t(key: string, vars: Record<string, string | number> = {}): string {
  const s = dicts[i18n.locale]?.[key] ?? en[key as keyof typeof en] ?? key;
  return s.replace(/\{(\w+)\}/g, (_, k) => String(vars[k] ?? `{${k}}`));
}

export const translations = dicts;
