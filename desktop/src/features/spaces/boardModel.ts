import type { SourceSummary } from '../topics/TopicSources';
import type { TopicProject } from '../topics/TopicCreateDialog';
import type { ExecutionMetrics, ExecutionTask, ExecutionDevice } from '../topics/TopicExecutionCard';
import type { SessionRequestData } from '../session/SessionRequest';
import type { Topic as BoardCard } from '../topics/topic';
import type { Destination } from '../navigation/GoTo';

export type PendingTask = {
  key: string;
  id: string;
  topicId: string;
  title: string;
  topicTitle: string;
  kind: 'pendingApproval' | 'pendingInput' | 'pendingIssue';
  project: string;
  requestTitle?: string;
  requestId?: string;
  device?: ExecutionDevice;
};

export type Snapshot = {
  requests?: (SessionRequestData & { task_id: string; status: string })[];
  unavailable?: { host_id: string; name: string; state: string }[];
  snapshot_at?: number;
  projects: TopicProject[];
  topics: {
    git?: TopicGit;
    source_summary?: SourceSummary;
    extension_pin?: string;
    extension_pins?: string[];
    card_extensions?: import('../topics/cardExtensionModel').ExtensionSummary;
    prompt?:string;
    entry_task_id?:string|null;
    orchestrate?:boolean;
    races?:import('../topics/RaceFields').Race[];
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
  tasks: ExecutionTask[];
};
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
  const deviceNames = new Map<string, string | undefined>();
  const projectsById = new Map(projects.map((item) => [item.id, item]));
  const cards: BoardCard[] = [];
  const counts = new Map<string, { total: number; working: number; attention: number }>();
  for (const item of topics) {
    topicsById.set(item.id, item);
    if (!deviceNames.has(item.project_id)) deviceNames.set(item.project_id, item.device?.name);
    if (item.status === 'archived') continue;
    const project = item.project_id;
    const count = counts.get(project) ?? { total: 0, working: 0, attention: 0 };
    count.total++;
    if (item.status === 'working') count.working++;
    if (item.status === 'needs_you') count.attention++;
    counts.set(project, count);
    cards.push({
      id: item.id,
      title: item.title,
      project,
      column: boardLane[item.status],
      type: 'TOPIC',
      summaryKey: 'spaceQueued',
      timestampKey: 'timestamp5',
      sessions: [],
    });
  }
  const mobileProjects = projects.map((project) => ({
    ...project,
    ...(counts.get(project.id) ?? { total: 0, attention: 0, working: 0 }),
  }));
  return {
    projects,
    topics,
    deviceNames,
    tasksByTopic,
    topicsById,
    projectsById,
    tasksById,
    cards,
    counts,
    mobileProjects,
  };
}
type BoardIndex = ReturnType<typeof indexBoard>;

export function boardView(
  index: BoardIndex,
  projectId: string,
  undoCards: BoardCard[],
  mobile: boolean,
  requests: Snapshot['requests'],
) {
  const { cards, topics, topicsById, tasksById, tasksByTopic, projectsById } = index;
  const filteredCards = projectId === 'ALL' ? cards : cards.filter((card) => card.project === projectId);
  const receipts = undoCards.filter(
    (card) =>
      topicsById.get(card.id)?.status === 'archived' && (projectId === 'ALL' || card.project === projectId),
  );
  let visibleBoardRows = filteredCards;
  if (receipts.length) {
    const boardRows = new Map([...filteredCards, ...receipts].map((card) => [card.id, card]));
    visibleBoardRows = topics.flatMap((topic) => boardRows.get(topic.id) || []);
  }
  // The board follows the project filter. Notifications always cover the Space.
  const pending: PendingTask[] = [];
  const needsReply = new Set<string>();
  const seen = new Set<string>();
  for (const { id, task_id, interaction, status } of requests ?? []) {
    if (status !== 'pending' || !interaction) continue;
    const task = tasksById.get(task_id);
    const item = task && topicsById.get(task.topic_id);
    if (!task || !item || item.status === 'archived') continue;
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
      if (!['waiting_for_approval', 'needs_input', 'failed', 'interrupted'].includes(task.status)) continue;
      pending.push({
        key: task.id,
        id: task.id,
        topicId: item.id,
        title: task.title,
        topicTitle: item.title,
        project: projectsById.get(item.project_id)?.name || item.project_id,
        requestTitle: task.attention?.title,
        requestId: task.attention?.request_id,
        device: item.device,
        kind:
          task.status === 'waiting_for_approval'
            ? 'pendingApproval'
            : task.status === 'needs_input'
              ? 'pendingInput'
              : 'pendingIssue',
      });
    }
  }
  const mobileWorking = mobile
    ? cards.flatMap((card) => {
        const item = topicsById.get(card.id)!;
        return (tasksByTopic.get(item.id) || [])
          .filter((task) => task.status === 'running')
          .map((task) => ({
            id: task.id,
            topicId: item.id,
            title: task.title,
            project: projectsById.get(item.project_id)?.name || item.project_id,
          }));
      })
    : [];
  return {
    filteredCards,
    receipts,
    visibleBoardRows,
    pending,
    mobileWorking,
  };
}

export function searchDestinations(index: BoardIndex, spaceName: string): Destination[] {
  const { projects, topics, projectsById, tasksByTopic } = index;
  const items: Destination[] = projects.map((p) => ({
    id: p.id,
    kind: 'project',
    title: p.name,
    projectId: p.id,
    context: spaceName,
  }));
  for (const topic of topics) {
    items.push({
      id: topic.id,
      kind: 'topic',
      title: topic.title,
      projectId: topic.project_id,
      context: projectsById.get(topic.project_id)?.name || topic.project_id,
      status: topic.status,
      archived: topic.status === 'archived',
    });
  }
  for (const topic of topics) {
    const context = (projectsById.get(topic.project_id)?.name || topic.project_id) + ' / ' + topic.title;
    for (const task of tasksByTopic.get(topic.id) ?? []) {
      items.push({
        id: task.id,
        kind: 'task',
        title: task.title,
        topicId: topic.id,
        projectId: topic.project_id,
        context,
        status: task.status,
        archived: topic.status === 'archived',
      });
    }
  }
  return items;
}

export type TopicGit = {
  state: 'checking' | 'dirty' | 'pending' | 'unpushed' | 'merged' | 'unknown';
  target?: string;
  local?: boolean;
  oid?: string;
};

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
    const tasks = index.tasksByTopic.get(topic.id)?.filter(task => !task.race_state);
    if (!tasks?.length) continue;
    // Match Core's checkout in creation order, even if a previous session finished later.
    const tree = tasks.at(-1)?.worktree;
    const checkout = tree ? tasks.filter(task => task.worktree === tree) : tasks;
    const last = checkout.reduce((a, b) =>
      (a.timing?.finished_at ?? 0) > (b.timing?.finished_at ?? 0) ? a : b,
    );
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
    else pending.push(item);
  }
  pending.sort((a, b) => b.finished - a.finished);
  merged.sort((a, b) => b.finished - a.finished);
  return { pending, uncertain, merged, checking };
}
