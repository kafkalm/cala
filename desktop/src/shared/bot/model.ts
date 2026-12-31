import { currentLocale, uiText as t } from '../../i18n';
import { scopedKey } from '../../api/offline';
import { workspaceApi } from '../../api/workspace';
import type { AgentSelection } from '../topics/AgentPicker';
import type { PendingTask } from '../spaces/boardModel';
import type { BotTarget, Entry } from './BotMessage';
import type { BotClient } from './useBotClient';

export type BotMode = 'full' | 'side';
export type ScheduleTarget = {id: string; title: string; topic: string; project:string; label:string};
export type BotProps = {
  scheduleChanged?: () => void;
  scheduleTargets?: () => ScheduleTarget[];
  onUnread: (count: number) => void;
  chatFontSize: string;
  client: BotClient;
  space: string;
  project?: string;
  projects: { id: string; name: string }[];
  pending: PendingTask[];
  taskContext: (task?: { id: string; name?: string }, projectId?: string) => {
    project?: string;
    device?: PendingTask['device'];
  };
  host?: string;
  botHost?: string;
  voiceSettings: () => void;
  reveal: (target: BotTarget) => boolean;
};
export type Workspace = BotProps & {
  mode?: BotMode;
  overviewIcons?: Record<'jobs' | 'files' | 'schedules', React.ReactNode>;
};
export type State = 'running' | 'waiting' | 'stopping' | 'stopped' | 'error' | 'interrupted' | 'idle';
export type Job = {
  owner?: string;
  ownerName?: string;
  tasks?: { id: string; topic?: string; host?: string; name?: string; title: string }[];
  id: string;
  parent?: string;
  title: string;
  state: State;
  seq: number;
  at: number;
  project?: string;
  projectName?: string;
  split: boolean;
  forward?: string;
  result?: string;
  latest: number;
  schedule?: string;
  request?: PendingTask;
  anchor: string;
  task?: string;
  topic?: string;
  space?: string;
  delivered: boolean;
  progress?: { step: string; completed?: number; total?: number; past: string[]; next: string[] };
};
export type Delivery = {
  id: string;
  name: string;
  mime: string;
  at: number;
  bytes: number;
  series: string;
  version: number;
  flow: string;
  project?: string;
  projectName?: string;
  schedule?: string;
  task?: string;
  data?: string;
  preview?: string;
};
export type Schedule = {
  task?:string;
  taskName?:string;
  topic?:string;
  archived?:boolean;
  taskStatus?: string;
  blocked?: boolean;
  blockedReason?: 'approval' | 'input' | 'session' | 'attention' | 'firstTurn' | 'maintenance';
  deferred?: boolean;
  id: string;
  name: string;
  prompt: string;
  project?: string;
  space?: string;
  projectName?: string;
  rule?: { every: number } | { cron: string } | { at: string } | null;
  days: number[];
  time: string;
  zone: string;
  next: number;
  updated: number;
  enabled: boolean;
  busy: boolean;
};
export type Quote = { name: string; flow?: string; appendTo?: string; reference?: string };
export type Pane = 'pulse' | 'files' | 'schedules' | 'search' | 'settings' | 'memory' | 'jobs';
export type Detail =
  | { kind: 'file'; id: string }
  | { kind: 'schedule'; id: string }
  | { kind: 'editor'; schedule?: Schedule }
  | { kind: 'entry'; entry: Entry; query?: string };
export type Navigation = {
  pane?: Pane;
  group?: string;
  open: (pane: Pane, group?: string) => void;
  inspect: (detail: Detail) => void;
  jump: (id: string, expand?: string, query?: string) => void;
  latest: () => void;
  quote: (item: Quote) => void;
  reveal: (target: BotTarget) => void;
  refresh: () => void;
  error: (err: unknown) => void;
};
export type Page<T> = { archivedCount?:number; items: T[]; next?: number | string };
export type ChatPage = Page<Entry> & {
  unread?: string[];
  sources?:string[];
  versions?: Record<string, number>;
  watermarks?:Record<string,number>;
  changes?: {id:string;flow?:string;seq?:number}[];
  active?: Job[]; jobs: Job[]; version: number };
export type Controls = {
  workspace: Workspace;
  nav: Navigation;
  jobs: Job[];
  active: Job[];
  agent: AgentSelection;
  revision: number;
  selection?: Quote;
};
export const timeZone = () => Intl.DateTimeFormat().resolvedOptions().timeZone;
export const agentKey = (host = '') => scopedKey(host ? 'bot.agent.' + host : 'bot.agent');
export const draftKey = (host?: string) => scopedKey(host ? 'bot.draft.' + host : 'bot.draft');
export const readAgent = (host?: string): AgentSelection =>
  JSON.parse(localStorage.getItem(agentKey(host)) || 'null') || { agent: 'codex' };

// Serialize picker changes. A slower refresh must never overwrite a later save.
let writes = Promise.resolve();
export function saveAgent(selection: AgentSelection, hostId = '') {
  const key = agentKey(hostId);
  const save = writes.then(async () => {
    const result = await workspaceApi<{ selection: AgentSelection }>('saveBotAgent', { selection, hostId });
    localStorage.setItem(key, JSON.stringify(result.selection));
    window.dispatchEvent(new Event('cala:bot-settings'));
    return result.selection;
  });
  writes = save.then(() => {}, () => {});
  return save;
}

export async function syncAgent(hostId = '') {
  const pending = writes;
  const key = agentKey(hostId);
  await pending;
  const { selection } = await workspaceApi<{ selection: AgentSelection | null }>('getBotAgent', { hostId });
  if (pending !== writes || key !== agentKey(hostId)) return;
  let current = selection;
  if (!current && localStorage.getItem(key)) {
    const result = await workspaceApi<{ selection: AgentSelection }>('saveBotAgent', {
      selection: readAgent(hostId), hostId, initialize: true,
    });
    current = result.selection;
  }
  if (current && pending === writes && key === agentKey(hostId)) {
    localStorage.setItem(key, JSON.stringify(current));
    window.dispatchEvent(new Event('cala:bot-settings'));
  }
}
export const time = (at: number, zone?: string) =>
  new Date(at).toLocaleTimeString(currentLocale(), {
    hour: '2-digit',
    minute: '2-digit',
    hourCycle: 'h23',
    timeZone: zone,
  });
export function day(at: number, zone?: string) {
  const d = new Date(at);
  const absolute = (n: Date) => n.toLocaleDateString('sv-SE', { timeZone: zone });
  if (absolute(d) === absolute(new Date())) return t('today');
  return d.toLocaleDateString(currentLocale(), { month: 'short', day: 'numeric', timeZone: zone });
}
export const stamp = (at: number, zone?: string) => day(at, zone) + ' ' + time(at, zone);
export const target = (e: Entry): BotTarget => ({
  taskId: e.task,
  topicId: e.topic,
  projectId: e.project,
  space: e.space,
  requestId: e.kind.startsWith('request.') ? e.data?.id : undefined,
});
export const ongoing = (job: Job) =>
  job.state === 'running' || job.state === 'waiting' || job.state === 'stopping';
export const isActive = (job: Job) => ongoing(job) && !job.forward && (!job.split || job.state === 'waiting');
export const title = (job: Job, jobs: Job[]) => {
  if (
    !job.projectName ||
    job.title.includes(job.projectName) ||
    !jobs.some((j) => j.id !== job.id && j.title === job.title && j.project !== job.project)
  )
    return job.title;
  return job.projectName + ' · ' + job.title;
};
export function status(state: State) {
  switch (state) {
    case 'idle':
      return t('botDone');
    case 'waiting':
      return t('botPending');
    case 'stopped':
      return t('botStopped');
    case 'stopping':
      return t('botStopping');
    case 'error':
      return t('botFailed');
    case 'interrupted':
      return t('botInterrupted');
    default:
      return t('botWorking');
  }
}
export function stepParts(job: Job): [string, string?] {
  if (job.request) return [t(job.request.kind)];
  if (job.state === 'idle' && job.delivered) return [t('botDelivered')];
  const p = job.progress;
  if (job.state !== 'running' || !p) return [status(job.state)];
  return p.total ? [p.step, `${p.completed ?? 0}/${p.total}`] : [p.step];
}
export const step = (job: Job) => stepParts(job).join(' ');
