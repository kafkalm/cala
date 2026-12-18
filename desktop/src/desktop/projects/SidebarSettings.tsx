import {uiText} from '../../i18n';
import {Settings2} from 'lucide-react';
import type {Appearance} from '../../useAppearance';

type Props = {appearance: Appearance; openSettings?: () => void; iconRail: boolean; selected: boolean};

export function SidebarSettings({appearance, openSettings, iconRail, selected}: Props) {
  if (!openSettings) return null;
  const label = uiText('userSettings');
  return <div className="sidebar-controls">
    <button type="button" className="sidebar-user-settings project-row" aria-label={label} title={label}
      aria-current={selected ? 'page' : undefined} onClick={openSettings}>
      <span className="project-symbol"><Settings2 size={16}/></span>
      {!iconRail && appearance.t('settings')}
    </button>
  </div>;
}
