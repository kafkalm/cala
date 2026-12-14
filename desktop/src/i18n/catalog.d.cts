import type english from './locales/en.json';

export type Locale = 'zh-CN' | 'zh-TW' | 'en' | 'ko' | 'ja' | 'es' | 'fr';
export type MessageKey = keyof typeof english;
export function currentLocale(): Locale;
export function supportsLocale(value: string): value is Locale;
export function selectLocale(value: Locale): boolean;
export function uiText(key: MessageKey, values?: Record<string, string | number>): string;
