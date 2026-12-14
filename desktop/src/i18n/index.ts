import {useEffect, useSyncExternalStore} from 'react';
import {currentLocale, selectLocale, supportsLocale, uiText, type Locale} from './catalog.cjs';
export {currentLocale, uiText, type Locale, type MessageKey} from './catalog.cjs';

declare global {
  interface Window { calaLocale?: (locale: Locale) => void }
}
const storageKey = 'cala.workspace.locale';

function initialLocale(): Locale {
  try {
    const saved = localStorage.getItem(storageKey);
    if (saved && supportsLocale(saved)) return saved;
  } catch { /* Storage may be unavailable. */ }
  for (const language of navigator.languages ?? [navigator.language]) {
    if (/^zh(?:-|$)/i.test(language)) return /(?:Hant|TW|HK|MO)/i.test(language) ? 'zh-TW' : 'zh-CN';
    const base = language.split('-')[0].toLowerCase();
    if (supportsLocale(base)) return base;
  }
  return 'en';
}

selectLocale(initialLocale());
const listeners = new Set<() => void>();
function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
}
function setLocale(locale: Locale) {
  if (selectLocale(locale)) listeners.forEach(listener => listener());
}

export function useLanguage() {
  const locale = useSyncExternalStore(subscribe, currentLocale);
  useEffect(() => {
    document.documentElement.lang = locale;
    document.title = 'Cala · ' + uiText('workspaceTitle');
    window.calaLocale?.(locale);
    try { localStorage.setItem(storageKey, locale); } catch { /* Keep the in-memory choice. */ }
  }, [locale]);
  return {locale, setLocale, t: uiText};
}
