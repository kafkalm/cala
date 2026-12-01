import React from 'react';
import type {Appearance} from '../useAppearance';

export function BrandThemeToggle({appearance}: {appearance: Appearance}) {
  const {darkMode, toggleTheme, locale, t} = appearance;
  const action = locale === 'zh-CN'
    ? (darkMode ? '日出 · 切换浅色模式' : '日落 · 切换深色模式')
    : (darkMode ? 'Sunrise · Light mode' : 'Sunset · Dark mode');
  return <button type="button" className="brand-theme" role="switch" aria-checked={darkMode}
    aria-label={t('darkMode')} title={action}
    onClick={event => {event.stopPropagation(); toggleTheme();}}>
    <span className="brand-sky" aria-hidden="true">
      <svg viewBox="0 0 48 48">
        <g className="brand-sun">
          <circle cx="12" cy="16" r="10" fill="#f3be64" opacity=".14"/>
          <circle cx="12" cy="16" r="7.5" fill="#ffcf78"/>
          <circle cx="10" cy="14" r="4.5" fill="#ffe6a5" opacity=".65"/>
        </g>
        <g className="brand-moon">
          <path d="M16 8a8 8 0 1 0 3 13A8.5 8.5 0 0 1 16 8Z" fill="#e7efff"/>
        </g>
        <g className="brand-stars" fill="#c9d9f7">
          <path d="m38 8 .8 2.2L41 11l-2.2.8L38 14l-.8-2.2L35 11l2.2-.8Z"/>
          <circle cx="42" cy="19" r=".8"/>
        </g>
      </svg>
    </span>
    <img src="../brand/cala-island-semicircle.svg#transparent" alt="" width="48" height="48" draggable={false}/>
  </button>;
}
