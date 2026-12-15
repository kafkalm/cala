import React from 'react';
import {Tooltip} from '@base-ui/react/tooltip';
import {uiText} from '../../i18n';
import {Folder, Lightbulb, MoreHorizontal, Plus} from 'lucide-react';
import type {Project} from './project';

type Props = {
  project: Pick<Project, 'id' | 'name'>;
  icon: string;
  count: number;
  attention?: string;
  compact: boolean;
  selected: boolean;
  create: () => void;
  menuOpen: boolean;
  openMenu: (source: HTMLButtonElement) => void;
  actions: React.ButtonHTMLAttributes<HTMLButtonElement>;
};

export function ProjectNavigationItem({project, icon, count, attention, compact, selected, actions, create, menuOpen, openMenu}: Props) {
  const symbol = project.id === 'INSPIRATION' && icon === '💡'
    ? <Lightbulb size={16}/>
    : icon === '📁' ? <Folder size={16}/> : icon;
  const row = <button type="button" className="project-row" data-project-nav={project.id} {...actions}
    title={project.name} aria-label={compact ? project.name : undefined} aria-current={selected ? 'page' : undefined}>
    <span className="project-symbol" aria-hidden="true">{symbol}</span>
    {!compact && <span className="project-name">{project.name}</span>}
    {attention && <span className="project-attention" title={attention} role="img" aria-label={attention}/>}
    {!compact && <span className="project-count">{count}</span>}
  </button>;
  if(compact)return row;
  const label=uiText('newTopic')+' · '+project.name;
  return <div className="project-entry">
    {row}
    <div className="project-entry-actions">
      <button type="button" aria-label={uiText('moreOptionsFor')+project.name} title={uiText('moreOptionsFor')+project.name}
        aria-haspopup="menu" aria-expanded={menuOpen} onClick={e=>openMenu(e.currentTarget)}>
        <MoreHorizontal size={16}/>
      </button>
      <Tooltip.Root disableHoverablePopup>
        <Tooltip.Trigger render={<button type="button"/>} className="project-new-topic" aria-label={label} aria-haspopup="dialog" onClick={create}>
          <Plus size={16}/>
        </Tooltip.Trigger>
        <Tooltip.Portal container={document.querySelector('.workspace-app')}>
          <Tooltip.Positioner className="base-positioner" side="right" sideOffset={9} collisionPadding={8}>
            <Tooltip.Popup className="project-create-tip base-popup">{label}</Tooltip.Popup>
          </Tooltip.Positioner>
        </Tooltip.Portal>
      </Tooltip.Root>
    </div>
  </div>;
}
