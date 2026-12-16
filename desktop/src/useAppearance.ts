import { useLanguage } from './i18n';
import { useTheme } from './useTheme';

export function useAppearance(mobile = false) {
  const { locale, selectedLocale, setLocale, t } = useLanguage();
  const {chatFontSize, setChatFontSize, terminalTheme, setTerminalTheme, darkMode, toggleTheme, themeMode, setTheme} = useTheme();
  const glassChromeStyle = darkMode
    ? {
        backgroundColor: 'rgba(13, 17, 28, 0.46)',
        backdropFilter: 'blur(30px) saturate(185%)',
        WebkitBackdropFilter: 'blur(30px) saturate(185%)',
        boxShadow:
          'inset 0 1px 0 0 rgba(255, 255, 255, 0.22), 0 20px 50px rgba(0, 0, 0, 0.55)'
      }
    : {
        backgroundColor: 'rgba(255, 255, 255, 0.54)',
        backdropFilter: 'blur(30px) saturate(185%)',
        WebkitBackdropFilter: 'blur(30px) saturate(185%)',
        boxShadow:
          'inset 0 1px 0 0 rgba(255, 255, 255, 0.92), 0 18px 42px rgba(15, 23, 42, 0.08)'
      };

  const glassDrawerStyle = darkMode
    ? {
        backgroundColor: 'rgba(11, 15, 25, 0.62)',
        backdropFilter: 'blur(40px) saturate(195%)',
        WebkitBackdropFilter: 'blur(40px) saturate(195%)',
        boxShadow:
          'inset 1px 0 0 0 rgba(255, 255, 255, 0.2), -24px 0 64px rgba(0, 0, 0, 0.7)'
      }
    : {
        backgroundColor: 'rgba(255, 255, 255, 0.72)',
        backdropFilter: 'blur(40px) saturate(195%)',
        WebkitBackdropFilter: 'blur(40px) saturate(195%)',
        boxShadow:
          'inset 1px 0 0 0 rgba(255, 255, 255, 0.95), -20px 0 54px rgba(15, 23, 42, 0.14)'
      };

  const textMain = darkMode ? 'text-slate-100' : 'text-slate-900';
  const textMuted = darkMode ? 'text-slate-300/80' : 'text-slate-600';
  const textDim = darkMode ? 'text-slate-400/75' : 'text-slate-500';
  const borderHairline = darkMode ? 'border-white/[0.12]' : 'border-white/80';

  const scopeNames: Record<string, string> = {
    ALL: t('allProjects'), INSPIRATION: t('inspiration'), CONNECTORS: t('connectors'),
    REMOTE: t('remote'), HITL: t('needsApproval'), RADAR: t('radar'),
    EXPLORING: t('exploring'), EXECUTING: t('executing'), SHIPPED: t('shipped'),
  };
  const scopeName = (id: string) => scopeNames[id] ?? id;
  return {
    chatFontSize: chatFontSize ?? (mobile ? '16' : '15'), setChatFontSize,
    terminalTheme, setTerminalTheme, darkMode, toggleTheme, themeMode, setTheme, locale, selectedLocale, setLocale, t, scopeName,
    glassChromeStyle, glassDrawerStyle, textMain, textMuted, textDim, borderHairline
  };
}
export type Appearance = ReturnType<typeof useAppearance>;
