import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  Check,
  CheckCircle2,
  Circle,
  CircleDashed,
  Command,
  CornerDownLeft,
  Forward,
  MessageCircleQuestion,
  Pencil,
  Plus,
  Search,
  ShieldCheck,
  TriangleAlert,
  WifiOff,
  X,
} from 'lucide-react';
import { useVirtualizer } from '@tanstack/react-virtual';
import { uiText } from '../../i18n';
import { workspaceError, type WorkspaceApi } from '../../api/workspace';
import { addAttachments, needsFile, uploadAttachments, type DraftAttachment } from '../../api/attachments';
import { scopedKey } from '../../api/offline';
import { Modal } from '../../ui/Modal';
import { ChoicePicker } from '../../ui/ChoicePicker';
import { SubmitButton } from '../../ui/SubmitButton';
import { highlighted } from '../navigation/useGoTo';
import { CreationAttachments } from '../topics/CreationAttachments';
import { agentNames } from '../topics/AgentPicker';
import { ComposerInput } from './ComposerInput';
import { useSendMode, useSessionQueue } from './SessionMessaging';
import { sendTurn } from './sendTurn';
import { appendSessionDraft, type ForwardReceipt, type MessageReference } from './references';
import { chord, mac, primary } from '../shortcuts';
import type { SessionTask } from './transcript';

const submitShortcut = primary + '+Enter';

export interface ForwardCandidate {
  id: string;
  rawId: string;
  topicId: string;
  rawTopicId: string;
  hostId: string;
  projectId: string;
  projectName: string;
  deviceName?: string;
  topicTitle: string;
  title: string;
  agent: string;
  model?: string | null;
  status: string;
  boardState: 'done' | 'working' | 'attention' | 'issue' | 'idle';
  offline: boolean;
  sameTopic: boolean;
}

export interface ForwardDialogProps {
  api: WorkspaceApi;
  spaceId: string;
  sourceEntryId: string;
  sourceHostId: string;
  sourceProjectId: string;
  reference: MessageReference;
  initialPrompt?: string;
  initialFiles?: DraftAttachment[];
  projects: { id: string; name: string }[];
  candidates: ForwardCandidate[];
  multiline?: boolean;
  onCreateNew: (draft: { reference: MessageReference; prompt: string; files: DraftAttachment[] }) => void;
  onForwarded: (receipt: ForwardReceipt) => void;
  close: () => void;
}

type ListRow =
  | { kind: 'group'; label: string }
  | { kind: 'target'; target: ForwardCandidate };

function statusLabel(target: ForwardCandidate): string | undefined {
  if (target.offline) return uiText('offline');
  if (target.status === 'running') return uiText('boardWorking');
  if (target.status === 'waiting_for_approval') return uiText('reviewRequest');
  if (target.status === 'needs_input') return uiText('answerQuestion');
  if (target.status === 'failed' || target.status === 'interrupted') return uiText('interrupted');
  return undefined;
}

export function ForwardDialog({
  api,
  spaceId,
  sourceEntryId,
  sourceHostId,
  sourceProjectId,
  reference,
  initialPrompt = '',
  initialFiles = [],
  projects,
  candidates,
  multiline,
  onCreateNew,
  onForwarded,
  close,
}: ForwardDialogProps) {
  const [sendMode] = useSendMode();
  const queue = useSessionQueue();
  const [quoteText, setQuoteText] = useState(reference.text);
  const [editingQuote, setEditingQuote] = useState(false);
  const [query, setQuery] = useState('');
  const [project, setProject] = useState('ALL');
  const [prompt, setPrompt] = useState(initialPrompt);
  const [files, setFiles] = useState<DraftAttachment[]>(initialFiles);
  const [busy, setBusy] = useState(false);
  const [uploading, setUploading] = useState(false);
  const [error, setError] = useState('');
  const searchRef = useRef<HTMLInputElement>(null);
  const quoteEditorRef = useRef<HTMLTextAreaElement>(null);
  const composerRef = useRef<HTMLTextAreaElement>(null);
  const listRef = useRef<HTMLDivElement>(null);

  const recentOrder = useMemo(() => {
    try {
      const saved: string[] = JSON.parse(localStorage.getItem(scopedKey('cala.goto.v1.host.' + spaceId)) || '[]');
      const map = new Map<string, number>();
      saved.forEach((entry, index) => {
        if (entry.startsWith('task:')) map.set(entry.slice(5), index);
      });
      return map;
    } catch {
      return new Map<string, number>();
    }
  }, [spaceId]);

  const term = query.trim().toLocaleLowerCase();
  const filtered = useMemo(() => {
    const matching = candidates.filter((item) => {
      if (project !== 'ALL' && item.projectId !== project) return false;
      if (!term) return true;
      return (
        item.title.toLocaleLowerCase().includes(term) ||
        item.topicTitle.toLocaleLowerCase().includes(term) ||
        item.projectName.toLocaleLowerCase().includes(term) ||
        (item.deviceName?.toLocaleLowerCase().includes(term) ?? false)
      );
    });
    const sameTopic = matching.filter((item) => item.sameTopic);
    const others = matching.filter((item) => !item.sameTopic);
    others.sort((a, b) => {
      const ra = recentOrder.get(a.id) ?? Number.MAX_SAFE_INTEGER;
      const rb = recentOrder.get(b.id) ?? Number.MAX_SAFE_INTEGER;
      if (ra !== rb) return ra - rb;
      if (a.projectId === sourceProjectId && b.projectId !== sourceProjectId) return -1;
      if (b.projectId === sourceProjectId && a.projectId !== sourceProjectId) return 1;
      return a.title.localeCompare(b.title);
    });
    return { sameTopic, others, ordered: [...sameTopic, ...others] };
  }, [candidates, project, term, recentOrder, sourceProjectId]);

  const [selectedId, setSelectedId] = useState(() => filtered.ordered[0]?.id ?? '');
  useEffect(() => {
    if (!filtered.ordered.length) {
      setSelectedId('');
      return;
    }
    if (!filtered.ordered.some((item) => item.id === selectedId)) {
      setSelectedId(filtered.ordered[0].id);
    }
  }, [filtered.ordered, selectedId]);

  const selected = filtered.ordered.find((item) => item.id === selectedId);
  const rows = useMemo<ListRow[]>(() => {
    const result: ListRow[] = [];
    if (filtered.sameTopic.length) {
      result.push({ kind: 'group', label: uiText('sameTopic') });
      for (const target of filtered.sameTopic) result.push({ kind: 'target', target });
    }
    if (filtered.others.length) {
      result.push({ kind: 'group', label: uiText('recentSessions') });
      for (const target of filtered.others) result.push({ kind: 'target', target });
    }
    return result;
  }, [filtered]);

  const windowed = rows.length > 32;
  const virtualizer = useVirtualizer({
    enabled: windowed,
    count: rows.length,
    getScrollElement: () => listRef.current,
    estimateSize: (index) => (rows[index]?.kind === 'group' ? 28 : 54),
    overscan: 6,
  });

  const editedReference = useMemo<MessageReference>(
    () => ({
      ...reference,
      text: quoteText.trim(),
      excerpt: reference.excerpt || quoteText.trim() !== reference.text.trim(),
    }),
    [reference, quoteText],
  );

  // Scope composer completion API to the selected target's execution host.
  const targetApi = useCallback<WorkspaceApi>(
    (op, args) => {
      const payload = args && typeof args === 'object' ? args : {};
      return api(op, selected?.hostId ? { ...payload, hostId: selected.hostId } : payload);
    },
    [api, selected?.hostId],
  );

  const deliveryAction = useMemo<'reply' | 'queue' | 'steer'>(() => {
    if (!selected) return 'reply';
    if (selected.status === 'waiting_for_approval' || selected.status === 'needs_input') return 'queue';
    if (selected.status === 'running') return sendMode === 'steer' ? 'steer' : 'queue';
    return 'reply';
  }, [selected, sendMode]);

  const primaryLabel =
    deliveryAction === 'queue'
      ? uiText('addToQueue')
      : deliveryAction === 'steer'
        ? uiText('steerNow')
        : uiText('sendNow');

  const canSend =
    !busy &&
    Boolean(selected) &&
    !selected?.offline &&
    Boolean(editedReference.text) &&
    !files.some(needsFile);

  const canDraft = !busy && Boolean(selected) && Boolean(editedReference.text) && !files.some(needsFile);

  function moveSelection(delta: number) {
    if (!filtered.ordered.length) return;
    const currentIndex = filtered.ordered.findIndex((item) => item.id === selectedId);
    const nextIndex = (Math.max(0, currentIndex) + delta + filtered.ordered.length) % filtered.ordered.length;
    const next = filtered.ordered[nextIndex];
    setSelectedId(next.id);
    if (windowed) {
      const rowIndex = rows.findIndex((row) => row.kind === 'target' && row.target.id === next.id);
      if (rowIndex >= 0) virtualizer.scrollToIndex(rowIndex, { align: 'auto' });
    }
  }

  function handleSaveDraft() {
    if (!selected || !canDraft) return;
    const { refsOverflow } = appendSessionDraft(selected.hostId, selected.rawId, {
      reference: editedReference,
      prompt,
    });
    if (refsOverflow) {
      setError(uiText('upTo8References'));
      return;
    }
    if (files.length) {
      const deliveryKey = selected.hostId + '/' + selected.rawId;
      const existing = queue.draftFiles.get(deliveryKey) ?? [];
      const compatible =
        selected.hostId === sourceHostId ? files : files.filter((item) => Boolean(item.file));
      const added = addAttachments(
        existing,
        compatible.flatMap((item) => (item.file ? [item.file] : [])),
      );
      if (added) {
        const receipts = compatible.filter((item) => !item.file && item.id);
        queue.draftFiles.set(deliveryKey, [...added, ...receipts].slice(0, 8));
      }
    }
    onForwarded({
      entryId: sourceEntryId,
      targetId: selected.id,
      targetTopicId: selected.topicId,
      targetTitle: selected.title,
      mode: 'draft',
    });
    close();
  }

  async function handleSubmit(event?: React.FormEvent) {
    event?.preventDefault();
    if (!selected || !canSend) return;
    setBusy(true);
    setError('');
    try {
      const sendFiles =
        selected.hostId === sourceHostId ? files : files.filter((item) => Boolean(item.file));
      setUploading(sendFiles.some((item) => Boolean(item.file)));
      const uploaded = sendFiles.length ? await uploadAttachments(api, selected.hostId, sendFiles) : [];
      setUploading(false);
      const references = [editedReference];
      let mode: ForwardReceipt['mode'] = 'sent';
      const enqueue = () => {
        mode = 'queued';
        queue.add({
          task: selected.rawId,
          topic: selected.rawTopicId,
          hostId: selected.hostId,
          prompt,
          attachments: uploaded.length ? uploaded : undefined,
          references,
        });
      };
      if (deliveryAction === 'queue') {
        enqueue();
      } else {
        let turn: string | undefined;
        if (deliveryAction === 'steer') {
          const live = await api<Pick<SessionTask, 'session'>>('getTask', {
            id: selected.rawId,
            hostId: selected.hostId,
            metrics: true,
          });
          turn = live.session.active_turn_id;
          if (turn) mode = 'steered';
        }
        await sendTurn(turn, {
          steer: (expected_turn_id) =>
            api('steer', {
              id: selected.rawId,
              hostId: selected.hostId,
              prompt,
              attachments: uploaded,
              references,
              expected_turn_id,
            }),
          reply: () =>
            api('reply', {
              id: selected.rawId,
              hostId: selected.hostId,
              prompt,
              attachments: uploaded,
              references,
              expected_idle: true,
            }),
          enqueue,
          samePairing: () => true,
          workspaceError,
        });
      }
      onForwarded({
        entryId: sourceEntryId,
        targetId: selected.id,
        targetTopicId: selected.topicId,
        targetTitle: selected.title,
        mode,
      });
      close();
    } catch (e) {
      setUploading(false);
      setError(workspaceError(e));
    } finally {
      setBusy(false);
    }
  }

  function renderRow(row: ListRow, key: React.Key, style?: React.CSSProperties) {
    if (row.kind === 'group') {
      return (
        <div className="forward-group-label" key={key} style={style}>
          {row.label}
        </div>
      );
    }
    const { target } = row;
    const isSelected = target.id === selectedId;
    const badge = statusLabel(target);
    const StateIcon = target.offline
      ? WifiOff
      : target.boardState === 'working'
        ? CircleDashed
        : target.boardState === 'done'
          ? CheckCircle2
          : target.boardState === 'issue'
            ? TriangleAlert
            : target.status === 'waiting_for_approval'
              ? ShieldCheck
              : target.status === 'needs_input'
                ? MessageCircleQuestion
                : Circle;
    const meta = target.sameTopic
      ? [agentNames[target.agent] || target.agent, target.model && target.model !== 'default' ? target.model : '']
          .filter(Boolean)
          .join(' · ')
      : [target.projectName, target.topicTitle !== target.title ? target.topicTitle : '', target.deviceName]
          .filter(Boolean)
          .join(' · ');
    return (
      <button
        type="button"
        role="option"
        aria-selected={isSelected}
        className="forward-target-row"
        data-selected={isSelected || undefined}
        data-offline={target.offline || undefined}
        data-state={target.offline ? 'offline' : target.boardState}
        key={key}
        style={style}
        onClick={() => {
          setSelectedId(target.id);
          setError('');
        }}
      >
        <span className="forward-target-state" aria-hidden="true">
          <StateIcon size={15} />
        </span>
        <span className="forward-target-main">
          <span className="forward-target-title-line">
            <span className="forward-target-title">{highlighted(target.title, term)}</span>
            {badge && (
              <span className="forward-target-badge" data-state={target.offline ? 'offline' : target.boardState}>
                {badge}
              </span>
            )}
          </span>
          {meta && <span className="forward-target-meta">{highlighted(meta, term)}</span>}
        </span>
        {isSelected && (
          <span className="forward-target-check" aria-hidden="true">
            <Check size={15} />
          </span>
        )}
      </button>
    );
  }

  const projectItems = useMemo(
    () => [{ value: 'ALL', label: uiText('allProjects') }, ...projects.map((p) => ({ value: p.id, label: p.name }))],
    [projects],
  );

  return (
    <Modal
      className="project-editor project-sheet forward-dialog"
      aria-labelledby="forward-dialog-title"
      onClose={() => {
        if (!busy) close();
      }}
    >
      <form
        onSubmit={handleSubmit}
        onKeyDown={(event) => {
          if (event.defaultPrevented || event.nativeEvent.isComposing || chord(event) !== submitShortcut) return;
          event.preventDefault();
          if (canSend && !event.repeat) void handleSubmit();
        }}
      >
        <header className="project-sheet-heading">
          <h1 id="forward-dialog-title">{uiText('forwardToSession')}</h1>
          <button
            type="button"
            className="sheet-dismiss"
            aria-label={uiText('dismissProject')}
            disabled={busy}
            onClick={close}
          >
            <X size={18} />
          </button>
        </header>

        <div className="forward-body">
          <div className="forward-quote-box" data-editing={editingQuote || undefined}>
            <div className="forward-quote-meta">
              <span className="forward-quote-src">
                <Forward size={13} aria-hidden="true" />
                <span>{uiText('quotedFrom', { title: reference.source_title || uiText('chatSession') })}</span>
              </span>
              <button
                type="button"
                className="forward-quote-edit"
                disabled={busy}
                onClick={() => {
                  const next = !editingQuote;
                  setEditingQuote(next);
                  if (next) requestAnimationFrame(() => quoteEditorRef.current?.focus({ preventScroll: true }));
                }}
              >
                {!editingQuote && <Pencil size={12} aria-hidden="true" />}
                <span>{uiText(editingQuote ? 'doneEditing' : 'trimQuote')}</span>
              </button>
            </div>
            {editingQuote ? (
              <textarea
                ref={quoteEditorRef}
                className="forward-quote-editor"
                rows={4}
                aria-label={uiText('quotedReferences')}
                value={quoteText}
                onChange={(e) => setQuoteText(e.target.value)}
              />
            ) : (
              <div className="forward-quote-text">{quoteText.replace(/\s*\n+\s*/g, ' ')}</div>
            )}
          </div>

          <div className="forward-search-row">
            <label className="forward-search-field">
              <Search size={15} aria-hidden="true" />
              <input
                ref={searchRef}
                autoFocus={!multiline}
                type="text"
                value={query}
                disabled={busy}
                aria-label={uiText('searchSessionsOrTopics')}
                placeholder={uiText('searchSessionsOrTopics')}
                onChange={(e) => setQuery(e.target.value)}
                onKeyDown={(e) => {
                  if (e.nativeEvent.isComposing || e.nativeEvent.keyCode === 229) return;
                  if (e.key === 'ArrowDown') {
                    e.preventDefault();
                    moveSelection(1);
                  } else if (e.key === 'ArrowUp') {
                    e.preventDefault();
                    moveSelection(-1);
                  }
                }}
              />
              {query && (
                <button
                  type="button"
                  className="forward-search-clear"
                  aria-label={uiText('clear')}
                  onClick={() => {
                    setQuery('');
                    searchRef.current?.focus({ preventScroll: true });
                  }}
                >
                  <X size={14} />
                </button>
              )}
            </label>
            <div className="forward-project-filter">
              <ChoicePicker
                label={uiText('project')}
                hideLabel
                value={project}
                onChange={setProject}
                disabled={busy}
                items={projectItems}
                triggerStyle="capsule"
              />
            </div>
          </div>

          <div className="forward-target-list" ref={listRef} role="listbox" aria-label={uiText('forwardToSession')}>
            {!rows.length ? (
              <div className="forward-empty" role="status">
                {uiText('noMatchingSessions')}
              </div>
            ) : windowed ? (
              <div style={{ height: virtualizer.getTotalSize(), position: 'relative' }}>
                {virtualizer.getVirtualItems().map((item) =>
                  renderRow(rows[item.index], item.key, {
                    position: 'absolute',
                    top: 0,
                    left: 0,
                    width: '100%',
                    transform: `translateY(${item.start}px)`,
                  }),
                )}
              </div>
            ) : (
              rows.map((row, index) => renderRow(row, row.kind === 'group' ? 'g:' + row.label : row.target.id + index))
            )}
          </div>

          <button
            type="button"
            className="forward-new-session"
            disabled={busy || !editedReference.text}
            onClick={() => onCreateNew({ reference: editedReference, prompt, files })}
          >
            <Plus size={15} aria-hidden="true" />
            <span>{uiText('newSessionOrTopic')}</span>
          </button>
        </div>

        <footer className="forward-footer">
          <CreationAttachments files={files} onChange={setFiles} onError={setError} disabled={busy}>
            {(pasteImages) => (
              <ComposerInput
                multiline={multiline}
                composer={composerRef}
                api={targetApi}
                agent={selected?.agent || 'codex'}
                taskId={selected && !selected.offline ? selected.rawId : ''}
                draft={prompt}
                setDraft={setPrompt}
                send={() => {
                  if (canSend) void handleSubmit();
                }}
                commands={false}
                rows={2}
                disabled={busy}
                label={uiText('forwardNotePlaceholder')}
                placeholder={uiText('forwardNotePlaceholder')}
                paste={pasteImages}
              />
            )}
          </CreationAttachments>

          {selected?.offline && !error && (
            <p className="forward-notice" role="status">
              {uiText('targetOfflineDraftOnly')}
            </p>
          )}
          {error && (
            <p className="forward-error" role="alert">
              {error}
            </p>
          )}

          <div className="forward-footer-actions">
            <button type="button" className="forward-draft-button" disabled={!canDraft} onClick={handleSaveDraft}>
              {uiText('saveToDraft')}
            </button>
            <SubmitButton
              disabled={!canSend}
              busy={busy}
              uploading={uploading}
              progress={uiText('sending')}
            >
              {primaryLabel}
              <kbd aria-hidden="true">
                {mac ? <Command size={11} /> : 'Ctrl'}
                <CornerDownLeft size={14} />
              </kbd>
            </SubmitButton>
          </div>
        </footer>
      </form>
    </Modal>
  );
}
