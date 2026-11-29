import { useEffect, useState } from 'react';
import english from './locales/en.json';
import chinese from './locales/zh-CN.json';

export type Locale = 'zh-CN' | 'en';
export type MessageKey = keyof typeof english;
type Values = Record<string, string | number>;
const catalogs: Record<Locale, Record<MessageKey, string>> = {en: english, 'zh-CN': chinese};
const storageKey = 'cala.workspace.locale';

function initialLocale(): Locale {
  try {
    const saved = localStorage.getItem(storageKey);
    if (saved === 'en' || saved === 'zh-CN') return saved;
  } catch { /* File previews can have restricted storage. */ }
  for (const language of navigator.languages ?? [navigator.language]) {
    if (/^zh(?:-|$)/i.test(language)) return 'zh-CN';
    if (/^en(?:-|$)/i.test(language)) return 'en';
  }
  return 'en';
}

export function useLanguage() {
  const [locale, setLocale] = useState<Locale>(initialLocale);
  useEffect(() => {
    document.documentElement.lang = locale;
    document.title = locale === 'zh-CN' ? 'Cala · 工作区' : 'Cala · Workspace';
    try { localStorage.setItem(storageKey, locale); } catch { /* Keep the in-memory choice. */ }
  }, [locale]);
  function t(key: MessageKey, values: Values = {}): string {
    return catalogs[locale][key].replace(/\{(\w+)\}/g, (token, name: string) =>
      Object.hasOwn(values, name) ? String(values[name]) : token
    );
  }
  return {locale, setLocale, t};
}
