import React from 'react';
import {ProjectSetup, ProjectAgentSettings, type Agent} from './ProjectSetup';
import { Smartphone, Sliders, Layers, ChevronDown, Plus, PanelLeftOpen, PanelLeftClose } from 'lucide-react';
import { CreateNavigationDialog, useProjectOrganization, type Group } from './ProjectGroups';
import type { Project, NamedProject } from './useProjects';
import type { Appearance } from '../../useAppearance';
import type { Topic } from '../topics/topic';
import { ProjectNavigationItem } from './ProjectNavigationItem';

import {ProjectMoveMenu, type MenuTarget} from './ProjectMoveMenu';

import {SidebarSettings} from '../../ui/SidebarSettings';

interface Props {
  spaceId?:string;
  appearance: Appearance;
  cards: Pick<Topic,'project'>[];
  activeScope: string;
  setActiveScope: (id: string) => void;
  activeView: string;
  setActiveView: (view: string) => void;
  navigationOpen: boolean;
  iconRail: boolean;
  collapseButton: React.Ref<HTMLButtonElement>;
  onCollapse: () => void;
  onNavigate: () => void;
  projects: Project[];
  addProject: (project: NamedProject) => void | Promise<string>;
  defaults: Record<string, Agent>;
  saveDefault: (id:string, agent:Agent | '') => void;
  enabledCount: number;
}

export function ProjectNavigation({ spaceId, appearance, cards, activeScope, setActiveScope, activeView, setActiveView, navigationOpen, iconRail, collapseButton, onCollapse, onNavigate, projects, addProject, defaults, saveDefault, enabledCount }: Props) {
  const { darkMode, t, textMuted, textDim } = appearance;
  const {organization, save} = useProjectOrganization(spaceId);
  const [creatingProject, setCreatingProject] = React.useState(false);
  const [createFor, setCreateFor] = React.useState<string | null>(null);
  const [menu, setMenu] = React.useState<MenuTarget | null>(null);
  const [editing, setEditing] = React.useState('');
  const dragProject = React.useRef('');
  const [dropTarget, setDropTarget] = React.useState('');
  const [notice, setNotice] = React.useState<{project:string; previous:string; message:string} | null>(null);
  React.useEffect(() => {
    if (!notice) return;
    const timer = setTimeout(() => setNotice(null), 8000);
    return () => clearTimeout(timer);
  }, [notice]);
  const [openGroups, setOpenGroups] = React.useState<Record<string, boolean>>({});
  const inspiration = {id:'INSPIRATION', name:t('inspiration')};
  const entries = [inspiration, ...projects];
  const groupOf = (id: string) => organization.styles[id]?.group || '';
  function iconOf(id: string) {
    const project = projects.find(p => p.id === id);
    return organization.styles[id]?.icon || (project && 'icon' in project ? project.icon : id === 'INSPIRATION' ? '💡' : '📁');
  }
  function moveProject(project: string, destination: string, newGroup?: Group, undo = false) {
    const previous = groupOf(project);
    setMenu(null);
    if (previous === destination) return;
    const groups = newGroup ? [...organization.groups, newGroup] : organization.groups;
    save({groups, styles:{...organization.styles, [project]:{icon:iconOf(project), group:destination}}});
    if (destination) setOpenGroups(open => ({...open, [destination]:true}));
    const group = groups.find(g => g.id === destination);
    const message = group ? t('movedToGroup', {name:group.icon + ' ' + group.name}) : t('movedOut');
    setNotice(undo ? null : {project, previous, message});
  }

  function projectActions(project: string): React.ButtonHTMLAttributes<HTMLButtonElement> {
    return {
      draggable:true,
      onDragStart(e) {
        dragProject.current = project;
        e.dataTransfer.setData('application/x-cala-project', project);
        e.dataTransfer.effectAllowed = 'move';
        setMenu(null);
      },
      onDragEnd() { dragProject.current = ''; setDropTarget(''); },
      onContextMenu(e) {
        e.preventDefault();
        setMenu({project, x:e.clientX, y:e.clientY, source:e.currentTarget});
      },
      onKeyDown(e) {
        if (!(e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10'))) return;
        e.preventDefault();
        const box = e.currentTarget.getBoundingClientRect();
        setMenu({project, x:box.left, y:box.bottom, source:e.currentTarget});
      }
    };
  }

  const settings = <SidebarSettings appearance={appearance} />;
  const overlays = <>
    {creatingProject && <ProjectSetup appearance={appearance} onCreate={async (project, defaultAgent) => {
      const id=await addProject(project);
      saveDefault(id || project.id, defaultAgent);
      selectScope(id || project.id);
      onNavigate();
    }} close={() => setCreatingProject(false)} />}
    {editing && <ProjectAgentSettings name={entries.find(p => p.id === editing)?.name || editing}
      initial={defaults[editing] || ''} appearance={appearance} save={value => saveDefault(editing, value)} close={() => setEditing('')}/>}
    {menu && <ProjectMoveMenu key={menu.project} target={menu} groups={organization.groups}
      settings={() => {setEditing(menu.project); setMenu(null);}} current={groupOf(menu.project)} t={t} close={() => setMenu(null)}
      move={id => moveProject(menu.project, id)} create={() => {setCreateFor(menu.project); setMenu(null);}} />}
    {createFor !== null && <CreateNavigationDialog appearance={appearance} onCreate={group => {
      if (createFor) moveProject(createFor, group.id, group);
      else save({...organization, groups:[...organization.groups, group]});
    }} close={() => setCreateFor(null)} />}
    {notice && <div className="project-move-notice" role="status">
      {notice.message}<button onClick={e => {
        e.stopPropagation(); moveProject(notice.project, notice.previous, undefined, true);
      }}>{t('undoMove')}</button>
    </div>}
  </>;
  function projectItem(project: (typeof entries)[number]) {
    return <ProjectNavigationItem key={project.id} project={project} icon={iconOf(project.id)}
      count={cards.filter(card => card.project === project.id).length} appearance={appearance}
      compact={iconRail} selected={activeView === 'KANBAN' && activeScope === project.id}
      actions={{...projectActions(project.id), onClick:() => selectScope(project.id)}} />;
  }
  function groupRows(compact: boolean) {
    return organization.groups.map(group => {
      const members = entries.filter(p => groupOf(p.id) === group.id);
      const open = openGroups[group.id] ?? true;
      return <div key={group.id} className="space-y-1">
        <button title={group.name} aria-label={group.name} aria-expanded={open} data-drop-active={dropTarget === group.id || undefined}
          onDragOver={e => {
            if (!dragProject.current || groupOf(dragProject.current) === group.id) return;
            e.preventDefault(); e.dataTransfer.dropEffect = 'move'; setDropTarget(group.id);
          }}
          onDragLeave={e => {
            if (!e.currentTarget.contains(e.relatedTarget as Node)) setDropTarget('');
          }}
          onDrop={e => {
            e.preventDefault();
            const project = dragProject.current;
            dragProject.current = ''; setDropTarget('');
            if (project) moveProject(project, group.id);
          }}
          className={compact ? '' : 'w-full flex items-center gap-2 px-2.5 py-2 text-xs font-mono-tech rounded-xl'}
          onClick={e => { e.stopPropagation(); setOpenGroups({...openGroups,[group.id]:!open}); }}>
          <span aria-hidden="true">{group.icon}</span>
          {!compact && <><span className="truncate">{group.name}</span><ChevronDown size={13} className={open ? 'ml-auto' : 'ml-auto -rotate-90'} /></>}
        </button>
        {open && members.length > 0 && <div className={compact ? 'space-y-1' : 'space-y-2 pl-3'}>
          {members.map(projectItem)}
        </div>}
      </div>;
    });
  }
  function selectScope(id: string) {
    setActiveScope(id);
    setActiveView('KANBAN');
  }

  if (iconRail) {
    return (
      <aside id="project-nav" data-rail className="liquid-pane project-rail">
        <img src="../brand/cala-island-semicircle.svg#transparent" alt="Cala" width="40" height="40" />
        <button ref={collapseButton} className="project-toggle" onClick={onCollapse}
          aria-expanded={false} aria-controls="project-nav" aria-label={t('expandNavigation')} title={t('expandNavigation')}>
          <PanelLeftOpen size={18} />
        </button>
        <div className="rail-scopes">
          <button title={t('allProjects')} aria-label={t('allProjects')}
            aria-current={activeView === 'KANBAN' && activeScope === 'ALL' ? 'page' : undefined}
            onClick={() => selectScope('ALL')}><Layers size={18} /></button>
          {!groupOf(inspiration.id) && projectItem(inspiration)}
          {groupRows(true)}
          {projects.filter(p => !groupOf(p.id)).map(projectItem)}
        </div>
        {([{id:'CONNECTORS', label:t('connectors'), icon:<Sliders size={18} />},
           {id:'REMOTE', label:t('remoteShort'), icon:<Smartphone size={18} />}]).filter(item=>!spaceId || item.id!=='REMOTE').map(({id,label,icon}) => (
          <button key={id} aria-label={label} title={label} aria-current={activeView === id ? 'page' : undefined}
            onClick={() => setActiveView(activeView === id ? 'KANBAN' : id)}>{icon}</button>
        ))}
        {settings}
        {overlays}
      </aside>
    );
  }

  return (
    <aside id="project-nav" data-expanded={navigationOpen}
      onClick={e => {if (e.target instanceof Element && e.target.closest('button')) onNavigate()}}
      className="liquid-pane w-60 shrink-0 flex flex-col gap-4 p-3"
    >
        {/* Brand Header */}
        <div className="flex items-center justify-between px-1 pt-0.5">
          <div className="flex items-center gap-1">
            <img src="../brand/cala-island-semicircle.svg#transparent" alt="" width="40" height="40" className="shrink-0" />
            <span className="cala-wordmark">Cala</span>
          </div>
          <button ref={collapseButton} type="button" className="project-toggle"
            aria-controls="project-nav" aria-expanded={true}
            aria-label={t('collapseNavigation')} title={t('collapseNavigation')}
            onClick={event => { event.stopPropagation(); onCollapse(); }}>
            <PanelLeftClose size={18} />
          </button>
        </div>

      <div className="space-y-4 flex-1 min-h-0 overflow-y-auto scrollbar-thin">
        {/* Global Entry: ALL PROJECTS & INSPIRATION */}
        <div className="space-y-1.5">

          <button
            aria-current={activeView === 'KANBAN' && activeScope === 'ALL' ? 'page' : undefined}
            onClick={() => selectScope('ALL')}
            className={`w-full flex items-center justify-between px-2.5 py-2 rounded-xl text-xs font-mono-tech border transition-all ${
              activeView === 'KANBAN' && activeScope === 'ALL'
                ? darkMode
                  ? 'bg-white/[0.12] text-white border-white/25 shadow-[inset_0_1px_0_rgba(255,255,255,0.28)]'
                  : 'bg-white text-slate-900 border-white shadow-sm'
                : `border-transparent ${textMuted} hover:bg-white/[0.05]`
            }`}
          >
            <span className="flex items-center gap-2">
              <Layers className="w-3.5 h-3.5 text-cyan-400" />{t('allProjects')}</span>
            <span className="text-[10px] opacity-75">{cards.length}</span>
          </button>

          {!groupOf(inspiration.id) && projectItem(inspiration)}

          {groupRows(false)}
          <button type="button" aria-haspopup="dialog"
            className="project-row w-full flex items-center gap-2 px-2.5 py-2 rounded-xl text-xs text-[color:var(--text-secondary)]"
            onClick={e => { e.stopPropagation(); setCreateFor(''); }}>
            <Plus size={15} aria-hidden="true" />{t('newProjectGroup')}
          </button>
        </div>

        {/* Active Projects with Live SVG Telemetry Sparklines */}
        <div className="space-y-2 pt-1">
          <div className={`px-2 flex items-center justify-between text-[10px] font-mono-tech uppercase tracking-wider ${textDim}`}>
            <span>{t('projects')}</span>
            <button type="button" aria-label={t('newProject')} title={t('newProject')} aria-haspopup="dialog"
              className="new-project-pill"
              onClick={e => {e.stopPropagation(); setCreatingProject(true);}}>+ NEW</button>

          </div>

          {projects.filter(p => !groupOf(p.id)).map(projectItem)}
        </div>
      </div>

      {overlays}
      {/* Bottom Dock Links: CONNECTORS & REMOTE SIMULATOR */}
      <div className={`pt-3 border-t space-y-1.5 ${darkMode ? 'border-white/[0.1]' : 'border-slate-900/10'}`}>
        <button
          onClick={() => setActiveView(activeView === 'CONNECTORS' ? 'KANBAN' : 'CONNECTORS')}
          className={`w-full flex items-center justify-between px-2.5 py-2 rounded-xl border text-xs font-mono-tech transition-all ${
            activeView === 'CONNECTORS'
              ? darkMode
                ? 'bg-cyan-500/20 border-cyan-400/50 text-cyan-200 shadow-[inset_0_1px_0_rgba(255,255,255,0.25)]'
                : 'bg-indigo-600 text-white border-indigo-600'
              : darkMode
              ? 'bg-white/[0.03] border-white/[0.09] text-slate-300 hover:border-cyan-400/40'
              : 'bg-white/50 border-white/80 text-slate-700 hover:border-indigo-300'
          }`}
        >
          <span className="flex items-center gap-2">
            <Sliders className="w-3.5 h-3.5 text-cyan-400" />{t('connectors')}</span>
          {!spaceId && <span className="text-[10px] px-1.5 py-0.5 rounded bg-emerald-500/20 text-emerald-400 font-semibold">
            {enabledCount} {t('enabled')}</span>}
        </button>

        {!spaceId && <button
          onClick={() => setActiveView(activeView === 'REMOTE' ? 'KANBAN' : 'REMOTE')}
          className={`w-full flex items-center justify-between px-2.5 py-2 rounded-xl border text-xs font-mono-tech transition-all ${
            activeView === 'REMOTE'
              ? darkMode
                ? 'bg-emerald-500/20 border-emerald-400/50 text-emerald-200 shadow-[inset_0_1px_0_rgba(255,255,255,0.25)]'
                : 'bg-emerald-600 text-white border-emerald-600'
              : darkMode
              ? 'bg-white/[0.03] border-white/[0.09] text-slate-300 hover:border-emerald-400/40'
              : 'bg-white/50 border-white/80 text-slate-700 hover:border-emerald-300'
          }`}
        >
          <span className="flex items-center gap-2">
            <Smartphone className="w-3.5 h-3.5 text-emerald-400" />{t('remoteShort')}</span>
          <span className="text-[10px] opacity-80">{t('im')}</span>
        </button>}
        {settings}
      </div>
    </aside>
  );
}
