import { useLayoutEffect, useMemo, useRef, useState } from 'react';
import { useKeyboard } from '../useKeyboard';
import { Search, GitMerge, ChevronRight } from 'lucide-react';
import { uiText } from '../../i18n';
import { offlineScope } from '../../api/offline';
import { mergeCount, MergeList } from '../../shared/monitor/MergeQueue';
import { runningTasks, boardLane } from '../../shared/spaces/boardModel';
import { useMobileRoute, listScroll, useListPositions } from './useMobileRoute';
import {
  MobileAttention,
  MobileCreate,
  MobileDock,
  MobileNavigation,
  MobileProjects,
  MobileWorkspaceHeader,
  type MobileTab,
} from './WorkspaceTabs';
import { ChoicePicker } from '../../ui/ChoicePicker';
import { useAppearance } from '../../useAppearance';
import { useWorkspace } from '../../shared/spaces/useWorkspace';
import type { WorkspaceProps } from '../../shared/spaces/SpaceWorkspace';
import { BoardContext } from '../../shared/topics/TopicActions';
import { TopicBoard } from '../topics/TopicBoard';
import { GoTo } from '../navigation/GoTo';
import { SessionPage } from '../session/SessionPage';
import { WorkspaceSettings } from '../settings/WorkspaceSettings';
import { Usage } from '../monitor/Usage';
import { TokenStatistics } from '../monitor/TokenStatistics';
import { CalaBot, BotTrigger } from '../bot/CalaBot';

export function IOSWorkspace(props: WorkspaceProps) {
  return <IOSSpace key={props.space.id} {...props} />;
}

function IOSSpace(props: WorkspaceProps) {
  const { space } = props;
  const appearance = useAppearance('17');
  const { t } = appearance;
  const [botOpen, setBotOpen] = useState(false);
  const route = useMobileRoute(space.id);
  const { mobileTab, setMobileTab, mobileProject, setMobileProject, lane, setLane, scope, activeTask, setActiveTask } =
    route;
  const returningTopic = useRef('');
  const allBoard = mobileTab === 'board';
  function enterProject(id: string) {
    setMobileProject(id === 'ALL' ? '' : id);
    setMobileTab(id === 'ALL' ? 'board' : 'projects');
  }
  const {
    workspace,
    view,
    setView,
    ready,
    index,
    progress,
    selectedTask,
    spacePicker,
    goTo,
    setGoTo,
    goToProps,
    botProps,
    body,
    board,
    settings,
    statistics,
    session,
    dialogs,
    openRadar,
    openStatistics,
    openArchive,
    showProject,
    queue,
    activity,
    openMerge,
    pending,
    openPending,
    openTask,
    clearWorkspaceScroll,
    newTopic,
  } = useWorkspace(props, appearance, {
    feedbackOnly: true,
    foldExecution: true,
    multiline: true,
    route,
    scroll: listScroll,
    projectTrigger: '.cala-mobile-header [data-trigger-style=title] button',
    reveal: () => setBotOpen(false),
    currentProject: (projects) =>
      mobileTab === 'projects' ? projects.find((p) => p.id === mobileProject)?.id : undefined,
    reconcileProjects: (projects) => setMobileProject((id) => (id && !projects.some((p) => p.id === id) ? '' : id)),
    enterProject,
    selectLane: setLane,
    selectProject(id, projects) {
      enterProject(id);
      const projectsInScope = id === 'ALL' ? projects : projects.filter((project) => project.id === id);
      setLane(
        projectsInScope.some((p) => p.attention)
          ? 'HITL'
          : projectsInScope.some((p) => p.working)
            ? 'EXECUTING'
            : projectsInScope.some((p) => p.total)
              ? 'SHIPPED'
              : 'HITL',
      );
    },
    returnToTopic(selected) {
      if (!showBoard) return;
      returningTopic.current = selected.id;
      if (selected.status !== 'archived') setLane(boardLane[selected.status]);
    },
  });
  useKeyboard(workspace);
  useListPositions(workspace, space.id, ready, route);
  const [layout, setLayout] = useState('');
  useLayoutEffect(() => {
    const root = workspace.current;
    if (!root) return;
    const update = () => setLayout(getComputedStyle(root).getPropertyValue('--workspace-layout').trim());
    update();
    const observer = new ResizeObserver(update);
    observer.observe(root);
    return () => observer.disconnect();
  }, [workspace]);
  useLayoutEffect(() => setBotOpen(false), [view, scope, activeTask]);
  const { projectSummaries, topicsById } = index;
  const working = useMemo(() => runningTasks(index, progress), [index, progress]);
  const boardProject =
    mobileTab === 'projects' ? projectSummaries.find((project) => project.id === mobileProject) : undefined;
  const showBoard = allBoard || Boolean(boardProject);
  // A Topic may move columns while the session is open. Follow it once on return.
  useLayoutEffect(() => {
    if (!returningTopic.current) return;
    const item = topicsById.get(returningTopic.current);
    returningTopic.current = '';
    if (item && (allBoard || item.project_id === mobileProject) && item.status !== 'archived')
      setLane(boardLane[item.status]);
  }, [topicsById, mobileProject, allBoard]);
  function selectMobileTab(tab: MobileTab) {
    clearWorkspaceScroll();
    if (tab === 'board' && !allBoard) {
      showProject('ALL');
      return;
    }
    setActiveTask('');
    setMobileTab(tab);
    setMobileProject('');
    setView('KANBAN');
  }
  const mobileNavigation = (
    <MobileNavigation
      tab={mobileTab}
      select={selectMobileTab}
      settings={() => setView('GENERAL_SETTINGS')}
      appearance={appearance}
    />
  );

  const mergeBadge = mergeCount(queue);
  const picker = <ChoicePicker {...spacePicker} triggerStyle="capsule" />;
  const content = (
    <>
      <MobileAttention
        merges={
          queue.pending.length || queue.uncertain.length || queue.merged.length || queue.checking ? (
            <details className="mobile-card mobile-merges">
              <summary>
                <GitMerge size={18} />
                <strong>{uiText('pendingMerge')}</strong>
                {mergeBadge !== null && <span className="mobile-count">{mergeBadge}</span>}
                <ChevronRight size={17} />
              </summary>
              <MergeList queue={queue} open={openMerge} />
            </details>
          ) : null
        }
        activity={activity}
        openResult={openMerge}
        items={pending}
        open={openPending}
        working={working}
        openWorking={(item, trigger) => openTask(item.topicId, item.id, false, undefined, trigger)}
        appearance={appearance}
        hidden={mobileTab !== 'attention'}
        loading={!ready}
      />
      <MobileProjects
        projects={projectSummaries}
        open={showProject}
        appearance={appearance}
        hidden={mobileTab !== 'projects' || showBoard}
        loading={!ready}
      />

      {ready && showBoard && (
        <TopicBoard
          {...board}
          inert={!!selectedTask}
          lane={lane}
          selectLane={(id) => {
            returningTopic.current = '';
            setLane(id);
          }}
        />
      )}
    </>
  );
  return (
    <div
      ref={workspace}
      data-session={Boolean(selectedTask && view === 'KANBAN')}
      data-theme={appearance.darkMode ? 'dark' : 'light'}
      className="workspace-app ios-app space-workspace relative flex flex-col overflow-hidden"
    >
      {dialogs}
      <div className="workspace-layout mobile-layout" data-bot={botOpen ? 'full' : undefined} data-search={goTo || undefined}>
        {view === 'KANBAN' && (
          <MobileWorkspaceHeader
            usage={
              <Usage
                container={workspace}
                popover={layout === 'wide'}
                key={statistics.initialScope}
                {...statistics}
                openStatistics={openStatistics}
              />
            }
            tab={mobileTab}
            appearance={appearance}
            spacePicker={picker}
            project={boardProject}
            projects={projectSummaries}
            openProject={showProject}
            back={() => setMobileProject('')}
            settings={() => setView('GENERAL_SETTINGS')}
            projectActions={
              showBoard && (
                <BoardContext
                  radarPending={boardProject?.radar_pending}
                  onRadar={boardProject ? () => openRadar(boardProject.id) : undefined}
                  name={boardProject?.name || t('allProjects')}
                  onCreate={allBoard ? () => goToProps.create('', 'ALL') : undefined}
                  onArchive={openArchive}
                  onStatistics={openStatistics}
                />
              )
            }
          />
        )}

        {body({
          obscured: botOpen,
          statisticsPage: <TokenStatistics {...statistics} />,
          settingsPage: <WorkspaceSettings {...settings} />,
          children: content,
          sessionPage: session && (
            <SessionPage
              {...session}
              key={session.raceView?.round.race.id ?? activeTask}
              navigation={mobileNavigation}
              obscured={botOpen}
              cachedAttention={
                offlineScope()
                  ? pending.find(
                      (p) =>
                        p.id === activeTask && (!session.attentionRequest || p.requestId === session.attentionRequest),
                    )?.requestTitle
                  : undefined
              }
            />
          ),
        })}
        <CalaBot
          {...botProps}
          container={workspace}
          open={botOpen}
          change={setBotOpen}
          voiceSettings={() => {
            setBotOpen(false);
            botProps.voiceSettings();
          }}
        />
        {view === 'KANBAN' && !botOpen && (
          <MobileDock
            action={
              !selectedTask &&
              (boardProject ? (
                <MobileCreate label={t('newTopic')} onClick={() => newTopic(boardProject.id)} />
              ) : (
                <button className="duo-goto-trigger" aria-label={uiText('goTo')} onClick={() => setGoTo(true)}>
                  <Search size={22} />
                  <span className="mobile-nav-label">{uiText('search')}</span>
                </button>
              ))
            }
            bot={<BotTrigger open={botOpen} change={setBotOpen} />}
            tab={mobileTab}
            select={selectMobileTab}
            count={activity.count}
            unread={!!activity.unread.length}
            appearance={appearance}
          />
        )}
      </div>
      {goTo && (
        <GoTo
          {...goToProps}
          close={() => {
            setGoTo(false);
            requestAnimationFrame(() =>
              workspace.current?.querySelector<HTMLButtonElement>('.duo-goto-trigger')?.focus(),
            );
          }}
        />
      )}
    </div>
  );
}
