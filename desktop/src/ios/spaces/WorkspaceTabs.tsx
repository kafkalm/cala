import { uiText } from '../../i18n';
import { ActivityResults, type Activity as WorkspaceActivity } from '../../shared/monitor/ActivityResults';
import { UnmergedIcon } from '../../shared/monitor/MergeQueue';
import React from 'react';
import {
  Activity,
  Bell,
  Columns3,
  ChevronLeft,
  ChevronRight,
  Diamond,
  Folder,
  Plus,
  Settings2,
  Menu,
  X,
} from 'lucide-react';
import { Modal } from '../../ui/Modal';
import { ChoicePicker } from '../../ui/ChoicePicker';
import type { Appearance } from '../../useAppearance';
import type { PendingTask, runningTasks } from '../../shared/spaces/boardModel';
import { formatTaskPreview, previewPlainText } from '../../shared/topics/taskPreview';

export type MobileTab = 'attention' | 'board' | 'projects';
function mobileTabs(appearance: Appearance) {
  return [
    { id: 'attention', label: appearance.t('activity'), Icon: Bell },
    { id: 'board', label: appearance.t('kanban'), Icon: Columns3 },
    { id: 'projects', label: uiText('projects'), Icon: Folder },
  ] as const;
}
type Project = {
  hostId?: string;
  deviceName?: string;
  id: string;
  icon?: string | null;
  name: string;
  attention: number;
  unread?: number;
  merge?: number;
  working: number;
};

export function MobileWorkspaceHeader({
  tab,
  appearance,
  spacePicker,
  project,
  projects,
  openProject,
  back,
  settings,
  projectActions,
  usage,
}: {
  tab: MobileTab;
  appearance: Appearance;
  spacePicker: React.ReactNode;
  project?: Project;
  projects: Project[];
  openProject: (id: string) => void;
  back: () => void;
  settings: () => void;
  usage: React.ReactNode;
  projectActions?: React.ReactNode;
}) {
  return (
    <header className="cala-mobile-header">
      {project ? (
        <>
          <h1 className="sr-only">{project.name}</h1>
          <button className="mobile-icon mobile-project-back" aria-label={uiText('backToProjects')} onClick={back}>
            <ChevronLeft size={22} />
          </button>
          <ChoicePicker
            triggerStyle="title"
            hideLabel
            label={uiText('switchProject')}
            value={project.id}
            onChange={openProject}
            items={projects.map((p) => ({
              value: p.id,
              label: p.name,
              icon: p.icon ? <span aria-hidden="true">{p.icon}</span> : <Folder size={16} />,
            }))}
          />
        </>
      ) : (
        <>
          {tab === 'board' && <h1 className="mobile-board-title">{appearance.t('kanban')}</h1>}
          {spacePicker}
        </>
      )}
      {projectActions}
      {usage}
      <button className="mobile-icon mobile-settings" aria-label={uiText('settings')} onClick={settings}>
        <Settings2 size={18} />
      </button>
    </header>
  );
}

export function MobileProjects({
  projects,
  open,
  appearance,
  hidden,
  loading,
}: {
  projects: Project[];
  open: (id: string) => void;
  appearance: Appearance;
  hidden: boolean;
  loading: boolean;
}) {
  const showComputer = projects.some((project) => project.hostId);
  return (
    <main
      data-reading-inset
      className="cala-mobile-list mobile-projects"
      hidden={hidden}
      aria-labelledby="mobile-projects-title"
    >
      <h1 id="mobile-projects-title">{uiText('projects')}</h1>
      {loading ? (
        <p role="status">{appearance.t('spaceLoading')}</p>
      ) : projects.length === 0 ? (
        <p>{uiText('noProjectsInThisSpace')}</p>
      ) : (
        <ul>
          {projects.map((project) => (
            <li key={project.id} data-reading-id={project.id}>
              <button className="mobile-card mobile-project" onClick={() => open(project.id)}>
                <span className="mobile-project-icon" aria-hidden="true">
                  {project.icon || <Folder size={19} />}
                </span>
                <strong title={project.name}>
                  {project.name}
                  {!!(project.attention || project.unread) &&
                    <span className="activity-dot" data-attention={!!project.attention} role="img"
                      aria-label={uiText(project.attention ? 'boardNeedsYou' : 'unread')}/>}
                  {showComputer && project.deviceName && <small>{project.deviceName}</small>}
                </strong>
                <span className="mobile-project-stats">
                  <span data-tone={project.attention ? 'attention' : undefined}>
                    <Diamond size={14} />
                    <span className="sr-only">{appearance.t('boardNeedsYou')} </span>
                    {project.attention}
                  </span>
                  <span data-tone={project.working ? 'working' : undefined}>
                    <Activity size={14} />
                    <span className="sr-only">{appearance.t('boardWorking')} </span>
                    {project.working}
                  </span>
                  {!!project.merge && (
                    <span>
                      <UnmergedIcon size={14} />
                      <span className="sr-only">{uiText('gitUnmerged')} </span>
                      {project.merge}
                    </span>
                  )}
                </span>
                <ChevronRight size={17} aria-hidden="true" />
              </button>
            </li>
          ))}
        </ul>
      )}
    </main>
  );
}

type WorkingTask = ReturnType<typeof runningTasks>[number];
export function MobileAttention({
  open,
  activity,
  openResult,
  working,
  openWorking,
  appearance,
  hidden,
  loading,
}: {
  activity: WorkspaceActivity;
  openResult: React.ComponentProps<typeof ActivityResults>['open'];
  open: (item: PendingTask, trigger: HTMLElement) => void;
  working: WorkingTask[];
  openWorking: (item: WorkingTask, trigger: HTMLElement) => void;
  appearance: Appearance;
  hidden: boolean;
  loading: boolean;
}) {
  const { t } = appearance;

  return (
    <main
      data-reading-inset
      className="cala-mobile-list mobile-attention"
      hidden={hidden}
      aria-labelledby="mobile-attention-title"
    >
      <h1 id="mobile-attention-title">{t('activity')}</h1>
      {loading ? (
        <p role="status">{t('spaceLoading')}</p>
      ) : activity.empty ? (
        <p>{t('youReAllCaughtUp')}</p>
      ) : (
        <>
          {!!activity.needsYou.length && (
            <section className="activity-section">
              <div className="activity-heading">
                <strong>
                  {t('boardNeedsYou')} · {activity.needsYou.length}
                </strong>
              </div>
              <ul>
                {activity.needsYou.map((item) => (
                  <li key={item.key} data-reading-id={item.key}>
                    <button
                      className="mobile-card mobile-request"
                      onClick={(e) => open(item, e.currentTarget)}
                    >
                      <span className="mobile-request-project">
                        {activity.hasUnread(item.id) ? (
                          <span className="activity-dot" role="img" aria-label={t('unread')} />
                        ) : (
                          <Folder size={17} />
                        )}
                        <span title={item.project}>{item.project}</span>
                      </span>
                      <strong title={item.title}>{item.title}</strong>
                      <span className="mobile-request-kind">
                        <Diamond size={15} />
                        <span title={item.requestTitle}>{item.requestTitle || t(item.kind)}</span>
                      </span>
                      <span className="mobile-request-action">
                        {item.kind === 'pendingRace'
                          ? uiText('compareRace')
                          : item.kind === 'pendingInput'
                            ? uiText('reply')
                            : item.kind === 'pendingApproval'
                              ? uiText('reviewAction')
                              : uiText('openSession')}
                        <ChevronRight size={16} />
                      </span>
                    </button>
                  </li>
                ))}
              </ul>
            </section>
          )}
          <ActivityResults activity={activity} open={openResult} />
        </>
      )}
      {working.length > 0 && (
        <details className="mobile-card mobile-working">
          <summary>
            <Activity size={18} />
            <strong>{t('boardWorking')}</strong>
            <span className="mobile-count" data-tone="working">
              {working.length}
            </span>
            <ChevronRight size={17} aria-hidden="true" />
          </summary>
          <ul>
            {working.map((item) => {
              const live = formatTaskPreview(item, 'working');
              const detail = [item.project, live ? previewPlainText(live) : ''].filter(Boolean).join(' · ');
              return (
                <li key={item.id}>
                  <button onClick={(e) => openWorking(item, e.currentTarget)}>
                    <span title={item.title}>{item.title}</span>
                    <small title={detail}>{detail}</small>
                    <ChevronRight size={15} aria-hidden="true" />
                  </button>
                </li>
              );
            })}
          </ul>
        </details>
      )}
    </main>
  );
}

export function MobileDock({
  bot,
  action,
  tab,
  select,
  count,
  appearance,
}: {
  tab: MobileTab;
  select: (tab: MobileTab) => void;
  count: number;
  bot: React.ReactNode;
  action: React.ReactNode;
  appearance: Appearance;
}) {
  return (
    <nav className="cala-mobile-dock" aria-label={uiText('workspaceTitle')}>
      <div className="mobile-tabs">
        {mobileTabs(appearance).map(({ id, label, Icon }) => (
          <button
            key={id}
            data-tab={id}
            aria-label={label}
            title={label}
            aria-current={tab === id ? 'page' : undefined}
            onClick={() => select(id)}
          >
            <span>
              <Icon size={22} />
              {id === 'attention' && count > 0 && <b className="mobile-count">{count > 99 ? '99+' : count}</b>}
            </span>
            <span className="mobile-nav-label">{label}</span>
          </button>
        ))}
        {action}
      </div>
      {bot}
    </nav>
  );
}

export function MobileNavigation({
  tab,
  select,
  settings,
  appearance,
}: {
  tab: MobileTab;
  select: (tab: MobileTab) => void;
  settings: () => void;
  appearance: Appearance;
}) {
  const [open, setOpen] = React.useState(false);

  function visit(action: () => void) {
    setOpen(false);
    action();
  }
  return (
    <div className="mobile-workspace-menu">
      <button className="mobile-icon" aria-label={uiText('workspaceNavigation')} onClick={() => setOpen(true)}>
        <Menu size={21} />
      </button>
      {open && (
        <Modal
          className="mobile-navigation-sheet"
          aria-label={uiText('workspaceNavigation')}
          onClose={() => setOpen(false)}
        >
          <header>
            <button className="mobile-icon" aria-label={uiText('dismissProject')} onClick={() => setOpen(false)}>
              <X size={20} />
            </button>
          </header>
          <nav>
            {mobileTabs(appearance).map(({ id, label, Icon }) => (
              <button key={id} aria-current={tab === id ? 'page' : undefined} onClick={() => visit(() => select(id))}>
                <Icon size={20} />
                {label}
              </button>
            ))}
            <button onClick={() => visit(settings)}>
              <Settings2 size={20} />
              {uiText('settings')}
            </button>
          </nav>
        </Modal>
      )}
    </div>
  );
}

export function MobileCreate({ label, onClick }: { label: string; onClick: () => void }) {
  return (
    <button className="cala-mobile-create" aria-label={label} onClick={onClick}>
      <Plus size={25} aria-hidden="true" />
      <span className="mobile-nav-label">{uiText('create')}</span>
    </button>
  );
}
