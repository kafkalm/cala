import { uiText } from '../../i18n/catalog.cjs';
import {
  boardTaskStatus,
  isUnread,
  type BoardProgress,
  type Snapshot,
  type TopicGit,
  type indexBoard,
} from '../../shared/spaces/boardModel';
import type { ExecutionTask } from '../../shared/topics/TopicExecutionCard';
import { formatTaskPreview, previewPlainText } from '../../shared/topics/taskPreview';

function mergeDetail(git: TopicGit): string {
  const branch = git.local ? uiText('localBranch', { branch: git.target ?? '' }) : (git.target ?? '');
  if (git.state === 'dirty') return uiText('gitDirty');
  if (git.state === 'pending') return uiText('gitAwaitingMerge', { branch });
  if (git.state === 'unpushed') return uiText('gitUnpushed', { branch });
  if (git.state === 'unknown') return uiText('gitUnknown');
  return uiText('pendingMerge');
}

export type BoardIndex = ReturnType<typeof indexBoard>;

export type ProjectActivityCounts = {
  total: number;
  working: number;
  attention: number;
  merge?: number;
  unread?: number;
};

export type PeekItem = {
  id: string;
  kind: 'attention' | 'working' | 'merge' | 'unread';
  title: string;
  detail?: string;
  mono?: boolean;
};

export function hasProjectActivity(counts?: Partial<ProjectActivityCounts>): boolean {
  if (!counts) return false;
  return Boolean((counts.attention ?? 0) || (counts.working ?? 0) || (counts.merge ?? 0) || (counts.unread ?? 0));
}

export function formatBadgeCount(value: number): string {
  return value > 99 ? '99+' : String(value);
}

export function railIndicatorTone(
  counts?: Partial<ProjectActivityCounts>,
): 'attention' | 'working' | 'unread' | null {
  if ((counts?.attention ?? 0) > 0 || (counts?.merge ?? 0) > 0) return 'attention';
  if ((counts?.working ?? 0) > 0) return 'working';
  if ((counts?.unread ?? 0) > 0) return 'unread';
  return null;
}

export function sumProjectCounts(
  ids: Iterable<string>,
  counts: ReadonlyMap<string, ProjectActivityCounts>,
): ProjectActivityCounts {
  const sum: ProjectActivityCounts = { total: 0, working: 0, attention: 0 };
  for (const id of ids) {
    const item = counts.get(id);
    if (!item) continue;
    sum.total += item.total;
    sum.working += item.working;
    sum.attention += item.attention;
    if (item.merge) sum.merge = (sum.merge ?? 0) + item.merge;
    if (item.unread) sum.unread = (sum.unread ?? 0) + item.unread;
  }
  return sum;
}

export function projectStatusSummary(counts?: Partial<ProjectActivityCounts>): string[] {
  if (!counts) return [];
  const parts: string[] = [];
  if (counts.attention) parts.push(`${uiText('boardNeedsYou')} ${counts.attention}`);
  if (counts.working) parts.push(`${uiText('boardWorking')} ${counts.working}`);
  if (counts.merge) parts.push(`${uiText('pendingMerge')} ${counts.merge}`);
  if (counts.unread) parts.push(`${uiText('unread')} ${counts.unread}`);
  return parts;
}

function liveTask(task: ExecutionTask, progress?: BoardProgress): ExecutionTask {
  const update = progress?.tasks[task.id];
  return update ? { ...task, ...update } : task;
}

function attentionDetail(task: ExecutionTask): { detail?: string; mono?: boolean } {
  const status = boardTaskStatus(task);
  if (task.attention?.title) return { detail: task.attention.title };
  if (status === 'failed') return { detail: uiText('viewFailure') };
  if (status === 'interrupted') return { detail: uiText('viewInterruption') };
  if (task.attention?.kind === 'unknown') return { detail: uiText('pendingVerification') };
  if (status === 'waiting_for_approval') return { detail: uiText('reviewRequest') };
  if (status === 'needs_input') return { detail: uiText('answerQuestion') };
  const preview = formatTaskPreview(task, 'attention');
  return preview ? { detail: previewPlainText(preview), mono: preview.mono } : {};
}

function workingDetail(task: ExecutionTask): { detail?: string; mono?: boolean } {
  const preview = formatTaskPreview(task, 'working');
  return preview ? { detail: previewPlainText(preview), mono: preview.mono } : {};
}

function pickTask(
  tasks: ExecutionTask[],
  predicate: (task: ExecutionTask) => boolean,
): ExecutionTask | undefined {
  return tasks.find((task) => task.race_state !== 'inactive' && predicate(task));
}

export function projectPeekItems(
  projectId: string,
  index: Pick<BoardIndex, 'topics' | 'tasksByTopic'>,
  progress?: BoardProgress,
  limit = 4,
): { items: PeekItem[]; overflow: number } {
  const attention: PeekItem[] = [];
  const working: PeekItem[] = [];
  const merge: PeekItem[] = [];
  const unread: PeekItem[] = [];

  for (const topic of index.topics as Snapshot['topics']) {
    if (topic.project_id !== projectId || topic.status === 'archived') continue;
    const tasks = (index.tasksByTopic.get(topic.id) ?? []).map((task) => liveTask(task, progress));

    if (topic.status === 'needs_you') {
      const task = pickTask(tasks, (t) =>
        ['waiting_for_approval', 'needs_input', 'failed', 'interrupted'].includes(boardTaskStatus(t)),
      );
      const { detail, mono } = task ? attentionDetail(task) : {};
      attention.push({ id: topic.id, kind: 'attention', title: topic.title, detail, mono });
      continue;
    }

    if (topic.status === 'working') {
      const task = pickTask(tasks, (t) => boardTaskStatus(t) === 'running') ?? tasks[0];
      const { detail, mono } = task ? workingDetail(task) : {};
      working.push({ id: topic.id, kind: 'working', title: topic.title, detail, mono });
      continue;
    }

    if (topic.status === 'done') {
      if (topic.git && !['merged', 'checking'].includes(topic.git.state)) {
        merge.push({
          id: topic.id,
          kind: 'merge',
          title: topic.title,
          detail: mergeDetail(topic.git),
        });
        continue;
      }
      const unreadTask = tasks.find(isUnread);
      if (unreadTask) {
        unread.push({
          id: unreadTask.id,
          kind: 'unread',
          title: unreadTask.title || topic.title,
          detail: uiText('unread'),
        });
      }
    }
  }

  const all = [...attention, ...working, ...merge, ...unread];
  return {
    items: all.slice(0, limit),
    overflow: Math.max(0, all.length - limit),
  };
}
