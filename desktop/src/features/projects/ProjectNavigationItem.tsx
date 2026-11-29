import React from 'react';
import { Sparkline } from '../../ui/Sparkline';
import type { Appearance } from '../../useAppearance';
import type { Project } from './useProjects';

type Props = {
  project: Project | Pick<Project, 'id' | 'name'>;
  icon: string;
  count: number;
  compact: boolean;
  selected: boolean;
  appearance: Appearance;
  actions: React.ButtonHTMLAttributes<HTMLButtonElement>;
};

export function ProjectNavigationItem({project, icon, count, compact, selected, appearance, actions}: Props) {
  const {textDim, t} = appearance;
  const detailed = 'sparkline' in project;
  return <button {...actions} title={project.name} aria-label={compact ? project.name : undefined}
    aria-current={selected ? 'page' : undefined}
    className={compact ? undefined : 'project-row w-full text-left p-2.5 rounded-xl transition-colors'}>
    {compact ? icon : <>
      <span className="flex items-center justify-between gap-1 font-mono-tech text-xs">
        <span className="flex min-w-0 items-center gap-2">
          <span aria-hidden="true">{icon}</span>
          <span className={detailed ? 'truncate font-semibold' : 'truncate'}>{project.name}</span>
        </span>
        <span className={`text-[10px] ${textDim}`}>{count}</span>
      </span>
      {detailed && <span className="mt-1.5 flex items-center justify-between">
        <span className={`font-mono-tech text-[10px] ${textDim}`}>
          {project.status === 'active' ? t('activeProjects') : t('approvalCount')}
        </span>
        <Sparkline data={project.sparkline} color={project.accent} width={72} height={18} />
      </span>}
    </>}
  </button>;
}
