import React from 'react';
import {Folder, Lightbulb} from 'lucide-react';
import type {Project} from './project';

type Props = {
  project: Pick<Project, 'id' | 'name'>;
  icon: string;
  count: number;
  attention?: string;
  compact: boolean;
  selected: boolean;
  actions: React.ButtonHTMLAttributes<HTMLButtonElement>;
};

export function ProjectNavigationItem({project, icon, count, attention, compact, selected, actions}: Props) {
  const symbol = project.id === 'INSPIRATION' && icon === '💡'
    ? <Lightbulb size={16}/>
    : icon === '📁' ? <Folder size={16}/> : icon;
  return <button type="button" className="project-row" data-project-nav={project.id} {...actions}
    title={project.name} aria-label={compact ? project.name : undefined} aria-current={selected ? 'page' : undefined}>
    <span className="project-symbol" aria-hidden="true">{symbol}</span>
    {!compact && <span className="project-name">{project.name}</span>}
    {attention && <span className="project-attention" title={attention} role="img" aria-label={attention}/>}
    {!compact && <span className="project-count">{count}</span>}
  </button>;
}
