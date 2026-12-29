import type { SourceSummary } from '../topics/TopicSources';
import type { TopicProject } from '../topics/TopicCreateDialog';
import type { ExecutionMetrics, ExecutionTask, ExecutionDevice } from '../topics/TopicExecutionCard';
import type { TaskPreview } from '../topics/taskPreview';
import type { SessionRequestData } from '../session/SessionRequest';
import type { Topic as BoardCard } from '../topics/topic';
import type { Destination } from '../navigation/useGoTo';

export type PendingTask = {
  key: string;
  id: string;
  topicId: string;
  title: string;
  topicTitle: string;
  kind: 'pendingApproval' | 'pendingInput' | 'pendingIssue' | 'pendingVerification' | 'pendingRace';
  project: string;
  requestTitle?: string;
  requestId?: string;
  device?: ExecutionDevice;
};

// Only the presentation changes. A completed thread always accepts a regular reply.
export function boardTaskStatus({ status, attention, race_state }: Pick<ExecutionTask, 'status' | 'attention' | 'race_state'>) {
  if (attention?.kind === 'issue' && attention.dismissed && (status === 'failed' || status === 'interrupted'))
    return 'completed';
  if (status !== 'completed' || !attention || attention.dismissed || race_state === 'inactive') return status;
  if (attention.kind === 'checking') return 'running';
  if (attention.kind === 'reply' || attention.kind === 'unknown') return 'needs_input';
  return status;
}

export function isUnread(task: ExecutionTask) {
  return !!task.unread_event && boardTaskStatus(task) === 'completed' &&
    !task.race_state && !task.parent_task_id && (!task.orchestration_id || task.orchestrate);
}

export type BoardProgress = {
  snapshot_at: number;
  topics: Record<string, ExecutionMetrics>;
  tasks: Record<string, ExecutionMetrics & { preview?: TaskPreview }>;
};
export type Snapshot = {
  progress_key?: string;
  revision?: string;
  requests?: (SessionRequestData & { task_id: string; status: string })[];
  unavailable?: { host_id: string; name: string; state: string }[];
  snapshot_at?: number;
  projects: (TopicProject & { hostId?: string; radar_pending?: number })[];
  topics: {
    git?: TopicGit;
    source_summary?: SourceSummary;
    card_extensions?: import('../topics/cardExtensionModel').ExtensionSummary;
    prompt?: string;
    prompt_from_entry?: boolean;
    entry_task_id?: string | null;
    orchestrate?: boolean;
    races?: import('../topics/RaceFields').Race[];
    id: string;
    project_id: string;
    title: string;
    status: TopicStatus;
    hostId?: string;
    snapshot_at?: number;
    timing?: ExecutionMetrics['timing'];
    usage?: ExecutionMetrics['usage'];
    device?: ExecutionDevice;
  }[];
  tasks: (ExecutionTask & { file_request?: import('../session/filePanels').FileRequest })[];
};
// Only carry forward hosts explicitly reported unavailable. An absent host may
// have been unpaired, and a successful empty snapshot means real removals.
export function retainUnavailable(next: Snapshot, previous?: Snapshot): Snapshot {
  if (!previous || !next.unavailable?.length) return next;
  const missing = new Map(next.unavailable.map(device => [device.host_id, device]));
  // Core can already have supplied its own offline copy.
  for (const project of next.projects) missing.delete(project.hostId ?? '');
  const projects = previous.projects.filter(p => missing.has(p.hostId ?? ''));
  if (!projects.length) return next;
  const hosts = new Map(projects.map(p => [p.id, missing.get(p.hostId ?? '')!]));
  const topics = previous.topics.filter(t => hosts.has(t.project_id)).map(t => ({
    ...t, device: { name: hosts.get(t.project_id)!.name, ...t.device, state: 'offline', stale: true },
  }));
  const topicIds = new Set(topics.map(t => t.id));
  const tasks = previous.tasks.filter(t => topicIds.has(t.topic_id));
  const taskIds = new Set(tasks.map(t => t.id));
  return {
    ...next,
    projects: next.projects.concat(projects),
    topics: next.topics.concat(topics),
    tasks: next.tasks.concat(tasks),
    requests: (next.requests ?? []).concat((previous.requests ?? []).filter(r => taskIds.has(r.task_id))),
  };
}

// Apply metrics only to mounted rows. Searches, project totals and pending
// requests keep using the same structural index between full snapshots.
export function cardProgress(
  topic: Snapshot['topics'][number],
  tasks: ExecutionTask[],
  progress?: BoardProgress,
) {
  const update = progress?.topics[topic.id];
  if (!progress || !update) return { item: topic, cardTasks: tasks };
  return {
    item: { ...topic, ...update, snapshot_at: progress.snapshot_at },
    cardTasks: tasks.map((task) => ({ ...task, ...progress.tasks[task.id] })),
  };
}

type TopicStatus = 'working' | 'needs_you' | 'done' | 'archived';
function approvalTitle(detail: unknown) {
  if (!detail || typeof detail !== 'object') return;
  const { reason, toolCall, tool_name, command } = detail as {
    reason?: string;
    toolCall?: { title?: string };
    tool_name?: string;
    command?: string;
  };
  return [reason, toolCall?.title, tool_name, command].find((value) => typeof value === 'string' && value);
}
export const boardLane = { working: 'EXECUTING', needs_you: 'HITL', done: 'SHIPPED' } as const;

export function indexBoard(snapshot?: Snapshot) {
  const projects = snapshot?.projects || [],
    topics = snapshot?.topics || [],
    tasks = snapshot?.tasks || [];
  const tasksByTopic = new Map<string, ExecutionTask[]>();
  const tasksById = new Map<string, ExecutionTask>();
  for (const task of tasks) {
    tasksById.set(task.id, task);
    const group = tasksByTopic.get(task.topic_id);
    if (group) group.push(task);
    else tasksByTopic.set(task.topic_id, [task]);
  }
  const topicsById = new Map<string, Snapshot['topics'][number]>();
  const projectDevices = new Map<string, ExecutionDevice>();
  const projectsById = new Map(projects.map((item) => [item.id, item]));
  const cards: BoardCard[] = [];
  const done: BoardCard[] = [];
  const unread = [];
  const counts = new Map<string, { total: number; working: number; attention: number; unread?: number; merge?: number }>();
  for (const item of topics) {
    topicsById.set(item.id, item);
    if (item.device && !projectDevices.has(item.project_id)) projectDevices.set(item.project_id, item.device);
    if (item.status === 'archived') continue;
    const project = item.project_id;
    const count = counts.get(project) ?? { total: 0, working: 0, attention: 0 };
    count.total++;
    if (item.status === 'working') count.working++;
    if (item.status === 'needs_you') count.attention++;
    const unmerged = item.status === 'done' && isUnmerged(item.git);
    if (unmerged) count.merge = (count.merge ?? 0) + 1;
    for (const task of tasksByTopic.get(item.id) ?? []) {
      if (!isUnread(task)) continue;
      count.unread = (count.unread ?? 0) + 1;
      unread.push({ topicId: item.id, taskId: task.id, event: task.unread_event!, title: task.title,
        topic: task.title === item.title ? undefined : item.title,
        project: projectsById.get(project)?.name, device: item.device, finished: task.timing?.finished_at ?? 0 });
    }
    counts.set(project, count);
    const lane = item.status === 'done' ? done : cards;
    lane.push({
      id: item.id,
      title: item.title,
      project,
      column: boardLane[item.status],
      unmerged,
      type: 'TOPIC',
      summaryKey: 'spaceQueued',
      timestampKey: 'timestamp5',
      sessions: [],
    });
  }
  const finished = (card: BoardCard) => topicsById.get(card.id)?.timing?.finished_at ?? 0;
  done.sort((a, b) => finished(b) - finished(a));
  const projectSummaries = projects.map((project) => ({
    ...project,
    ...(counts.get(project.id) ?? { total: 0, attention: 0, working: 0 }),
  }));
  return {
    projects,
    topics,
    projectDevices,
    tasksByTopic,
    topicsById,
    projectsById,
    tasksById,
    cards: cards.concat(done),
    unread: unread.sort((a,b) => b.finished - a.finished),
    counts,
    projectSummaries,
  };
}
type BoardIndex = ReturnType<typeof indexBoard>;

export type ArchiveReceiptCard = BoardCard & { position?: number; schedules?: number };

export function boardView(
  index: BoardIndex,
  projectId: string,
  undoCards: ArchiveReceiptCard[],
  requests: Snapshot['requests'],
) {
  const { cards, topics, topicsById, tasksById, tasksByTopic, projectsById } = index;
  const filteredCards = projectId === 'ALL' ? cards : cards.filter((card) => card.project === projectId);
  const receipts = undoCards.filter(
    (card) =>
      (!topicsById.has(card.id) || topicsById.get(card.id)?.status === 'archived') &&
      (projectId === 'ALL' || card.project === projectId),
  );
  const visibleBoardRows = receipts.length ? [...filteredCards] : filteredCards;
  // Undo stays in its old slot even though the archived row left the snapshot.
  for (const receipt of [...receipts].sort((a, b) => (a.position ?? 0) - (b.position ?? 0))) {
    const position = receipt.position ?? topics.findIndex((t) => t.id === receipt.id);
    visibleBoardRows.splice(Math.max(0, position), 0, receipt);
  }
  // The board follows the project filter. Notifications always cover the Space.
  const pending: PendingTask[] = [];
  const needsReply = new Set<string>();
  const seen = new Set<string>();
  for (const { id, task_id, interaction, status } of requests ?? []) {
    if (status !== 'pending' || !interaction) continue;
    const task = tasksById.get(task_id);
    const item = task && topicsById.get(task.topic_id);
    if (!task || task.race_state === 'inactive' || !item || item.status === 'archived') continue;
    // Task keys include the executor. Keep the native request ID for navigation.
    const key = JSON.stringify([task_id, id]);
    if (seen.has(key)) continue;
    seen.add(key);
    needsReply.add(task_id);
    const requestTitle =
      interaction.kind === 'question'
        ? interaction.questions[0]?.text
        : (task.attention?.request_id === id ? task.attention.title : undefined) ||
          approvalTitle(interaction.detail);
    pending.push({
      key,
      id: task.id,
      topicId: item.id,
      title: task.title,
      topicTitle: item.title,
      kind: interaction.kind === 'approval' ? 'pendingApproval' : 'pendingInput',
      requestId: id,
      requestTitle,
      device: item.device,
      project: projectsById.get(item.project_id)?.name || item.project_id,
    });
  }
  for (const card of cards) {
    const item = topicsById.get(card.id)!;
    for (const task of tasksByTopic.get(card.id) ?? []) {
      if (needsReply.has(task.id) || task.race_state === 'inactive') continue;
      const status = boardTaskStatus(task);
      if (!['waiting_for_approval', 'needs_input', 'failed', 'interrupted'].includes(status)) continue;
      pending.push({
        key: task.attention?.id ? JSON.stringify([task.id, task.attention.id]) : task.id,
        id: task.id,
        topicId: item.id,
        title: task.title,
        topicTitle: item.title,
        project: projectsById.get(item.project_id)?.name || item.project_id,
        requestTitle: task.attention?.title,
        requestId: task.attention?.request_id,
        device: item.device,
        kind:
          task.attention?.kind === 'unknown'
            ? 'pendingVerification'
            : status === 'waiting_for_approval'
              ? 'pendingApproval'
              : status === 'needs_input'
                ? 'pendingInput'
                : 'pendingIssue',
      });
    }
  }
  return { filteredCards, receipts, visibleBoardRows, pending };
}

export function runningTasks(
  { cards, topicsById, tasksByTopic, projectsById }: BoardIndex,
  progress?: BoardProgress,
) {
  return cards.flatMap((card) => {
    const item = topicsById.get(card.id)!;
    return (tasksByTopic.get(item.id) || [])
      .filter((task) => task.status === 'running')
      .map((task) => ({
        id: task.id,
        topicId: item.id,
        title: task.title,
        status: task.status,
        attention: task.attention,
        preview: progress?.tasks[task.id]?.preview ?? task.preview,
        project: projectsById.get(item.project_id)?.name || item.project_id,
      }));
  });
}

type Target = { projectId?: string; topicId?: string; taskId?: string };

// Opening a Bot or Radar link needs a single lookup, not the search list.
export function boardDestination(index: BoardIndex, space: string, target: Target): Destination | undefined {
  const task = target.taskId ? index.tasksById.get(target.taskId) : undefined;
  if (target.taskId && !task) return;
  const topicId = task?.topic_id ?? target.topicId;
  if (!topicId) {
    const project = target.projectId && index.projectsById.get(target.projectId);
    if (project)
      return { id: project.id, kind: 'project', title: project.name, projectId: project.id, context: space };
    return;
  }
  const topic = index.topicsById.get(topicId);
  if (!topic) return;
  return topicDestination(index, topic, task);
}

function topicDestination(
  index: BoardIndex,
  topic: Snapshot['topics'][number],
  task?: ExecutionTask,
): Destination {
  const project = index.projectsById.get(topic.project_id)?.name || topic.project_id;
  const item = task ?? topic;
  return {
    id: item.id,
    kind: task ? 'task' : 'topic',
    title: item.title,
    ...(task && { topicId: topic.id }),
    projectId: topic.project_id,
    context: task ? project + ' / ' + topic.title : project,
    status: task ? boardTaskStatus(task) : item.status,
    archived: topic.status === 'archived',
  };
}

export function searchDestinations(index: BoardIndex, spaceName: string): Destination[] {
  const { projects, topics, tasksByTopic } = index;
  const items = projects.map((project) => boardDestination(index, spaceName, { projectId: project.id })!);
  for (const topic of topics) items.push(topicDestination(index, topic));
  for (const topic of topics) {
    for (const task of tasksByTopic.get(topic.id) ?? []) items.push(topicDestination(index, topic, task));
  }
  return items;
}

export type TopicGit = {
  state: 'checking' | 'dirty' | 'pending' | 'unpushed' | 'merged' | 'unknown';
  target?: string;
  local?: boolean;
  oid?: string;
  stale?: boolean;
};

export function isUnmerged(git?: TopicGit) {
  return git?.state === 'dirty' || git?.state === 'pending' || git?.state === 'unpushed';
}

// Use the same checkout as Core, even when an older branch finished later.
export function gitSessions(tasks: ExecutionTask[]) {
  const isolated = new Set(tasks.filter(task=>task.fork_from&&task.parent_task_id).map(t=>t.worktree));
  const eligible = tasks.filter(task => !task.race_state && !isolated.has(task.worktree));
  const tree = eligible.findLast(task => task.worktree)?.worktree;
  return tree ? eligible.filter(task => task.worktree === tree) : eligible;
}

export function latestSession(tasks: ExecutionTask[]) {
  return tasks.reduce<ExecutionTask | undefined>((last, task) =>
    last && (last.timing?.finished_at ?? 0) > (task.timing?.finished_at ?? 0) ? last : task,
    undefined);
}

// Deduplicate notifications per session. Git lists track Topics independently of read state.
export function activityGroups(index: BoardIndex, requests: PendingTask[]) {
  const { pending: merges, uncertain, merged, checking } = mergeQueue(index);
  const seen = new Set<string>();
  function claim(id: string) {
    if (seen.has(id)) return false;
    seen.add(id);
    return true;
  }
  const needsYou = requests.filter(item => claim(item.id));
  const unread = index.unread.filter(item => claim(item.taskId));
  const count = needsYou.length + unread.length;
  return {
    needsYou, unread, merges, uncertain, merged, count, checking,
    empty: !count && !merges.length && !uncertain.length && !merged.length && !checking,
    hasUnread: (id: string) => !!index.tasksById.get(id)?.unread_event,
  };
}

export function mergeQueue(index: BoardIndex) {
  const pending = [],
    uncertain = [],
    merged = [];
  let checking = false;
  for (const topic of index.topics) {
    const git = topic.git;
    if (!git || topic.status !== 'done') continue;
    if (git.state === 'checking') {
      checking = true;
      continue;
    }
    const last = latestSession(gitSessions(index.tasksByTopic.get(topic.id) ?? []));
    if (!last) continue;
    const item = {
      topicId: topic.id,
      taskId: last.id,
      title: topic.title,
      git,
      project: index.projectsById.get(topic.project_id)?.name,
      device: topic.device,
      finished: last.timing?.finished_at ?? 0,
    };
    if (git.state === 'unknown') uncertain.push(item);
    else if (git.state === 'merged') merged.push(item);
    else if (isUnmerged(git)) pending.push(item);
  }
  pending.sort((a, b) => b.finished - a.finished);
  uncertain.sort((a, b) => b.finished - a.finished);
  merged.sort((a, b) => b.finished - a.finished);
  return { pending, uncertain, merged, checking };
}
