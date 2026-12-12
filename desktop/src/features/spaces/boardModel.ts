import type { SourceSummary } from '../topics/TopicSources';
import type { TopicProject } from '../topics/TopicCreateDialog';
import type { ExecutionMetrics, ExecutionTask, ExecutionDevice } from '../topics/TopicExecutionCard';
import type { SessionRequestData } from '../session/SessionRequest';
import type { Topic as BoardCard } from '../topics/topic';
import type { MobilePending } from './MobileWorkspace';
import type { Destination } from '../navigation/GoTo';

export type Snapshot = {
  requests?: (SessionRequestData & { task_id: string; status: string })[];
  unavailable?: { host_id: string; name: string; state: string }[];
  snapshot_at?: number;
  projects: TopicProject[];
  topics: {
    source_summary?: SourceSummary;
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
  const snapshotRequests = requests?.filter((request) => request.interaction) || [];
  const needsReply = new Set(
    snapshotRequests.filter((request) => request.status === 'pending').map((request) => request.task_id),
  );
  const pendingRequests: MobilePending[] = snapshotRequests.flatMap(
    ({ id, task_id, interaction, status }) => {
      const task = tasksById.get(task_id);
      const item = task && topicsById.get(task.topic_id);
      if (!task || !item || status !== 'pending') return [];
      const kind = interaction.kind === 'approval' ? 'pendingApproval' : 'pendingInput';
      const requestTitle =
        interaction.kind === 'question'
          ? interaction.questions[0]?.text
          : task.attention?.request_id === id
            ? task.attention?.title
            : approvalTitle(interaction.detail);
      return [
        {
          id: task.id,
          topicId: item.id,
          title: task.title,
          topicTitle: item.title,
          kind,
          requestId: id,
          project: projectsById.get(item.project_id)?.name || item.project_id,
          requestTitle,
        },
      ];
    },
  );
  const pending: MobilePending[] = (mobile ? cards : filteredCards).flatMap((card) => {
    const item = topicsById.get(card.id)!;
    return (tasksByTopic.get(item.id) || [])
      .filter(
        (task) =>
          ['waiting_for_approval', 'needs_input', 'failed', 'interrupted'].includes(task.status) &&
          (!mobile || !needsReply.has(task.id)),
      )
      .map((task) => ({
        id: task.id,
        topicId: item.id,
        title: task.title,
        topicTitle: item.title,
        project: projectsById.get(item.project_id)?.name || item.project_id,
        requestTitle: task.attention?.title,
        kind:
          task.status === 'waiting_for_approval'
            ? 'pendingApproval'
            : task.status === 'needs_input'
              ? 'pendingInput'
              : 'pendingIssue',
      }));
  });
  const mobilePending = [...pendingRequests, ...pending];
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
    pendingRequests,
    pending,
    mobilePending,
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
