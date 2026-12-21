import Cove from '@assets/shared/theme/cove.inline.svg';
import type {Appearance} from '../useAppearance';

export function ThemeSwitch({appearance}:{appearance:Appearance}) {
  const {t,darkMode,toggleTheme}=appearance;
  return <button type="button" className="theme-switch" role="switch" aria-checked={darkMode}
      aria-label={t('darkMode')} title={t('themeSwitch')} onClick={toggleTheme}>
      <Cove/>
    </button>;
}
