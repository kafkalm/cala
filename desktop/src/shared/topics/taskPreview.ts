import { currentLocale, uiText } from '../../i18n/catalog.cjs';

export type TaskPreview = {
  kind: 'text' | 'tool' | 'plan' | 'status' | 'error' | 'prompt';
  action?: string;
  text: string;
  at?: number;
  event_id?: number;
};

export type FormattedPreview = {
  kind: TaskPreview['kind'];
  action?: string;
  verb?: string;
  text: string;
  mono?: boolean;
  muted?: boolean;
};

type TaskState = 'done' | 'working' | 'attention' | 'issue' | 'idle';

export function previewState(status: string): TaskState {
  switch (status) {
    case 'completed': return 'done';
    case 'running': return 'working';
    case 'needs_input':
    case 'waiting_for_approval': return 'attention';
    case 'failed':
    case 'interrupted': return 'issue';
    default: return 'idle';
  }
}

function formatTool(preview: TaskPreview): FormattedPreview | undefined {
  const text = preview.text.trim();
  if (!text) return undefined;
  switch (preview.action) {
    case 'run':
      return { kind: 'tool', action: 'run', verb: uiText('toolRun'), text, mono: true };
    case 'read':
      return { kind: 'tool', action: 'read', verb: uiText('toolRead'), text, mono: true };
    case 'edit':
      return { kind: 'tool', action: 'edit', verb: uiText('edit'), text, mono: true };
    case 'search':
      return { kind: 'tool', action: 'search', verb: uiText('search'), text };
    case 'list':
      return { kind: 'tool', action: 'list', verb: uiText('toolList'), text, mono: true };
    default:
      return { kind: 'tool', action: preview.action ?? 'tool', text };
  }
}

function formatStatus(preview: TaskPreview): FormattedPreview {
  if (preview.action === 'quota_wait') {
    const time = preview.at
      ? new Date(preview.at).toLocaleTimeString(currentLocale(), { hour: '2-digit', minute: '2-digit' })
      : '';
    return {
      kind: 'status',
      action: 'quota_wait',
      text: time ? uiText('quotaWait', { time }) : uiText('waiting'),
      muted: true,
    };
  }
  if (preview.action === 'retrying') {
    return {
      kind: 'status',
      action: 'retrying',
      text: [uiText('retry'), preview.text].filter(Boolean).join(' '),
      muted: true,
    };
  }
  return {
    kind: 'status',
    action: 'starting',
    text: preview.text || uiText('thinking'),
    muted: true,
  };
}

function isDuplicateText(candidate: string, existing?: string): boolean {
  if (!existing) return false;
  const a = candidate.trim().toLocaleLowerCase();
  const b = existing.trim().toLocaleLowerCase();
  return !a || a === b || b.includes(a) || a.includes(b);
}

export function formatTaskPreview(
  task: { status: string; attention?: { kind?: string } | null; preview?: TaskPreview | null },
  state: TaskState,
  actionText?: string,
): FormattedPreview | undefined {
  const preview = task.preview;
  const text = preview?.text.trim();
  if (state === 'idle') {
    return preview?.kind === 'prompt' && text ? { kind: 'prompt', text, muted: true } : undefined;
  }
  if (state === 'working') {
    if (task.status === 'completed' && task.attention?.kind === 'checking' && !text) {
      return { kind: 'status', action: 'checking', text: uiText('checkingReply'), muted: true };
    }
    if (preview?.kind === 'status') return formatStatus(preview);
    if (!text || preview?.kind === 'prompt') {
      return { kind: 'status', action: 'starting', text: uiText('thinking'), muted: true };
    }
  }
  if (!preview || !text || preview.kind === 'status' || preview.kind === 'prompt') return undefined;
  if (state === 'attention' && isDuplicateText(text, actionText)) return undefined;
  return preview.kind === 'tool' ? formatTool(preview) : { kind: preview.kind, text };
}

export function previewPlainText(formatted: FormattedPreview): string {
  return formatted.verb ? `${formatted.verb} ${formatted.text}` : formatted.text;
}
