import { uiText } from '../../i18n';
import React from 'react';
import {
  ChartNoAxesColumn,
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
import type { PendingTask } from '../../shared/spaces/boardModel';

export type MobileTab = 'attention' | 'board' | 'projects';
function mobileTabs(appearance: Appearance) {
  return [
    { id: 'attention', label: appearance.t('boardNeedsYou'), Icon: Bell },
    { id: 'board', label: appearance.t('kanban'), Icon: Columns3 },
    { id: 'projects', label: uiText('projects'), Icon: Folder },
  ] as const;
}
type Project = { hostId?: string; deviceName?: string; id: string; icon?: string | null; name: string; attention: number; working: number };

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
  navigation,
  bot,
}: {
  tab: MobileTab;
  navigation?: React.ReactNode;
  appearance: Appearance;
  spacePicker: React.ReactNode;
  project?: Project;
  projects: Project[];
  openProject: (id: string) => void;
  back: () => void;
  settings: () => void;
  bot?: React.ReactNode;
  projectActions?: React.ReactNode;
}) {
  return (
    <header className="cala-mobile-header">
      {navigation}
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
      {bot}
      {projectActions || (
        <button className="mobile-icon mobile-settings" aria-label={uiText('settings')} onClick={settings}>
          <Settings2 size={18} />
        </button>
      )}
    </header>
  );
}

export function MobileProjects({
  projects,
  open,
  appearance,
  hidden,
  loading,
  openStatistics,
}: {
  openStatistics: () => void;
  projects: Project[];
  open: (id: string) => void;
  appearance: Appearance;
  hidden: boolean;
  loading: boolean;
}) {
  return (
    <main
      data-reading-inset
      className="cala-mobile-list mobile-projects"
      hidden={hidden}
      aria-labelledby="mobile-projects-title"
    >
      <header className="mobile-projects-heading">
        <h1 id="mobile-projects-title">{uiText('projects')}</h1>
        <button className="settings-button statistics-nav" onClick={openStatistics}>
          <ChartNoAxesColumn size={16} />
          {uiText('tokenStatistics')}
        </button>
      </header>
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
                  {project.hostId && project.deviceName && <small>{project.deviceName}</small>}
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

type WorkingTask = { id: string; topicId: string; title: string; project: string };
export function MobileAttention({
  items,
  open,
  merges,
  working,
  openWorking,
  appearance,
  hidden,
  loading,
}: {
  merges?: React.ReactNode;
  items: PendingTask[];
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
      <h1 id="mobile-attention-title">
        {t('boardNeedsYou')}{' '}
        <span className="mobile-count" data-tone="attention">
          {loading ? '…' : items.length}
        </span>
      </h1>
      {loading ? (
        <p role="status">{t('spaceLoading')}</p>
      ) : items.length === 0 ? (
        merges ? null : (
          <p>{uiText('youReAllCaughtUp')}</p>
        )
      ) : (
        <ul>
          {items.map((item) => (
            <li key={item.key} data-reading-id={item.key}>
              <button className="mobile-card mobile-request" onClick={(e) => open(item, e.currentTarget)}>
                <span className="mobile-request-project">
                  <Folder size={17} />
                  <span title={item.project}>{item.project}</span>
                </span>
                <strong title={item.title}>{item.title}</strong>
                <span className="mobile-request-kind">
                  <Diamond size={15} />
                  <span title={item.requestTitle}>{item.requestTitle || t(item.kind)}</span>
                </span>
                <span className="mobile-request-action">
                  {item.kind === 'pendingInput'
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
      )}
      {merges}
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
            {working.map((item) => (
              <li key={item.id}>
                <button onClick={(e) => openWorking(item, e.currentTarget)}>
                  <span title={item.title}>{item.title}</span>
                  <small title={item.project}>{item.project}</small>
                  <ChevronRight size={15} aria-hidden="true" />
                </button>
              </li>
            ))}
          </ul>
        </details>
      )}
    </main>
  );
}

export function MobileDock({
  tab,
  select,
  count,
  appearance,
  settings,
}: {
  tab: MobileTab;
  select: (tab: MobileTab) => void;
  count: number;
  appearance: Appearance;
  settings: () => void;
}) {
  return (
    <nav className="cala-mobile-dock" aria-label={uiText('workspaceTitle')}>
      <div className="mobile-tabs">
        {mobileTabs(appearance).map(({ id, label, Icon }) => (
          <button
            key={id}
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
      </div>
      <button
        className="mobile-rail-settings"
        aria-label={uiText('settings')}
        title={uiText('settings')}
        onClick={settings}
      >
        <Settings2 size={19} />
      </button>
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
              <button
                key={id}
                aria-current={tab === id ? 'page' : undefined}
                onClick={() => visit(() => select(id))}
              >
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
    </button>
  );
}
