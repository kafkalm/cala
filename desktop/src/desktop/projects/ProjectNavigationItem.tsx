import React from 'react';
import {TooltipButton} from '../../ui/TooltipButton';
import {uiText} from '../../i18n';
import {Folder, Lightbulb, MoreHorizontal, Plus} from 'lucide-react';
import type {Project} from '../../shared/projects/project';

type Props = {
  project: Pick<Project, 'id' | 'name'> & {hostId?:string;deviceName?:string};
  icon: string;
  count: number;
  attention?: string;
  unread?: number;
  iconRail: boolean;
  selected: boolean;
  create: () => void;
  menuOpen: boolean;
  openMenu: (source: HTMLButtonElement) => void;
  actions: React.ButtonHTMLAttributes<HTMLButtonElement>;
};

export function ProjectNavigationItem({project, icon, count, attention, unread, iconRail, selected, actions, create, menuOpen, openMenu}: Props) {
  const name = project.hostId && project.deviceName ? project.name+' · '+project.deviceName : project.name;
  const symbol = project.id === 'INSPIRATION' && icon === '💡'
    ? <Lightbulb size={16}/>
    : icon === '📁' ? <Folder size={16}/> : icon;
  const row = <button type="button" className="project-row" data-project-nav={project.id} {...actions}
    title={name} aria-label={iconRail ? name : undefined} aria-current={selected ? 'page' : undefined}>
    <span className="project-symbol" aria-hidden="true">{symbol}</span>
    {!iconRail && <span className="project-name">{name}</span>}
    {!attention && !!unread && <span className="project-attention activity-dot" role="img" aria-label={uiText('unread')} title={uiText('unread')}/> }
    {attention && <span className="project-attention" title={attention} role="img" aria-label={attention}/>}
    {!iconRail && <span className="project-count">{count}</span>}
  </button>;
  if(iconRail)return row;
  const label=uiText('newTopic')+' · '+name;
  return <div className="project-entry">
    {row}
    <div className="project-entry-actions">
      <button type="button" aria-label={uiText('moreOptionsFor')+project.name} title={uiText('moreOptionsFor')+project.name}
        aria-haspopup="menu" aria-expanded={menuOpen} onClick={e=>openMenu(e.currentTarget)}>
        <MoreHorizontal size={16}/>
      </button>
      <TooltipButton side="right" className="project-new-topic" label={label} aria-haspopup="dialog" onClick={create}>
        <Plus size={16}/>
      </TooltipButton>
    </div>
  </div>;
}
