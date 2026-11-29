import React from 'react';
import type {Appearance} from '../useAppearance';

export function SidebarSettings({appearance}: {appearance: Appearance}) {
  const {t, locale, setLocale, darkMode, toggleTheme} = appearance;
  const chinese = locale === 'zh-CN';
  const languageAction = chinese ? '切换到 English' : 'Switch to 中文';
  return <div className="sidebar-controls" onClick={e => e.stopPropagation()}>
    <button type="button" className="theme-switch" role="switch" aria-checked={darkMode}
      aria-label={t('darkMode')} title={t('themeSwitch')} onClick={toggleTheme}>
      <svg aria-hidden="true" viewBox="0 0 76 32" preserveAspectRatio="xMidYMid slice">
        <g className="cove-stars" fill="#e3faf7">
          <path d="m29 5 .7 2.1 2.1.7-2.1.7L29 11l-.7-2.5-2.1-.7 2.1-.7Z"/>
          <circle cx="39" cy="5" r=".8"/><circle cx="46" cy="12" r=".7"/>
        </g>
        <g className="cove-sun">
          <circle cx="20" cy="12" r="10" fill="#ffefb2" opacity=".48"/>
          <circle cx="20" cy="12" r="6.3" fill="#fff7cc" stroke="#f8c479" strokeWidth=".8"/>
        </g>
        <path className="cove-moon" fill="#f0f7e1" d="M58 5a7 7 0 1 0 6 10 7 7 0 0 1-6-10Z"/>
        <path className="cove-shore" d="M0 24q9-12 19-6t24 4q9-1 18-5t15-2v17H0Z"/>
        <path className="cove-sea" d="M0 23q12-4 29-.8t47-2V32H0Z"/>
        <path className="cove-surf" d="M0 26q14-3.8 32-.5t44-2V32H0Z"/>
        <path className="cove-glint" fill="none" strokeWidth="1.1" strokeLinecap="round" d="M15 24h8m-5 3h3"/>
      </svg>
    </button>
    <button type="button" className="language-switch" title={languageAction} aria-label={languageAction}
      onClick={() => setLocale(chinese ? 'en' : 'zh-CN')}>
      <span aria-hidden="true">{chinese ? '🇨🇳' : '🇬🇧'}</span>
      <small lang={locale}>{chinese ? '中' : 'EN'}</small>
    </button>
  </div>;
}
