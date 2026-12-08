import { useEffect, useState } from 'react';
import english from './locales/en.json';
import chinese from './locales/zh-CN.json';

import traditional from './locales/zh-TW.json';
import korean from './locales/ko.json';
import japanese from './locales/ja.json';
import spanish from './locales/es.json';
import french from './locales/fr.json';

export type Locale = 'zh-CN' | 'zh-TW' | 'en' | 'ko' | 'ja' | 'es' | 'fr';
export type MessageKey = keyof typeof english;
type Values = Record<string, string | number>;
const catalogs: Record<Locale, Partial<Record<MessageKey, string>>> = {en: english, 'zh-CN': chinese, 'zh-TW':traditional, ko:korean, ja:japanese, es:spanish, fr:french};
const storageKey = 'cala.workspace.locale';

function initialLocale(): Locale {
  try {
    const saved = localStorage.getItem(storageKey);
    if (saved && Object.hasOwn(catalogs,saved)) return saved as Locale;
  } catch { /* Storage may be unavailable. */ }
  for (const language of navigator.languages ?? [navigator.language]) {
    if (/^zh(?:-|$)/i.test(language)) return /(?:Hant|TW|HK|MO)/i.test(language)?'zh-TW':'zh-CN';
    const base=language.split('-')[0].toLowerCase();
    if(Object.hasOwn(catalogs,base))return base as Locale;
  }
  return 'en';
}

export function useLanguage() {
  const [locale, setLocale] = useState<Locale>(initialLocale);
  useEffect(() => {
    document.documentElement.lang = locale;
    document.title = 'Cala · '+({en:'Workspace','zh-CN':'工作区','zh-TW':'工作區',ko:'작업 공간',ja:'ワークスペース',es:'Espacio de trabajo',fr:'Espace de travail'}[locale]);
    try { localStorage.setItem(storageKey, locale); } catch { /* Keep the in-memory choice. */ }
  }, [locale]);
  function t(key: MessageKey, values: Values = {}): string {
    return (catalogs[locale][key]??english[key]).replace(/\{(\w+)\}/g, (token, name: string) =>
      Object.hasOwn(values, name) ? String(values[name]) : token
    );
  }
  return {locale, setLocale, t};
}
