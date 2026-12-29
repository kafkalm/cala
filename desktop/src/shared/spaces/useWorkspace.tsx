import { replyChange } from '../session/replyReview';
import { RecentMap } from '../../ui/RecentMap';
import { currentLocale, uiText } from '../../i18n';
import { RaceSessionAction } from '../topics/RaceRound';
import { pendingRaces, pickTopicSession, raceBoard, sessionState } from '../topics/raceBoard';
import { hasOpenTopicRace } from '../topics/raceDraft';
import { useWorkspaceScroll } from './useWorkspaceScroll';
import type { useWorkspaceRoute } from './useWorkspaceRoute';
import { TopicSources, TopicSourcesDialog } from '../topics/TopicSources';
import type { ReadingPosition } from '../../ui/readingPosition';
import { useBotClient, type Setting } from '../bot/useBotClient';
import type { Destination, SearchHit } from '../navigation/useGoTo';
import { TopicArchive } from '../topics/TopicArchive';
import { archiveDestination, findArchived } from '../topics/archive';
import { TopicActions, ArchiveReceipt } from '../topics/TopicActions';
import { RadarPage } from '../projects/RadarPage';
import { workspaceKey, workspaceRef } from '../../api/workspaceSnapshot';
import { TopicExecutionCard } from '../topics/TopicExecutionCard';
import React, { Activity, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import type { SettingsProps } from '../settings/SettingsContent';
import { Folder } from 'lucide-react';
import { sessionMotion } from '../../ui/sessionMotion';
import type { SessionProps } from '../session/SessionFrame';
import type { ForkSource, SessionTask } from '../session/transcript';
import { titleFromPrompt } from '../topics/topicTitle';
import { TopicCreateDialog, type CreatedTopic } from '../topics/TopicCreateDialog';
import { ForwardDialog, type ForwardCandidate } from '../session/ForwardDialog';
import type { ForwardReceipt, MessageReference } from '../session/references';
import type { DraftAttachment } from '../../api/attachments';
import { previewState } from '../topics/taskPreview';
import { taskHeading } from '../topics/raceDraft';
import type { Topic as BoardCard } from '../topics/topic';
import {
  type PendingTask,
  type ArchiveReceiptCard,
  activityGroups,
  boardTaskStatus,
  indexBoard,
  boardView,
  type Snapshot,
  boardLane,
  searchDestinations,
  boardDestination,
  cardProgress,
} from './boardModel';
import { meshDevices } from '../../api/mesh';
import { useWorkspaceSnapshot } from './useWorkspaceSnapshot';
import type { Appearance } from '../../useAppearance';
import { topicAgentChoice, type NamedProject, type NewProject } from '../projects/project';
import { defaultSpaceIcon, workspaceApi as host, workspaceError } from '../../api/workspace';
import { newId } from '../../ui/newId';
import type { BotTarget } from '../bot/BotMessage';

import type { WorkspaceProps, WorkspaceTarget } from './SpaceWorkspace';

type Navigation = {
  topicSchedules?: (topic: string, count: number) => React.ReactNode;
  Discussion: React.ComponentType<import('../topics/Criteria').DiscussionProps>;
  fullscreenClick?: (event: React.MouseEvent) => boolean;
  sessionExpanded?: boolean;
  feedbackOnly?: boolean;
  botHost?: string;
  foldExecution?: boolean;
  branchSheet?: boolean;
  multiline?: boolean;
  route: ReturnType<typeof useWorkspaceRoute>;
  scroll: Parameters<typeof useWorkspaceScroll>[1];
  projectTrigger: string;
  onNavigate?: () => void;
  currentProject?: (projects: ReturnType<typeof indexBoard>['projectSummaries']) => string | undefined;
  receiveTasks?: (tasks: Snapshot['tasks']) => void;
  reconcileProjects?: (projects: Snapshot['projects']) => void;
  enterProject?: (id: string) => void;
  selectProject?: (id: string, projects: ReturnType<typeof indexBoard>['projectSummaries']) => void;
  selectLane?: (lane: string) => void;
  returnToTopic?: (topic: Snapshot['topics'][number]) => void;
  reveal: () => void;
  clientSettings?: Record<string, Setting>;
};
export function useWorkspace(
  { space, spaces, select, applySpace, refreshSpaces, pendingDestination }: WorkspaceProps,
  appearance: Appearance,
  nav: Navigation,
) {
  const workspace = useRef<HTMLDivElement>(null);
  const { scope, setScope, topic, setTopic, activeTask, setActiveTask } = nav.route;
  const { reveal: alongside } = nav;
  const [view, setCurrentView] = useState('KANBAN');
  const archiveVisit = useRef<BotTarget | null>(null);
  function setView(next: React.SetStateAction<string>) {
    archiveVisit.current = null;
    nav.onNavigate?.();
    setCurrentView(next);
  }
  const { t } = appearance;
  const [settingsProject, setSettingsProject] = useState('');
  const [goTo, setGoTo] = useState(false);
  const [locationVisit, setLocationVisit] = useState<{ id: string; race?: string }>();
  const located = locationVisit?.id;
  const [createProject, setCreateProject] = useState<string>();
  // Cards remount when completion moves a Topic to a different lane.
  const cardExpansion = useMemo(() => new RecentMap<boolean>(200), []);
  const [forkSource, setForkSource] = useState<ForkSource>();
  const [sourceTopic, setSourceTopic] = useState<string | null>(null);
  const [error, setError] = useState('');
  const [editor, setEditor] = useState<'' | 'task' | 'topic'>('');
  const [input, setInput] = useState('');
  const projectId = scope === 'INSPIRATION' ? space.inspiration_id : scope;
  const { snapshot, progress, setSnapshot, invalidate, refresh, poll, syncAfterWrite, syncError, lastSync } =
    useWorkspaceSnapshot(space.id, workspaceRef(projectId).id, nav.reconcileProjects, setActiveTask, nav.receiveTasks);
  const { rememberWorkspaceScroll, returnFocus, clearWorkspaceScroll } = useWorkspaceScroll(
    workspace,
    nav.scroll,
    activeTask,
  );
  const relatedHistory = useRef<string[]>([]);
  const sessionReading = useMemo(() => new RecentMap<ReadingPosition>(200), []);
  const [adoption, setAdoption] = useState<{ task: string; origin: DOMRect }>();
  const [emptyFullscreen, setEmptyFullscreen] = useState(false);
  const quickSubmission = useRef<{ project: string; prompt: string; key: string }>(null);
  const [focus, setAttention] =
    useState<{ visit: number; match?: SearchHit; request?: string; compare?: boolean; chatOnly?: boolean; checks?:boolean; expanded?: boolean }>({ visit: 0 });
  const { visit: attentionVisit, request: attentionRequest, compare } = focus;
  function focusSession(
    attention: boolean | 'compare' | 'checks',
    request?: string,
    expanded?: boolean,
    match?: SearchHit,
    chatOnly?: boolean,
  ) {
    setAttention(({ visit }) => ({
      visit: attention === true ? visit + 1 : 0,
      match,
      compare: attention === 'compare',
      chatOnly,
      checks: attention === 'checks',
      expanded,
      request,
    }));
  }
  const [executionHost, setExecutionHost] = useState(() => workspaceRef(topic).hostId);
  const ready = Boolean(snapshot);
  function edit(mode: 'task' | 'topic', value = '') {
    rememberWorkspaceScroll();
    setCreateProject(undefined);
    setInput(value);
    setError('');
    setEditor(mode);
  }
  async function startTask(created: SessionTask) {
    const createdKey = workspaceKey(executionHost, created.id);
    returnFocus.current = { task: createdKey };
    // A poll started before creation must not close the new session while run is pending.
    invalidate();
    setSnapshot(
      (current) =>
        current && {
          ...current,
          tasks: [
            ...current.tasks.filter((task) => task.id !== createdKey),
            { ...created, id: createdKey, topic_id: topic },
          ],
        },
    );
    setEmptyFullscreen(false);
    focusSession(false, undefined, nav.sessionExpanded || emptyFullscreen);
    setActiveTask(createdKey);
    try {
      await host('run', { id: created.id, hostId: executionHost });
      await syncAfterWrite();
    } catch (e) {
      setError(workspaceError(e));
    }
  }
  const index = useMemo(
    () =>
      indexBoard(
        snapshot && {
          ...snapshot,
          projects: snapshot.projects.map((p) =>
            p.id === space.inspiration_id ? { ...p, name: t('inspiration') } : p,
          ),
        },
      ),
    [snapshot, space.inspiration_id, appearance.locale],
  );
  const { projects, topicsById, projectsById, tasksByTopic, projectSummaries } = index;
  function openMerge(item: { topicId: string; taskId: string }, trigger?: HTMLElement) {
    setView('KANBAN');
    openTask(item.topicId, item.taskId, false, undefined, trigger);
  }
  const sessionApi = useCallback(
    async <T,>(op: string, args?: unknown) => {
      const result = await host<T>(op, { ...(args as object), hostId: executionHost });
      if (op === 'run') setError('');
      return result;
    },
    [executionHost],
  );
  const selected = topicsById.get(topic);
  const task = index.tasksById.get(activeTask);
  const selectedTask = selected && task?.topic_id === selected.id ? task : undefined;
  function sessionRace(): Pick<SessionProps, 'raceAction' | 'raceView'> | null {
    if (!selectedTask || !selected?.races?.length) return null;
    const board = raceBoard(tasksByTopic.get(selected.id) || [], selected.races);
    for (const round of board.current) {
      const index = round.groups.findIndex((group) => group.some((t) => t.id === selectedTask.id));
      if (index < 0) continue;
      function adopted(id: string, origin: DOMRect) {
        const task = workspaceKey(executionHost, id);
        relatedHistory.current = [];
        setAdoption({ task, origin });
        focusSession(false);
        setActiveTask(task);
      }
      return {
        raceAction: respond => (
          <RaceSessionAction respond={round.groups[index][0].id===selectedTask.id?respond:undefined} key={round.race.id} round={round} index={index}
            hostId={executionHost} api={host} refresh={refresh} onAdopted={adopted} />
        ),
        raceView: round.groups[index][0].id === selectedTask.id ? {
          round, index, adopted, compare, chatOnly: focus.chatOnly, checks: focus.checks,
          select(target, attention = false) {
            relatedHistory.current = round.race.roots.includes(workspaceRef(target.id).id)
              ? [] : [activeTask, target.id];
            focusSession(attention, attention ? target.attention?.request_id : undefined, nav.sessionExpanded, undefined, focus.chatOnly);
            setActiveTask(target.id);
          },
        } : undefined,
      };
    }
    return null;
  }
  function openTask(
    topicId: string,
    taskId: string,
    attention: boolean | 'compare' | 'checks' = false,
    requestId?: string,
    trigger?: HTMLElement,
    { event, match, expanded: forceExpanded, chatOnly }: { event?: React.MouseEvent; match?: SearchHit; expanded?: boolean; chatOnly?: boolean } = {},
  ) {
    const expanded = forceExpanded ?? (event && nav.fullscreenClick?.(event));
    relatedHistory.current = [];
    setAdoption(undefined);
    setEmptyFullscreen(false);
    rememberWorkspaceScroll();
    returnFocus.current = { trigger, task: taskId };
    sessionMotion(() => {
      setTopic(topicId);
      setExecutionHost(workspaceRef(topicId).hostId);
      setActiveTask(taskId);
      focusSession(attention, requestId, expanded, match, chatOnly);
    }, 'open');
  }
  function openTopicFullscreen(topicId: string, trigger?: HTMLElement) {
    const item = topicsById.get(topicId);
    if (!item) return;
    setLocationVisit(undefined);
    const { cardTasks } = cardProgress(item, tasksByTopic.get(topicId) || [], progress);
    const target = pickTopicSession(cardTasks, item.entry_task_id);
    if (target) {
      const needsAttention = sessionState(target) === 'attention';
      openTask(topicId, target.id, needsAttention, target.attention?.request_id, trigger, {
        expanded: true,
        chatOnly: true,
      });
      return;
    }
    relatedHistory.current = [];
    setAdoption(undefined);
    rememberWorkspaceScroll();
    returnFocus.current = { trigger };
    sessionMotion(() => {
      setTopic(topicId);
      setExecutionHost(workspaceRef(topicId).hostId);
      setActiveTask('');
      setEmptyFullscreen(true);
      focusSession(false, undefined, true);
    }, 'open');
  }
  function finishTopicCreation(result: CreatedTopic, hostId: string) {
    const project = workspaceKey(hostId, result.topic.project_id),
      topicId = workspaceKey(hostId, result.topic.id);
    if (result.race) {
      setScope(project);
      setView('KANBAN');
      setTopic(topicId);
      setActiveTask('');
      setLocationVisit({ id: topicId, race: result.race });
      nav.enterProject?.(project);
      nav.selectLane?.('EXECUTING');
      void syncAfterWrite();
      return;
    }
    const taskId = workspaceKey(hostId, result.task.id);
    if (project === projectId) rememberWorkspaceScroll();
    else clearWorkspaceScroll();
    returnFocus.current = { task: taskId };
    sessionMotion(() => {
      setSnapshot(
        (current) =>
          current && {
            ...current,
            topics: current.topics.some((t) => t.id === topicId)
              ? current.topics
              : [...current.topics, { ...result.topic, id: topicId, project_id: project, status: 'working' }],
            tasks: current.tasks.some((t) => t.id === taskId)
              ? current.tasks
              : [...current.tasks, { ...result.task, id: taskId, topic_id: topicId }],
          },
      );
      setExecutionHost(hostId);
      setTopic(topicId);
      setActiveTask(taskId);
      setScope(project);
      setView('KANBAN');
      focusSession(false);
      nav.enterProject?.(project);
      nav.selectLane?.('EXECUTING');
    }, 'open');
    void syncAfterWrite();
  }
  async function quickCreate(prompt: string, projectKey: string) {
    const project = projectsById.get(projectKey);
    if (!project) return;
    const { id, hostId } = workspaceRef(projectKey);
    if (quickSubmission.current?.project !== projectKey || quickSubmission.current.prompt !== prompt)
      quickSubmission.current = { project: projectKey, prompt, key: newId() };
    const result = await host<CreatedTopic>('startTopic', {
      hostId,
      project_id: id,
      title: titleFromPrompt(prompt),
      auto_title: true,
      prompt,
      ...topicAgentChoice(project),
      idempotencyKey: quickSubmission.current.key,
    });
    quickSubmission.current = null;
    finishTopicCreation(result, hostId);
  }
  function showProject(id: string) {
    clearWorkspaceScroll();
    setLocationVisit(undefined);
    nav.selectProject?.(id, projectSummaries);
    setScope(id);
    setTopic('');
    setActiveTask('');
    setEmptyFullscreen(false);
    setView((current) => (current === 'ARCHIVED' || current === 'TOKEN_STATISTICS' ? current : 'KANBAN'));
  }
  async function addProject(p: NewProject) {
    const saved = await host<NamedProject>('project', {
      space_id: space.id,
      name: p.name,
      icon: p.icon,
      workdir: p.workdir,
      clone_url: p.clone_url,
      default_agent: p.default_agent,
      default_provider_id: p.default_provider_id,
      default_model: p.default_model || null,
      default_reasoning_effort: p.default_reasoning_effort,
      default_service_tier: p.default_service_tier,
    });
    setSnapshot((current) =>
      current && !current.projects.some((project) => project.id === saved.id)
        ? { ...current, projects: [...current.projects, saved] }
        : current,
    );
    void syncAfterWrite();
    return saved.id;
  }
  const [undoCards, setUndoCards] = useState<ArchiveReceiptCard[]>([]);
  const { filteredCards, receipts, visibleBoardRows, pending: taskPending } = useMemo(
    () => boardView(index, projectId, undoCards, snapshot?.requests),
    [index, projectId, undoCards, snapshot?.requests],
  );
  useEffect(() => setUndoCards([]), [projectId, view]);
  const pending = useMemo(() => taskPending.concat(pendingRaces(index)), [taskPending, index]);
  function openPending(item: PendingTask, trigger?: HTMLElement) {
    setView('KANBAN');
    openTask(item.topicId, item.id, item.kind === 'pendingRace' ? 'compare' : true, item.requestId, trigger);
  }
  const groups = useMemo(() => activityGroups(index, pending), [index, pending]);
  const activity = {
    ...groups,
    async markAllRead() {
      const hosts = new Map<string, Record<string, number>>();
      for (const item of groups.unread) {
        const { hostId, id } = workspaceRef(item.taskId);
        const events = hosts.get(hostId) ?? {};
        events[id] = item.event;
        hosts.set(hostId, events);
      }
      try {
        await Promise.all([...hosts].map(([hostId, events]) => host('markRead', { hostId, events })));
        await syncAfterWrite();
      } catch (e) {
        setError(workspaceError(e));
      }
    },
  };
  const statisticsFocus = useRef('');
  function openRadar(id: string) {
    rememberWorkspaceScroll();
    setSettingsProject(id === 'INSPIRATION' ? space.inspiration_id : id);
    setView('RADAR');
  }
  function openStatistics() {
    statisticsFocus.current = document.querySelector('.statistics-nav:is(:focus,[aria-expanded=true])')
      ? '.statistics-nav'
      : document.activeElement?.matches('.wm-cell')
        ? '.wm-cell[data-kind=monitorUsage]'
        : '.board-overflow-trigger';
    rememberWorkspaceScroll();
    setView('TOKEN_STATISTICS');
  }
  function backToBoard(selector: string) {
    setView('KANBAN');
    requestAnimationFrame(() =>
      workspace.current?.querySelector<HTMLButtonElement>(selector)?.focus({ preventScroll: true }),
    );
  }
  function openArchive() {
    setLocationVisit(undefined);
    setActiveTask('');
    setView('ARCHIVED');
  }
  const destinations = useMemo(
    () => (goTo ? searchDestinations(index, space.name) : []),
    [goTo, index, space.name],
  );
  function visit(item: Destination, requestId?: string) {
    const { match } = item;
    setGoTo(false);
    setView(item.archived ? 'ARCHIVED' : 'KANBAN');
    if (item.kind === 'project') {
      showProject(item.projectId);
      requestAnimationFrame(() =>
        workspace.current?.querySelector<HTMLButtonElement>(nav.projectTrigger)?.focus(),
      );
      return;
    }
    // A new search destination supersedes the point we left when opening the old session.
    clearWorkspaceScroll();
    setScope(item.projectId);
    nav.enterProject?.(item.projectId);
    if (item.kind === 'task' && !item.archived) {
      setLocationVisit(undefined);
      openTask(item.topicId!, item.id, !!requestId, requestId, undefined, { match });
      return;
    }
    setActiveTask('');
    setLocationVisit({ id: item.kind === 'task' ? item.topicId! : item.id });
  }
  // A newly started race enters the board with the next Core snapshot.
  const locatedTopic = located ? topicsById.get(located) : undefined;
  const locationReady =
    !!locatedTopic &&
    (!locationVisit?.race || !!locatedTopic.races?.some((r) => r.id === locationVisit.race));
  useLayoutEffect(() => {
    if (!locationVisit || !locationReady) return;
    const target = topicsById.get(locationVisit.id);
    if (target?.status === 'archived' && view !== 'ARCHIVED') {
      setView('ARCHIVED');
      setLocationVisit({ id: target.id });
      return;
    }
    if (target && target.status !== 'archived') nav.selectLane?.(boardLane[target.status]);
    const node = document.getElementById((view === 'ARCHIVED' ? 'archive-' : 'topic-') + locationVisit.id);
    if (!node) return;
    const details = node.querySelector('details');
    if (details) details.open = true;
    // Distant rows acquire their actual height as they enter the viewport.
    // Jump directly there so intermediate layout changes cannot interrupt a long scroll.
    const nearby = Math.abs(node.getBoundingClientRect().top - window.innerHeight / 2) < window.innerHeight;
    const smooth = nearby && !matchMedia('(prefers-reduced-motion: reduce)').matches;
    node.scrollIntoView({ block: 'center', behavior: smooth ? 'smooth' : 'instant' });
    node.focus({ preventScroll: true });
  }, [locationVisit, locationReady]);
  const globalCards = view === 'CARD_EXTENSIONS';
  const exampleTopic =
    globalCards || !!settingsProject
      ? snapshot?.topics.find(
          (t) =>
            t.status !== 'archived' &&
            (globalCards ? !workspaceRef(t.project_id).hostId : t.project_id === settingsProject),
        )
      : undefined;
  const settingsKey = globalCards ? exampleTopic?.project_id || space.inspiration_id : settingsProject;
  const settingsTarget = workspaceRef(settingsKey);
  const settingsItem = projectsById.get(settingsKey);
  const settingsProjectData = settingsItem
    ? {
        ...settingsItem,
        id: settingsTarget.id,
        cardContext: exampleTopic
          ? { topic: exampleTopic, tasks: tasksByTopic.get(exampleTopic.id) ?? [] }
          : undefined,
      }
    : undefined;
  async function openSettingsTopic(id: string, stillSelected: () => boolean) {
    await refresh();
    if (!stillSelected()) return;
    const key = workspaceKey(settingsTarget.hostId, id);
    const archived = !topicsById.has(key) && (await findArchived(host, space.id, key));
    if (!stillSelected()) return;
    nav.enterProject?.(settingsProject);
    setLocationVisit({ id: key });
    setScope(settingsProject);
    setView(archived ? 'ARCHIVED' : 'KANBAN');
    setTopic(key);
    setActiveTask('');
  }

  const spacePicker = {
    label: uiText('spaceLabel'),
    hideLabel: true,
    value: space.id,
    onChange: select,
    refresh: refreshSpaces,
    items: spaces.map((s) => ({
      value: s.id,
      label: s.name,
      icon: (
        <span aria-hidden="true" className="space-icon">
          {s.icon || defaultSpaceIcon}
        </span>
      ),
    })),
  };
  function scheduleDestination(item:Destination,target: WorkspaceTarget) {
    return target.event && target.taskId ? {...item,match:{task:target.taskId,event:target.event,query:''}} : item;
  }
  function revealTarget(target: WorkspaceTarget) {
    archiveVisit.current = null;
    pendingDestination.current = undefined;
    if (target.space && target.space !== space.id) {
      if (!spaces.some((s) => s.id === target.space)) return false;
      pendingDestination.current = target;
      if (!target.standalone) alongside();
      select(target.space);
      return true;
    }
    const nativeId = target.taskId || target.topicId || target.projectId;
    const destination = boardDestination(index, space.name, target);
    if (!destination) {
      if (!nativeId) return false;
      pendingDestination.current = target;
      void refresh().catch((err) => {
        if (pendingDestination.current !== target) return;
        pendingDestination.current = undefined;
        setError(workspaceError(err));
      });
      if (!target.standalone) alongside();
      return true;
    }
    if (!target.standalone) alongside();
    visit(scheduleDestination(destination,target), target.requestId);
    return true;
  }
  useEffect(() => {
    const target = pendingDestination.current;
    if (!target || !snapshot || (target.space && target.space !== space.id)) return;
    pendingDestination.current = undefined;
    const destination = boardDestination(index, space.name, target);
    if (destination) {
      if (!target.standalone) alongside();
      visit(scheduleDestination(destination,target), target.requestId);
    } else if (target.taskId || target.topicId) {
      const key = target.taskId || target.topicId!;
      archiveVisit.current = target;
      void findArchived(host, space.id, key).then(
        (item) => {
          if (archiveVisit.current !== target) return;
          if (item) visit(archiveDestination(item, projects));
          else setError(uiText('botMissing'));
        },
        (err) => {
          if (archiveVisit.current === target) setError(workspaceError(err));
        },
      );
    } else setError(uiText('botMissing'));
  }, [snapshot]);
  const goToProps = {
    space,
    projects,
    items: destinations,
    unavailable: Boolean(snapshot?.unavailable?.length),
    open: visit,
    settings: () => {
      setGoTo(false);
      setView('GENERAL_SETTINGS');
    },
    create: (query: string, project: string) => {
      setGoTo(false);
      setView('KANBAN');
      edit('topic', query);
      setCreateProject(project === 'ALL' ? '' : workspaceRef(project).id);
      setExecutionHost(project === 'ALL' ? '' : workspaceRef(project).hostId);
    },
  };

  const currentProject = nav.currentProject
    ? nav.currentProject(projectSummaries)
    : scope === 'ALL'
      ? undefined
      : projectId;
  const botProject =
    editor === 'topic'
      ? createProject
        ? workspaceKey(executionHost, createProject)
        : undefined
      : ['RADAR', 'PROJECT_SETTINGS', 'PROJECT_AGENT', 'PROJECT_RADAR'].includes(view)
        ? settingsProject
        : selectedTask
          ? selected?.project_id
          : currentProject;
  const client = useBotClient(
    {
      botHost: nav.botHost,
      appearance,
      space: space.id,
      ready,
      view: editor === 'topic' ? 'new_topic' : view.toLowerCase(),
      project: botProject,
      topic: selectedTask ? topic : undefined,
      task: selectedTask?.id,
      located,
      request: attentionRequest,
      reveal: revealTarget,
      hasProject: (id) => projectsById.has(id),
      switchSpace: (id) => {
        if (!spaces.some((s) => s.id === id)) return false;
        select(id);
        return true;
      },
      refresh: async () => {
        await syncAfterWrite();
        void refreshSpaces.onOpen();
      },
      navigate: (destination, project) => {
        if (project && !projectsById.has(project)) throw Error(t('botMissing'));
        alongside();
        if (destination === 'radar' && project) {
          openRadar(project);
          return;
        }
        if (destination === 'new_topic' && project) {
          goToProps.create('', project);
          return;
        }
        if (['project_settings', 'project_agent', 'project_radar'].includes(destination) && project)
          setSettingsProject(project);
        if (destination === 'kanban' || destination === 'archived' || destination === 'token_statistics') {
          if (project || destination === 'kanban') showProject(project || 'ALL');
        }
        if (destination === 'token_statistics') {
          openStatistics();
          return;
        }
        if (destination === 'archived') {
          openArchive();
          return;
        }
        setView(destination.toUpperCase());
      },
    },
    nav.clientSettings,
  );
  const receiptNodes = useMemo(
    () =>
      new Map<string, React.ReactNode>(
        receipts.map((card) => [
          card.id,
          <ArchiveReceipt
            key={card.id}
            title={card.title || ''}
            schedules={card.schedules}
            restore={async () => {
              const ref = workspaceRef(card.id);
              await host('archiveTopic', { id: ref.id, hostId: ref.hostId, archived: false });
              await refresh();
              setUndoCards((rows) => rows.filter((row) => row.id !== card.id));
              requestAnimationFrame(() =>
                document.getElementById('topic-' + card.id)?.focus({ preventScroll: true }),
              );
            }}
            dismiss={() =>
              setUndoCards((rows) =>
                rows
                  .filter((row) => row.id !== card.id)
                  .map((row) =>
                    row.position != null && card.position != null && row.position > card.position
                      ? { ...row, position: row.position - 1 }
                      : row,
                  ),
              )
            }
          />,
        ]),
      ),
    [receipts, refresh],
  );
  const board = {
    projectId,
    async moveSession(id: string, done: boolean) {
      const task = index.tasksById.get(id);
      const change = task && replyChange(task);
      if (!change || !!change.dismissed !== done) return;
      try {
        await host('replyReview', { ...workspaceRef(id), ...change });
        await syncAfterWrite();
      } catch (e) {
        setError(workspaceError(e));
      }
    },
    locationVisit,
    selected: topic,
    appearance,
    cards: visibleBoardRows,
    receipts: receiptNodes,
    renderCard: (card: BoardCard) => {
      const { item, cardTasks } = cardProgress(
        topicsById.get(card.id)!,
        tasksByTopic.get(card.id) || [],
        progress,
      );
      const project = projectsById.get(item.project_id);
      const schedules = cardTasks.reduce((n, task) => n + (task.schedule_count || 0), 0);
      const races = item.races || [];
      const rounds = races.length ? raceBoard(cardTasks, races) : undefined;
      return (
        <TopicExecutionCard
          expansion={cardExpansion}
          rounds={rounds}
          topic={item}
          order={project?.card_extensions}
          zones={project?.card_extension_zones}
          api={host}
          refresh={syncAfterWrite}
          schedules={nav.topicSchedules?.(item.id, schedules)}
          actions={(anchor, closeContext, canReview) => (
            <TopicActions
              anchor={anchor}
              closeContext={closeContext}
              canReview={canReview}
              onArchived={() => {
                const position = visibleBoardRows.indexOf(card);
                setUndoCards((rows) => [...rows.filter((row) => row.id !== card.id), { ...card, position, schedules }]);
              }}
              onOpenFullscreen={nav.fullscreenClick ? (trigger) => openTopicFullscreen(card.id, trigger) : undefined}
              onSources={() => setSourceTopic(item.id)}
              topic={item}
              api={host}
              refresh={syncAfterWrite}
              startable={!cardTasks.length || cardTasks.some((task) => task.status === 'queued')}
            />
          )}
          key={card.id}
          title={card.titleKey ? t(card.titleKey) : card.title}
          projectHeading={
            scope === 'ALL' && (
              <span className="topic-project">
                <span aria-hidden="true">{project?.icon || <Folder size={16} />}</span>
                <span title={project?.name || item.project_id}>{project?.name || item.project_id}</span>
              </span>
            )
          }
          tasks={cardTasks}
          activeTask={activeTask}
          snapshotAt={item.snapshot_at ?? snapshot?.snapshot_at}
          onAttention={(task, trigger, event) =>
            openTask(card.id, task.id, true, task.attention?.request_id, trigger, { event })
          }
          onTask={(task, trigger, event, checks) => openTask(card.id, task.id, checks ? 'checks' : false, undefined, trigger, { event })}
          onOpenFullscreen={nav.fullscreenClick ? (trigger) => openTopicFullscreen(card.id, trigger) : undefined}
          onAdd={(source) => {
            setForkSource(source);
            setExecutionHost(workspaceRef(card.id).hostId);
            setTopic(card.id);
            edit('task');
          }}
        />
      );
    },
  };

  const settings = {
    openRemoteProject: async (hostId, project) => {
      await refresh();
      showProject(workspaceKey(hostId, project.id));
    },
    voiceBack: selectedTask ? () => setView('KANBAN') : undefined,
    projects,
    openProject: (id) => {
      setSettingsProject(id);
      setView('PROJECT_SETTINGS');
    },
    view,
    setView,
    appearance,
    api: host,
    space,
    applySpace,
    project: settingsProjectData,
    hostId: view === 'SUBSCRIPTIONS' ? workspaceRef(projectId).hostId : settingsTarget.hostId,
    refresh,
    openTopic: openSettingsTopic,
    back: () => setView('KANBAN'),
  } satisfies SettingsProps;
  const statistics = {
    usageRevision: view === 'TOKEN_STATISTICS' && snapshot
      ? snapshot.topics.reduce((sum, topic) =>
          sum + (progress?.topics[topic.id]?.usage?.total_tokens ?? topic.usage?.total_tokens ?? 0), 0)
      : undefined,
    api: host,
    space: space.id,
    initialScope: currentProject || 'ALL',
    projects: projects.map((p) => ({
      ...p,
      deviceName: p.deviceName || index.projectDevices.get(p.id)?.name,
    })),
    back: () => backToBoard(statisticsFocus.current),
  };
  const [forwardState, setForwardState] = useState<{
    entryId: string;
    sourceTaskId: string;
    sourceTopicId: string;
    sourceHostId: string;
    sourceProjectId: string;
    reference: MessageReference;
    prompt: string;
    files: DraftAttachment[];
    mode: 'pick' | 'create';
  } | null>(null);
  const [forwardReceipt, setForwardReceipt] = useState<{ taskId: string; receipt: ForwardReceipt }>();
  useEffect(() => {
    if (!forwardReceipt) return;
    const timer = setTimeout(() => setForwardReceipt(undefined), 10000);
    return () => clearTimeout(timer);
  }, [forwardReceipt]);
  useEffect(() => {
    setForwardReceipt((current) => (current?.taskId === activeTask ? current : undefined));
  }, [activeTask]);

  const multiDevice =
    meshDevices().length > 1 ||
    projects.some((p) => !!workspaceRef(p.id).hostId) ||
    (snapshot?.topics ?? []).some((t) => !!workspaceRef(t.id).hostId || !!t.hostId) ||
    (snapshot?.unavailable?.length ?? 0) > 0;
  const forwardCandidates = useMemo<ForwardCandidate[]>(() => {
    if (!forwardState || forwardState.mode !== 'pick') return [];
    const list: ForwardCandidate[] = [];
    for (const item of snapshot?.tasks ?? []) {
      if (item.id === forwardState.sourceTaskId || item.race_state === 'inactive') continue;
      const itemTopic = topicsById.get(item.topic_id);
      if (!itemTopic || itemTopic.status === 'archived') continue;
      const itemProject = projectsById.get(itemTopic.project_id);
      const ref = workspaceRef(item.id);
      const topicRef = workspaceRef(itemTopic.id);
      list.push({
        id: item.id,
        rawId: ref.id,
        topicId: itemTopic.id,
        rawTopicId: topicRef.id,
        hostId: ref.hostId,
        projectId: itemTopic.project_id,
        projectName: itemProject?.name || itemTopic.project_id,
        deviceName: multiDevice ? (itemTopic.device?.name || itemProject?.deviceName) : undefined,
        topicTitle: itemTopic.title,
        title: taskHeading(item, undefined, itemTopic),
        agent: item.session.agent,
        model: item.session.model,
        status: item.status,
        boardState: previewState(boardTaskStatus(item)),
        offline: itemTopic.device?.state === 'offline',
        sameTopic: item.topic_id === forwardState.sourceTopicId,
      });
    }
    return list;
  }, [forwardState, snapshot?.tasks, topicsById, projectsById, multiDevice]);

  const openReference = useCallback(
    (reference: MessageReference, trigger: HTMLElement) => {
      const targetHost = reference.source_host_id ?? executionHost ?? '';
      const qualified = workspaceKey(targetHost, reference.source_task_id);
      const target = index.tasksById.get(qualified) ?? index.tasksById.get(reference.source_task_id);
      if (!target) return;
      openTask(target.topic_id, target.id, false, undefined, trigger, {
        match: reference.source_event_id
          ? { event: reference.source_event_id, query: '', task: target.id }
          : undefined,
      });
    },
    [executionHost, index.tasksById],
  );

  const session =
    selected && selectedTask
      ? ({
          ...sessionRace(),
          adoptionOrigin: adoption?.task === activeTask && selected.races?.some(r => r.decision === workspaceRef(activeTask).id)
            ? adoption.origin : undefined,
          visible: view === 'KANBAN',
          sources: (
            <TopicSources
              topic={selected.id}
              summary={selected.source_summary}
              api={host}
              refresh={refresh}
            />
          ),
          openVoiceSettings: () => setView('VOICE_SETTINGS'),
          appearance,
          topic: { ...selected, id: workspaceRef(selected.id).id },
          project: projectsById.get(selected.project_id)?.name || selected.project_id,
          hostId: executionHost,
          task: {
            ...selectedTask,
            id: workspaceRef(selectedTask.id).id,
            topic_id: workspaceRef(selectedTask.topic_id).id,
          },
          searchHit: focus.match?.task === activeTask ? focus.match : undefined,
          openLayout: focus,
          attentionVisit,
          attentionRequest,
          api: sessionApi,
          refresh: syncAfterWrite,
          readingPositions: sessionReading,
          onForward: ({ entryId, reference, attachments }) => {
            setForwardState({
              entryId,
              sourceTaskId: activeTask,
              sourceTopicId: selected.id,
              sourceHostId: executionHost,
              sourceProjectId: selected.project_id,
              reference,
              prompt: '',
              files: attachments ?? [],
              mode: 'pick',
            });
          },
          onOpenReference: openReference,
          forwardReceipt: forwardReceipt?.taskId === activeTask ? forwardReceipt.receipt : undefined,
          onOpenForwardTarget: (receipt, trigger) => {
            setForwardReceipt(undefined);
            const target = index.tasksById.get(receipt.targetId);
            if (target) openTask(target.topic_id, target.id, false, undefined, trigger);
            else if (receipt.targetTopicId) openTask(receipt.targetTopicId, receipt.targetId, false, undefined, trigger);
          },
          related: {
            tasks: tasksByTopic.get(selected.id) || [],
            openTask(id) {
              const path = relatedHistory.current.at(-1) === activeTask ? relatedHistory.current : [activeTask];
              const index = path.indexOf(id);
              relatedHistory.current = index < 0 ? [...path, id] : path.slice(0, index + 1);
              focusSession(false, undefined, nav.sessionExpanded, undefined, focus.chatOnly);
              setActiveTask(id);
            },
            onAdd: (source) => {
              setForkSource(source);
              setExecutionHost(workspaceRef(selected.id).hostId);
              setTopic(selected.id);
              edit('task');
            },
          },
          close: () => {
            const path = relatedHistory.current;
            if (path.length > 1 && path.at(-1) === activeTask) {
              path.pop();
              setActiveTask(path.at(-1)!);
            } else {
              relatedHistory.current = [];
              sessionMotion(() => {
                setEmptyFullscreen(false);
                focusSession(false);
                nav.returnToTopic?.(selected);
                void poll();
                setActiveTask('');
              }, 'close');
            }
          },
        } satisfies SessionProps)
      : undefined;
  // Only a removed session should select a successor. Search and archive navigation
  // also clear activeTask, but must leave the board in view.
  const previousTask = useRef(activeTask);
  useLayoutEffect(() => {
    const previous = previousTask.current;
    previousTask.current = activeTask;
    if (!selected || activeTask || view !== 'KANBAN' || (emptyFullscreen && locationVisit)) {
      if (emptyFullscreen) setEmptyFullscreen(false);
      return;
    }
    if (!emptyFullscreen && !(nav.sessionExpanded && previous && !index.tasksById.has(previous))) return;
    const next = pickTopicSession(tasksByTopic.get(selected.id) || [], selected.entry_task_id);
    setEmptyFullscreen(!next);
    if (next) {
      focusSession(false, undefined, true, undefined, true);
      setActiveTask(next.id);
    }
  }, [activeTask, selected, view, locationVisit, emptyFullscreen, nav.sessionExpanded, index]);
  const topicRail = useMemo(() => {
    if (!nav.fullscreenClick || !selected || (!selectedTask && !emptyFullscreen)) return undefined;
    const { item, cardTasks } = cardProgress(selected, tasksByTopic.get(selected.id) || [], progress);
    const project = projectsById.get(item.project_id);
    const races = item.races || [];
    const rounds = races.length ? raceBoard(cardTasks, races) : undefined;
    const boardCard = visibleBoardRows.find((row) => row.id === item.id);
    const schedules = cardTasks.reduce((n, task) => n + (task.schedule_count || 0), 0);
    return {
      topic: item,
      schedules: nav.topicSchedules?.(item.id, schedules),
      title: boardCard?.titleKey ? t(boardCard.titleKey) : item.title,
      project: project ? { name: project.name, icon: project.icon } : undefined,
      tasks: cardTasks,
      rounds,
      activeTask,
      snapshotAt: item.snapshot_at ?? snapshot?.snapshot_at,
      expansion: cardExpansion,
      api: host,
      refresh: syncAfterWrite,
      emptyFullscreen,
      closeEmpty: () => {
        setEmptyFullscreen(false);
        focusSession(false);
        setTopic('');
        setActiveTask('');
      },
      onSelectTask: (
        target: import('../topics/TopicExecutionCard').ExecutionTask,
        opts?: { attention?: boolean; compare?: boolean; checks?: boolean; chatOnly?: boolean },
      ) => {
        const mode = opts?.compare ? 'compare' : opts?.checks ? 'checks' : Boolean(opts?.attention);
        relatedHistory.current = [];
        setAdoption(undefined);
        focusSession(mode, opts?.attention ? target.attention?.request_id : undefined, true, undefined, opts?.chatOnly);
        setActiveTask(target.id);
      },
      onAdd: (source?: import('../topics/TopicExecutionCard').ExecutionTask) => {
        setForkSource(source);
        setExecutionHost(workspaceRef(item.id).hostId);
        setTopic(item.id);
        edit('task');
      },
      onSources: () => setSourceTopic(item.id),
      onArchived: () => {
        if (boardCard) {
          const position = visibleBoardRows.indexOf(boardCard);
          setUndoCards((rows) => [...rows.filter((row) => row.id !== boardCard.id), { ...boardCard, position, schedules }]);
        }
        setEmptyFullscreen(false);
        focusSession(false);
        setActiveTask('');
      },
    };
  }, [selected, selectedTask, emptyFullscreen, tasksByTopic, progress, projectsById, visibleBoardRows, activeTask, snapshot?.snapshot_at, cardExpansion]);
  function body({
    obscured,
    statisticsPage,
    settingsPage,
    children,
    sessionPage,
  }: {
    obscured: boolean;
    statisticsPage: React.ReactNode;
    settingsPage: React.ReactNode;
    children: React.ReactNode;
    sessionPage?: React.ReactNode;
  }) {
    return (
      <div className="workspace-body relative z-10 flex overflow-hidden" inert={obscured}>
        {((!editor && (error || syncError)) || Boolean(snapshot?.unavailable?.length)) && (
          <div className="workspace-host-notice" role="status">
            {!editor && (error || syncError) && (
              <p>
                {!error && lastSync
                  ? uiText('hostOfflineLastSynced') + new Date(lastSync).toLocaleString(currentLocale())
                  : error || syncError}
              </p>
            )}
            {snapshot?.unavailable?.map((peer) => (
              <div key={peer.host_id}>
                {peer.name} · {peer.state}
              </div>
            ))}
          </div>
        )}
        {view === 'RADAR' && (
          <div className="workspace-radar">
            {settingsProjectData ? (
              <RadarPage
                feedbackOnly={nav.feedbackOnly}
                key={settingsProject}
                api={host}
                hostId={settingsTarget.hostId}
                project={settingsProjectData}
                space={space}
                back={() => {
                  backToBoard('.board-radar');
                  void syncAfterWrite();
                }}
                openTopic={openSettingsTopic}
              />
            ) : (
              <button className="settings-button" onClick={() => setView('KANBAN')}>
                {uiText('backToBoard')}
              </button>
            )}
          </div>
        )}

        {view === 'TOKEN_STATISTICS' && statisticsPage}
        {view !== 'KANBAN' &&
          view !== 'RADAR' &&
          view !== 'ARCHIVED' &&
          view !== 'TOKEN_STATISTICS' &&
          settingsPage}
        {view === 'ARCHIVED' && (
          <TopicArchive
            key={JSON.stringify([scope, located])}
            space={space.id}
            target={located}
            project={projectId}
            projects={projects}
            name={scope === 'ALL' ? t('allProjects') : projectsById.get(projectId)?.name || t('inspiration')}
            refresh={syncAfterWrite}
            back={() => {
              setLocationVisit(undefined);
              setView('KANBAN');
            }}
          />
        )}

        <Activity mode={view === 'KANBAN' ? 'visible' : 'hidden'}>{children}</Activity>
        {/* Hiding an Activity tears down effects, including live terminal sockets. */}
        {sessionPage}
      </div>
    );
  }
  const dialogs = (
    <>
      {sourceTopic && (
        <TopicSourcesDialog
          topic={sourceTopic}
          api={host}
          refresh={refresh}
          close={() => setSourceTopic(null)}
        />
      )}
      {forwardState?.mode === 'pick' && (
        <ForwardDialog
          api={host}
          spaceId={space.id}
          sourceEntryId={forwardState.entryId}
          sourceHostId={forwardState.sourceHostId}
          sourceProjectId={forwardState.sourceProjectId}
          reference={forwardState.reference}
          initialPrompt={forwardState.prompt}
          initialFiles={forwardState.files}
          projects={projects}
          candidates={forwardCandidates}
          multiline={nav.multiline}
          onCreateNew={({ reference, prompt, files }) =>
            setForwardState((current) =>
              current ? { ...current, reference, prompt, files, mode: 'create' } : null,
            )
          }
          onForwarded={(receipt) => {
            setForwardReceipt({ taskId: forwardState.sourceTaskId, receipt });
            void syncAfterWrite();
          }}
          close={() => setForwardState(null)}
        />
      )}
      {forwardState?.mode === 'create' && (
        <TopicCreateDialog
          DiscussionView={nav.Discussion}
          voiceSettings={() => setView('VOICE_SETTINGS')}
          foldExecution={nav.foldExecution}
          branchSheet={nav.branchSheet}
          multiline={nav.multiline}
          paused={view !== 'KANBAN'}
          initialPrompt={forwardState.prompt}
          initialReferences={[forwardState.reference]}
          initialFiles={forwardState.files}
          onBackToForward={({ references, prompt, files }) =>
            setForwardState((current) =>
              current
                ? {
                    ...current,
                    reference: references[0] ?? current.reference,
                    prompt,
                    files,
                    mode: 'pick',
                  }
                : null,
            )
          }
          appearance={appearance}
          api={host}
          projects={projects}
          initialProject={workspaceRef(forwardState.sourceProjectId).id}
          initialHost={forwardState.sourceHostId}
          close={() => setForwardState(null)}
          created={(result, hostId) => {
            setForwardState(null);
            finishTopicCreation(result, hostId);
          }}
        />
      )}
      {(editor === 'topic' || (editor === 'task' && selected)) && (
        <TopicCreateDialog
          DiscussionView={nav.Discussion}
          voiceSettings={()=>setView('VOICE_SETTINGS')}
          foldExecution={nav.foldExecution}
          branchSheet={nav.branchSheet}
          multiline={nav.multiline}
          destination={
            editor === 'task' && selected
              ? { id: workspaceRef(selected.id).id, title: selected.title,
                  sessions: tasksByTopic.get(selected.id) ?? [], fork: forkSource,
                  prompt: selected.prompt_from_entry ? '' : selected.prompt || selected.title,
                  promptTask: selected.prompt_from_entry ? selected.entry_task_id ?? undefined : undefined,
                  racing: hasOpenTopicRace(selected.races), start: startTask }
              : undefined
          }
          paused={view !== 'KANBAN'}
          initialPrompt={input}
          appearance={appearance}
          api={host}
          projects={projects}
          initialProject={
            editor === 'task' && selected
              ? workspaceRef(selected.project_id).id
              : (createProject ?? workspaceRef(scope === 'ALL' ? space.inspiration_id : projectId).id)
          }
          initialHost={executionHost}
          close={() => setEditor('')}
          openExisting={(hostId,topic,task,project)=>{
            const key=workspaceKey(hostId,project);
            setScope(key);setView('KANBAN');nav.enterProject?.(key);
            openTask(workspaceKey(hostId,topic),workspaceKey(hostId,task));
          }}
          created={finishTopicCreation}
        />
      )}
    </>
  );
  const [botUnread, setBotUnread] = useState(0);
  const botProps = {
    scheduleChanged: syncAfterWrite,
    botHost: nav.botHost,
    onUnread: setBotUnread,
    space: space.id,
    pending,
    taskContext(task?: { id: string; name?: string }, projectId?: string) {
      const session = task && index.tasksById.get(task.id);
      const topic = session && topicsById.get(session.topic_id);
      const id = task ? topic?.project_id : projectId;
      const project = id ? projectsById.get(id) : undefined;
      const name = task?.name || project?.deviceName;
      const device = topic?.device ?? (id ? index.projectDevices.get(id) : undefined);
      return { project: project?.name, device: device ?? (name ? { name } : undefined) };
    },
    chatFontSize: appearance.chatFontSize,
    projects: projects.map((p) => ({
      ...p,
      name: p.deviceName && workspaceRef(p.id).hostId ? p.name + ' · ' + p.deviceName : p.name,
    })),
    client,
    project: botProject ? workspaceRef(botProject).id : undefined,
    host: botProject ? workspaceRef(botProject).hostId : undefined,
    reveal: revealTarget,
    voiceSettings: () => setView('VOICE_SETTINGS'),
  };
  return {
    workspace,
    view,
    setView,
    setError,
    editor,
    ready,
    revision: snapshot?.revision,
    scope,
    activeTask,
    projectId,
    index,
    progress,
    selectedTask,
    spacePicker,
    goTo,
    setGoTo,
    goToProps,
    quickCreate,
    botProps,
    botUnread,
    body,
    board,
    settings,
    statistics,
    session,
    topicRail,
    dialogs,
    openRadar,
    openStatistics,
    openArchive,
    showProject,
    addProject,
    activity,
    openMerge,
    pending,
    openResourceSession: (taskId: string, space: string) => revealTarget({ taskId, space, standalone: true }),
    openPending,
    openTask,
    filteredCards,
    clearWorkspaceScroll,
    newTopic: (id: string) => {
      const selected = workspaceRef(id);
      setExecutionHost(selected.hostId);
      edit('topic');
      setCreateProject(selected.id);
    },
    projectSettings: (id: string) => {
      setSettingsProject(id === 'INSPIRATION' ? space.inspiration_id : id);
      setView('PROJECT_SETTINGS');
    },
  };
}
