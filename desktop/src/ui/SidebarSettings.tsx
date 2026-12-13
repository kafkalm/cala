import React from 'react';
import {Settings2} from 'lucide-react';
import type {Appearance} from '../useAppearance';

type Props = {appearance: Appearance; openSettings?: () => void; compact: boolean; selected: boolean};

export function SidebarSettings({appearance, openSettings, compact, selected}: Props) {
  if (!openSettings) return null;
  const label = appearance.locale === 'zh-CN' ? '用户设置' : 'User settings';
  return <div className="sidebar-controls">
    <button type="button" className="sidebar-user-settings project-row" aria-label={label} title={label}
      aria-current={selected ? 'page' : undefined} onClick={openSettings}>
      <span className="project-symbol"><Settings2 size={16}/></span>
      {!compact && appearance.t('settings')}
    </button>
  </div>;
}
