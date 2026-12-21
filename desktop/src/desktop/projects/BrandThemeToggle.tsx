import Sky from '@assets/desktop/theme/sky.inline.svg';
import island from '@assets/shared/brand/cala-island-semicircle.svg';
import {uiText} from '../../i18n';
import type {Appearance} from '../../useAppearance';

export function BrandThemeToggle({appearance}: {appearance: Appearance}) {
  const {darkMode, toggleTheme, t} = appearance;
  const action = darkMode ? uiText('sunriseLightMode') : uiText('sunsetDarkMode');
  return <button type="button" className="brand-theme" role="switch" aria-checked={darkMode}
    aria-label={t('darkMode')} title={action}
    onClick={event => {event.stopPropagation(); toggleTheme();}}>
    <span className="brand-sky" aria-hidden="true">
      <Sky/>
    </span>
    <img src={island + '#transparent'} alt="" width="48" height="48" draggable={false}/>
  </button>;
}
