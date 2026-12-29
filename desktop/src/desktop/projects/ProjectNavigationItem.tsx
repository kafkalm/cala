import { UnmergedIcon } from '../../shared/monitor/MergeQueue';
import React from 'react';
import { Tooltip } from '@base-ui/react/tooltip';
import { TooltipButton } from '../../ui/TooltipButton';
import { uiText } from '../../i18n';
import { CircleDashed, Diamond, Folder, Lightbulb, MoreHorizontal, Plus } from 'lucide-react';
import type { Project } from '../../shared/projects/project';
import type { BoardProgress } from '../../shared/spaces/boardModel';
import {
  formatBadgeCount,
  hasProjectActivity,
  projectPeekItems,
  projectStatusSummary,
  railIndicatorTone,
  type BoardIndex,
  type ProjectActivityCounts,
} from './projectActivity';

export function ProjectStatusPills({ counts }: { counts?: Partial<ProjectActivityCounts> }) {
  if (!hasProjectActivity(counts)) return null;
  const attention = counts?.attention ?? 0;
  const working = counts?.working ?? 0;
  const merge = counts?.merge ?? 0;
  const unread = counts?.unread ?? 0;
  return (
    <span className="project-status-row" aria-hidden="true">
      {attention > 0 && (
        <span className="project-pill" data-tone="attention">
          <Diamond size={11} />
          <span>{formatBadgeCount(attention)}</span>
        </span>
      )}
      {working > 0 && (
        <span className="project-pill" data-tone="working">
          <CircleDashed size={11} className="project-working-icon" />
          <span>{formatBadgeCount(working)}</span>
        </span>
      )}
      {unread > 0 && (
        <span className="project-pill" data-tone="unread">
          <span className="project-attention activity-dot" />
          <span>{formatBadgeCount(unread)}</span>
        </span>
      )}
      {merge > 0 && (
        <span className="project-pill" data-tone="merge">
          <UnmergedIcon size={11} />
          <span>{formatBadgeCount(merge)}</span>
        </span>
      )}
    </span>
  );
}

export function ProjectRailIndicators({ counts }: { counts?: Partial<ProjectActivityCounts> }) {
  const tone = railIndicatorTone(counts);
  if (!tone) return null;
  const className = tone === 'unread' ? 'project-rail-alert project-attention activity-dot' : 'project-rail-alert';
  return <span className={className} data-tone={tone} aria-hidden="true" />;
}

function ProjectPeekCard({
  projectId,
  name,
  symbol,
  counts,
  boardIndex,
  progress,
}: {
  projectId: string;
  name: string;
  symbol: React.ReactNode;
  counts?: Partial<ProjectActivityCounts>;
  boardIndex?: Pick<BoardIndex, 'topics' | 'tasksByTopic'>;
  progress?: BoardProgress;
}) {
  const summary = projectStatusSummary(counts);
  const peek = boardIndex ? projectPeekItems(projectId, boardIndex, progress, 4) : { items: [], overflow: 0 };
  return (
    <div className="project-peek">
      <header className="project-peek-head">
        <span className="project-peek-identity">
          <span className="project-symbol" aria-hidden="true">
            {symbol}
          </span>
          <strong>{name}</strong>
        </span>
        {summary.length > 0 ? (
          <span className="project-peek-summary">{summary.slice(0, 2).join(' · ')}</span>
        ) : (
          <span className="project-peek-summary">{counts?.total ?? 0}</span>
        )}
      </header>
      {peek.items.length > 0 && (
        <ul className="project-peek-list">
          {peek.items.map((item) => (
            <li key={item.id} className="project-peek-item" data-kind={item.kind}>
              <span className="project-peek-icon" aria-hidden="true">
                {item.kind === 'attention' ? (
                  <Diamond size={12} />
                ) : item.kind === 'working' ? (
                  <CircleDashed size={12} className="project-working-icon" />
                ) : item.kind === 'merge' ? (
                  <UnmergedIcon size={12} />
                ) : (
                  <span className="activity-dot" />
                )}
              </span>
              <span className="project-peek-copy">
                <span className="project-peek-title">{item.title}</span>
                {item.detail && (
                  <span className={item.mono ? 'project-peek-detail font-mono' : 'project-peek-detail'}>
                    {item.detail}
                  </span>
                )}
              </span>
            </li>
          ))}
        </ul>
      )}
      {peek.overflow > 0 && <div className="project-peek-more">+{peek.overflow}</div>}
    </div>
  );
}

type Props = {
  project: Pick<Project, 'id' | 'name'> & { hostId?: string; deviceName?: string };
  resolvedId: string;
  icon: string;
  counts?: ProjectActivityCounts;
  boardIndex?: Pick<BoardIndex, 'topics' | 'tasksByTopic'>;
  progress?: BoardProgress;
  iconRail: boolean;
  selected: boolean;
  create: () => void;
  menuOpen: boolean;
  openMenu: (source: HTMLButtonElement) => void;
  actions: React.ButtonHTMLAttributes<HTMLButtonElement>;
};

export function ProjectNavigationItem({
  project,
  resolvedId,
  icon,
  counts,
  boardIndex,
  progress,
  iconRail,
  selected,
  actions,
  create,
  menuOpen,
  openMenu,
}: Props) {
  const name = project.hostId && project.deviceName ? project.name + ' · ' + project.deviceName : project.name;
  const symbol =
    project.id === 'INSPIRATION' && icon === '💡' ? (
      <Lightbulb size={16} />
    ) : icon === '📁' ? (
      <Folder size={16} />
    ) : (
      icon
    );
  const total = counts?.total ?? 0;
  const active = hasProjectActivity(counts);
  const summary = projectStatusSummary(counts);
  const ariaLabel = iconRail || summary.length ? [name, ...summary].join(' · ') : undefined;
  const showPeek = !menuOpen && (iconRail || active);

  const rowButton = (
    <button
      type="button"
      className="project-row"
      data-project-nav={project.id}
      data-active-status={(!iconRail && active) || undefined}
      {...actions}
      title={showPeek ? undefined : name}
      aria-label={ariaLabel}
      aria-current={selected ? 'page' : undefined}
    >
      {iconRail ? (
        <>
          <span className="project-symbol" aria-hidden="true">
            {symbol}
          </span>
          <ProjectRailIndicators counts={counts} />
        </>
      ) : (
        <>
          <span className="project-row-head">
            <span className="project-symbol" aria-hidden="true">
              {symbol}
            </span>
            <span className="project-name">{name}</span>
            <span className="project-count">{formatBadgeCount(total)}</span>
          </span>
          <ProjectStatusPills counts={counts} />
        </>
      )}
    </button>
  );

  const row = showPeek ? (
    <Tooltip.Root disableHoverablePopup>
      <Tooltip.Trigger render={rowButton} />
      <Tooltip.Portal container={document.querySelector<HTMLElement>('.workspace-app')}>
        <Tooltip.Positioner className="base-positioner" side="right" align="start" sideOffset={10} collisionPadding={12}>
          <Tooltip.Popup className="base-popup project-peek-popup" role="tooltip">
            <ProjectPeekCard
              projectId={resolvedId}
              name={name}
              symbol={symbol}
              counts={counts}
              boardIndex={boardIndex}
              progress={progress}
            />
          </Tooltip.Popup>
        </Tooltip.Positioner>
      </Tooltip.Portal>
    </Tooltip.Root>
  ) : (
    rowButton
  );

  if (iconRail) return row;
  const label = uiText('newTopic') + ' · ' + name;
  return (
    <div className="project-entry" data-active-status={active || undefined}>
      {row}
      <div className="project-entry-actions">
        <button
          type="button"
          aria-label={uiText('moreOptionsFor') + project.name}
          title={uiText('moreOptionsFor') + project.name}
          aria-haspopup="menu"
          aria-expanded={menuOpen}
          onClick={(e) => openMenu(e.currentTarget)}
        >
          <MoreHorizontal size={16} />
        </button>
        <TooltipButton side="right" className="project-new-topic" label={label} aria-haspopup="dialog" onClick={create}>
          <Plus size={16} />
        </TooltipButton>
      </div>
    </div>
  );
}
