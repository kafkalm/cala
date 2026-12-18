import { useLanguage } from './i18n';
import { useTheme } from './useTheme';

export function useAppearance(defaultChatSize: '15' | '17' = '15') {
  const { locale, selectedLocale, setLocale, t } = useLanguage();
  const {
    chatFontSize,
    setChatFontSize,
    terminalTheme,
    setTerminalTheme,
    darkMode,
    toggleTheme,
    themeMode,
    setTheme,
  } = useTheme();
  return {
    chatFontSize: chatFontSize ?? defaultChatSize,
    setChatFontSize,
    terminalTheme,
    setTerminalTheme,
    darkMode,
    toggleTheme,
    themeMode,
    setTheme,
    selectedLocale,
    locale,
    setLocale,
    t,
  };
}
export type Appearance = ReturnType<typeof useAppearance>;
