import React from 'react';
import { ProjectSetup } from './ProjectSetup';
import { Collapsible } from '@base-ui/react/collapsible';
import { Tooltip } from '@base-ui/react/tooltip';
import { LayoutGrid, ChevronDown, Plus, FolderOpen, Folder, PanelLeftOpen, PanelLeftClose } from 'lucide-react';
import { CreateNavigationDialog, useProjectOrganization, type Group } from './ProjectGroups';
import type { Project, NewProject } from '../../shared/projects/project';
import type { Appearance } from '../../useAppearance';
import type { BoardProgress } from '../../shared/spaces/boardModel';
import { ProjectNavigationItem, ProjectRailIndicators, ProjectStatusPills } from './ProjectNavigationItem';
import {
  hasProjectActivity,
  projectStatusSummary,
  sumProjectCounts,
  type BoardIndex,
  type ProjectActivityCounts,
} from './projectActivity';
import { ProjectMoveMenu, type MenuTarget } from './ProjectMoveMenu';
import { BrandThemeToggle } from './BrandThemeToggle';
import CalaWordmark from '@assets/shared/brand/cala-wordmark.inline.svg';
import { SidebarSettings } from './SidebarSettings';
import { useSelectionMotion } from '../../ui/useSelectionMotion';

interface Props {
  resources?: React.ReactNode;
  spaceId: string;
  createTopic: (id: string) => void;
  openProjectSettings: (id: string) => void;
  openStatistics: () => void;
  inspirationIcon?: string | null;
  openUserSettings?: () => void;
  spaceNavigation?: React.ReactNode;
  appearance: Appearance;
  counts: ReadonlyMap<string, ProjectActivityCounts>;
  boardIndex?: Pick<BoardIndex, 'topics' | 'tasksByTopic'>;
  progress?: BoardProgress;
  total: number;
  inspirationId: string;
  activeScope: string;
  setActiveScope: (id: string) => void;
  activeView: string;
  setActiveView: (view: string) => void;
  iconRail: boolean;
  onCollapse: () => void;
  projects: Project[];
  addProject: (project: NewProject) => void | Promise<string>;
}

export function ProjectNavigation({
  resources,
  createTopic,
  openUserSettings,
  openProjectSettings,
  inspirationIcon,
  openStatistics,
  spaceId,
  spaceNavigation,
  appearance,
  counts,
  boardIndex,
  progress,
  total,
  inspirationId,
  activeScope,
  setActiveScope,
  activeView,
  setActiveView,
  iconRail,
  onCollapse,
  projects,
  addProject,
}: Props) {
  const { t } = appearance;
  const { organization, save } = useProjectOrganization(spaceId);
  const [creatingProject, setCreatingProject] = React.useState(false);
  const [createFor, setCreateFor] = React.useState<string | null>(null);
  const [menu, setMenu] = React.useState<MenuTarget | null>(null);
  const dragProject = React.useRef('');
  const [dropTarget, setDropTarget] = React.useState('');
  const [notice, setNotice] = React.useState<{ project: string; previous: string; message: string } | null>(null);
  React.useEffect(() => {
    if (!notice) return;
    const timer = setTimeout(() => setNotice(null), 8000);
    return () => clearTimeout(timer);
  }, [notice]);
  const [openGroups, setOpenGroups] = React.useState<Record<string, boolean>>({});
  const inspiration = { id: 'INSPIRATION', name: t('inspiration'), icon: inspirationIcon || '💡' };
  const entries = [inspiration, ...projects];
  const projectsById = new Map(projects.map((project) => [project.id, project]));
  const grouped = new Map<string, typeof entries>();
  for (const project of entries) {
    const group = organization.styles[project.id]?.group;
    if (!group) continue;
    const members = grouped.get(group);
    if (members) members.push(project);
    else grouped.set(group, [project]);
  }
  const groupOf = (id: string) => organization.styles[id]?.group || '';
  function focusProject(project: string) {
    requestAnimationFrame(() => {
      const row = scopes.current?.querySelector<HTMLButtonElement>('[data-project-nav="' + CSS.escape(project) + '"]');
      row?.scrollIntoView({ block: 'nearest' });
      row?.focus({ preventScroll: true });
    });
  }
  function moveProject(project: string, destination: string, newGroup?: Group, undo = false) {
    const previous = groupOf(project);
    setMenu(null);
    if (previous === destination) return;
    const groups = newGroup ? [...organization.groups, newGroup] : organization.groups;
    save({ groups, styles: { ...organization.styles, [project]: { group: destination } } });
    if (destination) setOpenGroups((open) => ({ ...open, [destination]: true }));
    focusProject(project);
    const group = groups.find((g) => g.id === destination);
    const message = group ? t('movedToGroup', { name: group.name }) : t('movedOut');
    setNotice(undo ? null : { project, previous, message });
  }

  function projectActions(project: string): React.ButtonHTMLAttributes<HTMLButtonElement> {
    return {
      draggable: true,
      onDragStart(e) {
        dragProject.current = project;
        e.dataTransfer.setData('application/x-cala-project', project);
        e.dataTransfer.effectAllowed = 'move';
        setMenu(null);
      },
      onDragEnd() {
        dragProject.current = '';
        setDropTarget('');
      },
      onContextMenu(e) {
        e.preventDefault();
        setMenu({ project, x: e.clientX, y: e.clientY, source: e.currentTarget });
      },
      onKeyDown(e) {
        if (!(e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10'))) return;
        e.preventDefault();
        const box = e.currentTarget.getBoundingClientRect();
        setMenu({ project, x: box.left, y: box.bottom, source: e.currentTarget });
      },
    };
  }

  const overlays = (
    <>
      {creatingProject && (
        <ProjectSetup
          appearance={appearance}
          onCreate={async (project) => {
            const id = await addProject(project);
            selectScope(id || project.id);
            focusProject(id || project.id);
          }}
          close={() => setCreatingProject(false)}
        />
      )}
      {menu && (
        <ProjectMoveMenu
          key={menu.project}
          target={menu}
          groups={organization.groups}
          settings={() => {
            openProjectSettings(menu.project);
            setMenu(null);
          }}
          current={groupOf(menu.project)}
          t={t}
          close={() => setMenu(null)}
          move={(id) => moveProject(menu.project, id)}
          create={() => {
            setCreateFor(menu.project);
            setMenu(null);
          }}
        />
      )}
      {createFor !== null && (
        <CreateNavigationDialog
          appearance={appearance}
          onCreate={(group) => {
            if (createFor) moveProject(createFor, group.id, group);
            else save({ ...organization, groups: [...organization.groups, group] });
          }}
          close={() => setCreateFor(null)}
        />
      )}
      {notice && (
        <div key={notice.project + notice.message} className="project-move-notice" role="status">
          <span className={iconRail ? 'sr-only' : undefined} title={notice.message}>
            {notice.message}
          </span>
          <button
            type="button"
            title={notice.message}
            onClick={(e) => {
              e.stopPropagation();
              moveProject(notice.project, notice.previous, undefined, true);
            }}
          >
            {t('undoMove')}
          </button>
        </div>
      )}
    </>
  );
  const showingBoard = activeView === 'KANBAN' || activeView === 'ARCHIVED';
  const scopes = useSelectionMotion<HTMLElement>(
    showingBoard ? activeScope : '',
    '.project-row:is([aria-current=page],[data-current])',
  );
  const toggleLabel = t(iconRail ? 'expandNavigation' : 'collapseNavigation');
  function selectScope(id: string) {
    setActiveScope(id);
    if (activeView !== 'ARCHIVED') setActiveView('KANBAN');
  }
  function resolveId(id: string) {
    return id === 'INSPIRATION' ? inspirationId : id;
  }
  function projectItem(project: (typeof entries)[number]) {
    const resolvedId = resolveId(project.id);
    return (
      <ProjectNavigationItem
        key={project.id}
        project={project}
        resolvedId={resolvedId}
        icon={project.icon}
        counts={counts.get(resolvedId)}
        boardIndex={boardIndex}
        progress={progress}
        iconRail={iconRail}
        selected={showingBoard && activeScope === project.id}
        create={() => createTopic(resolvedId)}
        menuOpen={menu?.project === project.id}
        openMenu={(source) => {
          const box = source.getBoundingClientRect();
          setMenu({ project: project.id, x: box.left, y: box.bottom + 4, source });
        }}
        actions={{ ...projectActions(project.id), onClick: () => selectScope(project.id) }}
      />
    );
  }
  function projectGroup(group: Group) {
    const members = grouped.get(group.id) ?? [];
    const open = openGroups[group.id] ?? true;
    const GroupIcon = open ? FolderOpen : Folder;
    const collapsedCounts = !open ? sumProjectCounts(members.map((m) => resolveId(m.id)), counts) : undefined;
    const collapsedActive = !open && hasProjectActivity(collapsedCounts);
    const groupSummary = collapsedActive ? projectStatusSummary(collapsedCounts) : [];
    const groupLabel = groupSummary.length ? [group.name, ...groupSummary].join(' · ') : group.name;
    return (
      <Collapsible.Root
        key={group.id}
        className="project-group"
        open={open}
        onOpenChange={(next) => setOpenGroups((current) => ({ ...current, [group.id]: next }))}
      >
        <Collapsible.Trigger
          className="project-row project-group-toggle"
          title={groupLabel}
          aria-label={groupLabel}
          data-active-status={(!iconRail && collapsedActive) || undefined}
          data-drop-active={dropTarget === group.id || undefined}
          data-current={(!open && showingBoard && groupOf(activeScope) === group.id) || undefined}
          onDragOver={(e) => {
            if (!dragProject.current || groupOf(dragProject.current) === group.id) return;
            e.preventDefault();
            e.dataTransfer.dropEffect = 'move';
            setDropTarget(group.id);
          }}
          onDragLeave={(e) => {
            if (!e.currentTarget.contains(e.relatedTarget as Node)) setDropTarget('');
          }}
          onDrop={(e) => {
            e.preventDefault();
            const project = dragProject.current;
            dragProject.current = '';
            setDropTarget('');
            if (project) moveProject(project, group.id);
          }}
        >
          {iconRail ? (
            <>
              <span className="project-symbol" aria-hidden="true">
                {group.icon === '📁' ? <GroupIcon size={16} /> : group.icon}
              </span>
              {collapsedActive && <ProjectRailIndicators counts={collapsedCounts} />}
            </>
          ) : (
            <>
              <span className="project-row-head">
                <span className="project-symbol" aria-hidden="true">
                  {group.icon === '📁' ? <GroupIcon size={16} /> : group.icon}
                </span>
                <span className="project-name">{group.name}</span>
                <ChevronDown size={14} className="project-group-chevron" />
              </span>
              {collapsedActive && <ProjectStatusPills counts={collapsedCounts} />}
            </>
          )}
        </Collapsible.Trigger>
        {members.length > 0 && <Collapsible.Panel className="project-members">{members.map(projectItem)}</Collapsible.Panel>}
      </Collapsible.Root>
    );
  }

  return (
    <aside id="project-nav" data-rail={iconRail || undefined} className={iconRail ? 'liquid-pane project-rail' : 'liquid-pane'}>
      <div className="navigation-brand">
        <BrandThemeToggle appearance={appearance} />
        {!iconRail && <CalaWordmark />}
        <button
          type="button"
          className="project-toggle"
          aria-controls="project-scopes"
          aria-expanded={!iconRail}
          aria-label={toggleLabel}
          title={toggleLabel}
          onClick={onCollapse}
        >
          {iconRail ? <PanelLeftOpen size={17} /> : <PanelLeftClose size={17} />}
        </button>
      </div>
      {spaceNavigation}
      <Tooltip.Provider delay={320} closeDelay={60}>
        <nav id="project-scopes" ref={scopes} aria-label={t('projects')}>
          <button
            type="button"
            className="project-row"
            aria-current={showingBoard && activeScope === 'ALL' ? 'page' : undefined}
            aria-label={iconRail ? t('allProjects') : undefined}
            title={t('allProjects')}
            onClick={() => selectScope('ALL')}
          >
            <span className="project-symbol" aria-hidden="true">
              <LayoutGrid size={16} />
            </span>
            {!iconRail && (
              <>
                <span className="project-name">{t('allProjects')}</span>
                <span className="project-count">{total}</span>
              </>
            )}
          </button>
          {!groupOf(inspiration.id) && projectItem(inspiration)}
          {organization.groups.map(projectGroup)}
          {!iconRail && (
            <>
              <button
                type="button"
                aria-haspopup="dialog"
                className="project-row project-group-add"
                onClick={() => setCreateFor('')}
              >
                <span className="project-symbol">
                  <Plus size={16} />
                </span>
                {t('newProjectGroup')}
              </button>
              <div className="project-section-heading">
                <span>{t('projects')}</span>
                <button
                  type="button"
                  aria-label={t('newProject')}
                  title={t('newProject')}
                  aria-haspopup="dialog"
                  className="new-project-pill"
                  onClick={() => setCreatingProject(true)}
                >
                  <Plus size={16} />
                </button>
              </div>
            </>
          )}
          {projects.filter((p) => !groupOf(p.id)).map(projectItem)}
        </nav>
      </Tooltip.Provider>
      {overlays}
      <SidebarSettings
        resources={resources}
        space={spaceId}
        scope={activeScope === 'INSPIRATION' ? inspirationId : activeScope}
        view={activeView}
        name={activeScope === 'ALL' ? t('allProjects') : projectsById.get(activeScope)?.name || t('inspiration')}
        openSettings={openUserSettings}
        closePage={() => setActiveView('KANBAN')}
        openStatistics={openStatistics}
        manage={() => {
          if (activeView === 'SUBSCRIPTIONS') document.getElementById('model-sources')?.scrollIntoView({ block: 'start' });
          else setActiveView('SUBSCRIPTIONS');
        }}
        settingsSelected={!showingBoard && activeView !== 'TOOLS' && activeView !== 'RADAR' && activeView !== 'TOKEN_STATISTICS'}
      />
    </aside>
  );
}
