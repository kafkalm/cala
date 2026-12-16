import {useEffect, useSyncExternalStore} from 'react';
import {currentLocale, selectLocale, supportsLocale, uiText, type Locale} from './catalog.cjs';
export {currentLocale, uiText, type Locale, type MessageKey} from './catalog.cjs';

declare global {
  interface Window { calaLocale?: (locale: Locale) => void }
}
const storageKey = 'cala.workspace.locale';

function savedLocale(): Locale | undefined {
  try {
    const saved = localStorage.getItem(storageKey);
    if (saved && supportsLocale(saved)) return saved;
  } catch { /* Storage may be unavailable. */ }
}
function systemLocale(): Locale {
  for (const language of navigator.languages ?? [navigator.language]) {
    if (/^zh(?:-|$)/i.test(language)) return /(?:Hant|TW|HK|MO)/i.test(language) ? 'zh-TW' : 'zh-CN';
    const base = language.split('-')[0].toLowerCase();
    if (supportsLocale(base)) return base;
  }
  return 'en';
}

let preference = savedLocale();
selectLocale(preference ?? systemLocale());
const listeners = new Set<() => void>();
function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
}
function setLocale(locale: Locale) {
  if (preference === locale) return;
  preference = locale;
  selectLocale(locale);
  try { localStorage.setItem(storageKey, locale); } catch { /* Keep the in-memory choice. */ }
  listeners.forEach(listener => listener());
}

export function useLanguage() {
  const selectedLocale = useSyncExternalStore(subscribe, () => preference);
  const locale = selectedLocale ?? currentLocale();
  useEffect(() => {
    document.documentElement.lang = locale;
    document.title = 'Cala · ' + uiText('workspaceTitle');
    window.calaLocale?.(locale);
  }, [locale]);
  return {locale, selectedLocale, setLocale, t: uiText};
}
