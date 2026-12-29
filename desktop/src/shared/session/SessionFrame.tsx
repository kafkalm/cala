import { deviceToken } from '../../api/host';
import { missingFile, type FilePanel } from './filePanels';
import { accepted, outstanding, reconcile, type PendingSend } from './delivery';
import { newId } from '../../ui/newId';
import { sendTurn } from './sendTurn';
import { Tooltip } from '@base-ui/react/tooltip';
import { replyAction, replyChange } from './replyReview';
import { flushSync } from 'react-dom';
import { ChildSessions, SessionDelegations, type RelatedSessions } from './SessionDelegations';
import { NativeAgentInspector } from './NativeAgents';
import { workspaceKey, workspaceRef } from '../../api/workspaceSnapshot';
import { answerPreview } from './messageBlocks';
import type { SearchHit } from '../navigation/useGoTo';
import { renderedMatches } from '../../ui/textMatches';
import { LatestButton, TurnNavigator } from './TurnNavigator';
import { ChatSwitch, SideChat, useSideChat } from './SideChat';
import { isContextCommand, sideQuestion } from './completion';
import { GitStatus } from '../monitor/MergeQueue';
import { displayPaused, pollWhileVisible } from '../spaces/workspacePolling';
import { boardTaskStatus, type TopicGit } from '../spaces/boardModel';
import { uiText } from '../../i18n';
import { workspaceError } from '../../api/workspace';
import { capturePosition, observeLaterMessages, preserveReadingPosition, restorePosition, type ReadingPosition } from '../../ui/readingPosition';
import {
  sessionHistory,
  offlineScope,
  offlineDrafts,
  scopedKey,
  readWorkspace,
  saveWorkspace,
} from '../../api/offline';

import { ComposerInput } from './ComposerInput';
import { compactError, ContextWindow } from './ContextWindow';
import { VoiceInput } from './VoiceInput';
import type { SessionReply } from './transcript';
import { deliveryStatus, useSendMode, useSessionQueue } from './SessionMessaging';
import { addAttachments, needsFile, uploadAttachments, type DraftAttachment } from '../../api/attachments';
import { useAgentAccess } from '../topics/AgentPicker';
import { SessionConfiguration, type ConfigChange } from './SessionConfiguration';
import { SessionRequest, type SessionRequestData } from './SessionRequest';
import React, { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';

import {
  MessageSquare,
  Plus,
  FileText,
  Forward,
  X,
  ListPlus,
  CornerUpRight,
  ArrowUp,
  Square,
  LoaderCircle,
} from 'lucide-react';
import { DraftReferences } from './QuotedReferences';
import {
  draftReferencesKey,
  MAX_REFERENCES,
  readDraftReferences,
  writeDraftReferences,
  type ForwardReceipt,
  type MessageReference,
} from './references';
import type { Appearance } from '../../useAppearance';
import { Markdown, SessionReceipt, SessionTranscript, type ContentProps, type FileContent } from './SessionContent';
import type { SessionArtifact } from './transcript';
import { absolute, batchFileChecks, workspacePath, type RootInfo } from './fileLinks';
import { SessionImageDialog, type ChatImage } from './SessionImageDialog';
import type { ToolAction } from '../shortcuts';
import { SessionTools } from './SessionTools';
import {
  AttachmentName,
  AttachmentThumbnail,
  focusBesideAttachment,
  pasteImages,
  useAttachmentTray,
} from '../../ui/AttachmentTray';
import { needsReplyStart, responseReceipt, transcript, workspaceRevision, type SessionTask, type SessionEvent, type ChatEntry } from './transcript';

import { entryLabel, taskHeading, type Race } from '../topics/raceDraft';

function SessionTitle({ name }: { name: string }) {
  const text = useRef<HTMLSpanElement>(null);
  const [clipped, setClipped] = useState(false);
  useLayoutEffect(() => {
    const el = text.current!;
    const measure = () => setClipped(el.scrollWidth > el.clientWidth);
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  }, [name]);

  return (
    <Tooltip.Root disabled={!clipped}>
      <Tooltip.Trigger
        render={<span ref={text} />}
        className="session-title-text"
        data-clipped={clipped || undefined}
        tabIndex={clipped ? 0 : undefined}
        delay={240}
      >
        {name}
      </Tooltip.Trigger>
      {clipped && (
        <Tooltip.Portal container={document.querySelector('.workspace-app')}>
          <Tooltip.Positioner
            className="base-positioner"
            side="bottom"
            align="start"
            sideOffset={7}
            collisionPadding={12}
          >
            <Tooltip.Popup className="base-popup session-title-tip">{name}</Tooltip.Popup>
          </Tooltip.Positioner>
        </Tooltip.Portal>
      )}
    </Tooltip.Root>
  );
}

type RequestRow = { request: SessionRequestData; pending: boolean; receipt?: ChatEntry };

export interface SessionProps {
  obscured?: boolean;
  visible: boolean;
  raceAction?: (respond:(text:string)=>void) => React.ReactNode;
  adoptionOrigin?: DOMRect;
  raceView?: import('../topics/RaceCompare').RaceView;
  sources?: React.ReactNode;
  cachedAttention?: string;
  openVoiceSettings: () => void;
  related?: RelatedSessions;
  hostId?: string;
  openLayout?: { expanded?: boolean };
  attentionVisit?: number;
  searchHit?: SearchHit & { occurrence?: number };
  attentionRequest?: string;
  readingPositions: Map<string, ReadingPosition>;
  appearance: Appearance;
  topic: { id: string; title: string; entry_task_id?: string | null; git?: TopicGit; races?: Race[] };
  project: string;
  task: SessionTask;
  api: <T>(op: string, args?: unknown) => Promise<T>;
  refresh: () => Promise<void>;
  close: () => void;
  onForward?: (payload: {
    entryId: string;
    reference: MessageReference;
    attachments?: DraftAttachment[];
    trigger?: HTMLElement;
  }) => void;
  onOpenReference?: (reference: MessageReference, trigger: HTMLElement) => void;
  forwardReceipt?: ForwardReceipt;
  onOpenForwardTarget?: (receipt: ForwardReceipt, trigger: HTMLElement) => void;
}

type Interaction = {
  sharedPrompt?: string;
  comparisonAgents?: ReturnType<typeof useAgentAccess>;
  externalLinks?: boolean;
  holdToCopy?: boolean;
  readOnlyFiles?: boolean;
  sideBySide?: boolean;
  subagentSheet?: boolean;
  filePanel?: FilePanel;
  snapshotOnly?: boolean;
  multiline?: boolean;
  // A restored question must be reconciled with the current Core request before answering.
  validateReply?: (request: SessionRequestData) => Promise<SessionRequestData[] | undefined>;
  initialPosition?: ReadingPosition;
  savePosition?: (node: HTMLElement, stick: boolean) => ReadingPosition | undefined;
  onResize?: (node: HTMLElement, stick: boolean, widthChanged: boolean) => void;
  beforeLayout?: (node: HTMLElement, stick: boolean) => void;
  focusRequest?: (target: HTMLElement) => HTMLElement | null;
  renderTerminal?: (active: boolean, number: number, open: ContentProps['open'], directory?: string) => React.ReactNode;
  focusOnSend?: boolean;
  keepExplorerOnEmpty?: boolean;
  onToolTabs?: (hasTabs: boolean) => void;
  onExplorerClose?: () => void;
};
function ForkHistory({task,related,api,content}:{
  task: SessionTask; related: RelatedSessions; api: SessionProps['api']; content: ContentProps;
}) {
  const [events,setEvents]=useState<SessionEvent[]>([]);
  const [more,setMore]=useState(true);
  const [error,setError]=useState('');
  const [busy,setBusy]=useState(false);
  const parentId=task.fork_from;
  const parent=related.tasks.find(row=>workspaceRef(row.id).id===parentId);
  if(!parentId||!parent||!task.fork_at)return null;
  const before=events[0]?.id??task.fork_at+1;
  async function load(){
    if(busy||!more)return;
    setBusy(true);setError('');
    try{
      const page=await api<{events:SessionEvent[]}>('events',{task_id:parentId,before});
      setEvents(rows=>[...page.events,...rows]);
      setMore(page.events.length===100);
    }catch(e){setError(workspaceError(e))}
    finally{setBusy(false)}
  }
  return <div className="fork-history">
    <details onToggle={e=>{if(e.currentTarget.open&&!events.length)void load()}}>
      <summary>{uiText('forkFrom')} · {parent.title}</summary>
      {busy&&!events.length&&<span role="status">{uiText('loading')}</span>}
      {error&&<button onClick={load}>{error}</button>}
      {!!events.length&&<SessionTranscript {...content} entries={transcript(events,{...parent,id:parentId,status:'completed'},more)}
        agent={parent.session.agent} earlierBefore={more&&!busy&&!error?before:undefined} loadEarlier={load}/>}
    </details>
    <button type="button" onClick={()=>related.openTask(parent.id)}>{uiText('forkParent')} ↗</button>
  </div>;
}

export function useSessionFile(api: SessionProps['api'], id: string) {
  const apiRef = useRef(api);
  apiRef.current = api;
  const fileRoot = useRef<RootInfo | null>(null);
  // Only probe a checkout if its executor understands non-creating reads.
  const passive = useMemo(() => {
    let capability: Promise<boolean> | undefined;
    return () => capability ??= apiRef.current<{ supports_passive_reads?: boolean }>('getTask', { id })
      .then(task => !!task.supports_passive_reads).catch(() => { capability = undefined; return false; });
  }, [id]);
  const loadFile = useCallback(
    async (path: string, event?: number, existingOnly = true) => {
      const attachment = /[/\\]attachments[/\\][a-f0-9]{64}[/\\]/i.test(path);
      if (existingOnly && !attachment && !(await passive())) throw Error('checkout_absent');
      const probe = existingOnly && !attachment ? { existing_only: true } : {};
      if (absolute(path) && !attachment) {
        try {
          fileRoot.current ??= (await apiRef.current<{ root: RootInfo }>('sessionFiles', { id, path: '', ...probe })).root;
          path = workspacePath(path, fileRoot.current);
        } catch (error) {
          // A generated image can live outside the checkout.
          if (!existingOnly || !event) throw error;
        }
      }
      const file = await apiRef.current<FileContent>('sessionFile', { id, path, event: absolute(path) ? event : undefined, ...probe });
      return { ...file, path };
    },
    [id, passive],
  );
  const resolveFile = useCallback(async (value: SessionArtifact, existingOnly = false): Promise<SessionArtifact> => {
    const file = await loadFile(value.path!, value.imageEvent, existingOnly);
    return {
      ...value,
      ...file,
      kind: file.mime.startsWith('image/')
        ? 'image'
        : file.mime.includes('markdown')
          ? 'markdown'
          : file.mime.includes('application/pdf')
            ? 'pdf'
            : 'file',
    };
  }, [loadFile]);
  return { apiRef, fileRoot, loadFile, resolveFile, passive };
}

export function useSession(
  {
    visible,
    raceAction,
    raceView,
    adoptionOrigin,
    sources,
    cachedAttention,
    openVoiceSettings,
    appearance,
    topic,
    project,
    task,
    api,
    refresh,
    related,
    openLayout,
    searchHit,
    attentionVisit = 0,
    attentionRequest,
    hostId = '',
    readingPositions,
    onForward,
    onOpenReference,
    forwardReceipt,
    onOpenForwardTarget,
  }: SessionProps,
  interaction: Interaction,
) {
  const { snapshotOnly, sideBySide, comparisonAgents } = interaction;
  const compact = !!comparisonAgents;
  const { t } = appearance;
  const [sendMode] = useSendMode(),
    queue = useSessionQueue();
  const { deliveries, draftFiles } = queue;
  const queued = queue.messages.filter((m) => m.task === task.id && m.hostId === hostId);
  const [contextRevision, setContextRevision] = useState(0);
  const contextCompacted = useCallback(() => {
    setContextUsage(null);
    setContextRevision((n) => n + 1);
  }, []);
  const [contextUsage, setContextUsage] = useState<SessionTask['session']['context_usage']>(null);
  // Only an opened session needs the original prompt as a fallback for
  // older histories whose first event did not include it.
  const [original, setOriginal] = useState<Pick<SessionTask, 'id' | 'prompt'>>();
  const prompt = task.prompt ?? (original?.id === task.id ? original.prompt : undefined);
  useEffect(() => {
    if (!visible || snapshotOnly) return;
    let active = true;
    setContextUsage(null);
    let needPrompt = task.prompt_heading != null && prompt == null;
    const stop = pollWhileVisible(
      async () => {
        if (compact && !needPrompt) return;
        const result = await api<Pick<SessionTask, 'session' | 'prompt'>>('getTask', {
          id: task.id,
          metrics: !needPrompt,
        });
        if (!active) return;
        if (needPrompt && result.prompt != null) {
          setOriginal({ id: task.id, prompt: result.prompt });
          needPrompt = false;
        }
        const next = result.session.context_usage;
        setContextUsage((prev) =>
          prev?.used_tokens === next?.used_tokens &&
          prev?.limit_tokens === next?.limit_tokens &&
          prev?.remaining_percent === next?.remaining_percent
            ? prev
            : next,
        );
      },
      // A failed metrics read says nothing about the current context.
      () => {},
      10000,
    );
    return () => {
      active = false;
      stop();
    };
  }, [api, task.id, task.prompt_heading, contextRevision, visible, snapshotOnly, compact]);
  const [verified, setVerified] = useState(!interaction.validateReply);
  const options = useAgentAccess(api, hostId, verified && !compact);
  const agentOptions = comparisonAgents ?? options;
  const canSteer = agentOptions.agents?.some((a) => a.id === task.session.agent && a.capabilities.steer);
  const entry = topic.races?.find((r) => r.roots.includes(task.id))?.roots.indexOf(task.id);
  const taskName = taskHeading(task, entry, topic);
  const heading = (
    <>
      {entry != null && <span className="race-entry-label">{entryLabel(entry)}</span>}
      <SessionTitle name={taskName} />
    </>
  );
  const context = entry == null && topic.title === taskName ? project : topic.title;
  const [expanded, setExpanded] = useState(!!raceView || !!adoptionOrigin || !!openLayout?.expanded);
  const [toolsOpen, setToolsOpen] = useState(false);
  const [hasToolTabs, setHasToolTabs] = useState(false);
  const [restoredPanel, setRestoredPanel] = useState(false);
  const [side, setSide] = useState<'closed' | 'main' | 'side'>('closed');
  const switches = side !== 'closed' && !toolsOpen;
  const showingSide = side === 'side' && !toolsOpen;
  const [childId,setChildId]=useState<string>();
  const [inspecting,setInspecting]=useState<{entryId:string;agentId:string;order?:string[]}>();
  const child=expanded&&!toolsOpen&&side==='closed'&&childId?related?.tasks.find(t=>t.id===childId):undefined;
  const attachmentInput = useRef<HTMLInputElement>(null);
  const deliveryName = 'delivery.' + (hostId ? JSON.stringify([hostId, task.id]) : task.id);
  const deliveryKey = scopedKey(deliveryName);
  const samePairing = () => deliveryKey === scopedKey(deliveryName);
  const [delivery, setDelivery] = useState(() => deliveries.get(deliveryKey));
  const cacheTask = hostId ? JSON.stringify([hostId, task.id]) : task.id;
  const chat = useSideChat(api, task.id, scopedKey('cala.session.side.' + cacheTask), task.session.agent);
  const [sideRequest, requestSide] = useState(() => sideBySide && (chat.turns.length || chat.draft) ? 1 : 0);
  const attachmentKey = scopedKey('attachments.' + cacheTask);
  const [attachments, setAttachments] = useState<DraftAttachment[]>(
    () => {
      const pending = outstanding(localStorage.getItem(deliveryKey));
      return (pending && !pending.filesEdited ? pending.attachments : undefined) ??
        draftFiles.get(deliveryKey) ?? JSON.parse(offlineDrafts()?.getItem(attachmentKey) || '[]');
    },
  );
  useEffect(() => {
    if (attachments.length) draftFiles.set(deliveryKey, attachments);
    else draftFiles.delete(deliveryKey);
    offlineDrafts()?.setItem(attachmentKey, JSON.stringify(attachments.map(({ name, id }) => ({ name, id }))));
  }, [draftFiles, deliveryKey, attachmentKey, attachments]);
  const tray = useAttachmentTray(attachments.length);
  const missingAttachments = attachments.some(needsFile);
  function attach(files: FileList | File[] | null) {
    if (!files?.length) return;
    const next = addAttachments(attachments, files);
    if (!next) {
      setError(uiText('upTo8Attachments8MiBEach'));
      return;
    }
    setError('');
    editAttachments(next);
  }

  const { beforeLayout } = interaction;
  const resizeSession = useCallback((update: () => void) => {
    if (scroller.current) beforeLayout?.(scroller.current, stick.current);
    update();
  }, [beforeLayout]);
  const [toolRequest, setToolRequest] = useState<{ action: ToolAction }>();
  const [terminalActive, setTerminalActive] = useState(false);
  const showTool = (action: ToolAction) => {
    if (toolsOpen && expanded && (action === 'tools' || (action === 'terminal' && terminalActive))) {
      hideTools();
      page.current?.focus({ preventScroll: true });
      return;
    }
    resizeSession(() => {
      setExpanded(true);
      setToolsOpen(true);
      setInspecting(undefined);
      setRestoredPanel(false);
      if (action !== 'tools') setToolRequest({ action });
    });
  };
  const hideTools = () => {
    openRequest.current++;
    resizeSession(() => setToolsOpen(false));
  };
  const [picture, setPicture] = useState<ChatImage>();
  const [artifact, setArtifact] = useState<SessionArtifact>();
  const [previewError, setPreviewError] = useState('');
  const { apiRef, fileRoot, loadFile, resolveFile, passive } = useSessionFile(api, task.id);
  const openRequest = useRef(0);
  useLayoutEffect(
    () => () => {
      openRequest.current++;
    },
    [interaction.filePanel],
  );
  const openArtifact = useCallback(async (
    value: SessionArtifact,
    onError: (message: string) => void = setPreviewError,
    source?: 'chat' | { current: () => boolean; skipped: () => void; opened: () => void },
  ) => {
    const auto = typeof source === 'object' ? source : undefined;
    setPreviewError('');
    const trigger = document.activeElement;
    const request = ++openRequest.current;
    const current = () => request === openRequest.current && (!auto || auto.current());
    try {
      if (value.path && !value.src && value.text === undefined && value.kind !== 'diff') {
        value = await resolveFile(value, !!auto);
      } else if (value.kind === 'file' && /\.md$/i.test(value.name)) value = { ...value, kind: 'markdown' };
      if (!current()) return;
      if (value.src?.startsWith('data:application/octet-stream;')) {
        if (auto) return auto.skipped();
        const link = document.createElement('a');
        link.href = value.src;
        link.download = value.name;
        link.click();
        return;
      }
      if (source === 'chat' && value.kind === 'file' && !value.location && /\.html?$/i.test(value.name)) {
        value = { ...value, kind: 'browser' };
      }
      if (source === 'chat' && value.kind === 'image' && value.src) {
        setPicture({ src: value.src, name: value.name, trigger });
        return;
      }
      // File previews update the tool tabs without transitioning the entire session.
      if ((!expanded || !toolsOpen) && scroller.current) beforeLayout?.(scroller.current, stick.current);
      auto?.opened();
      setRestoredPanel(!!auto);
      setArtifact({ ...value });
      setExpanded(true);
      setToolsOpen(true);
    } catch (e) {
      if (!current()) return;
      const message = workspaceError(e);
      if (auto && message.includes('checkout_absent')) return;
      if (!value.path || !missingFile(message)) onError(message);
      auto?.skipped();
    }
  }, [resolveFile, expanded, toolsOpen, beforeLayout]);
  const openFromChat = useCallback(
    (item: SessionArtifact, onError?: (message: string) => void) => openArtifact(item, onError, 'chat'),
    [openArtifact],
  );
  const fileExists = useMemo(() => batchFileChecks(async paths =>
    await passive() ? apiRef.current<string[]>('existingFiles', {id:task.id, paths}) : []
  ), [apiRef, task.id, passive]);
  const forwardFromEntry = useCallback(
    (entry: ChatEntry, selectionText?: string, trigger?: HTMLElement) => {
      if (!onForward) return;
      const excerpt = Boolean(selectionText?.trim());
      const body = excerpt
        ? selectionText!.trim()
        : entry.text.trim() || entry.references?.map((r) => r.text).join('\n\n') || '';
      if (!body) return;
      const attachments: DraftAttachment[] = excerpt
        ? []
        : (entry.attachments ?? []).flatMap(({ path, name }) => {
            const match = path.match(/[/\\]attachments[/\\]([a-f0-9]{64})[/\\][^/\\]+$/i);
            return match ? [{ id: match[1], name }] : [];
          });
      onForward({
        entryId: entry.id,
        reference: {
          source_task_id: task.id,
          source_topic_id: topic.id,
          source_host_id: hostId || undefined,
          source_event_id: entry.sourceEvent,
          source_title: task.title || topic.title,
          source_topic_title: topic.title,
          source_role: entry.kind === 'user' ? 'user' : 'assistant',
          excerpt,
          text: body,
        },
        attachments: attachments.length ? attachments : undefined,
        trigger,
      });
    },
    [onForward, task.id, task.title, topic.id, topic.title, hostId],
  );
  const contentProps = {
    externalLinks: interaction.externalLinks,
    holdToCopy: interaction.holdToCopy,
    readOnlyFiles: interaction.readOnlyFiles,
    open: openArtifact,
    loadFile,
    onForward: onForward ? forwardFromEntry : undefined,
    onOpenReference,
    forwardReceipt,
    onOpenForwardTarget,
  };
  const [controlAction, setPending] = useState<'run' | 'stop' | 'respond'>(),
    [error, setError] = useState('');
  const pending = delivery ? 'send' : controlAction;
  const [readError, setReadError] = useState('');
  const busy = !!pending;
  const [savingConfig, setSavingConfig] = useState<ConfigChange>();
  const [events, setEvents] = useState<SessionEvent[]>([]);
  const [requestRows, setRequestRows] = useState<RequestRow[]>([]);
  const requests = useMemo(() => requestRows.filter((row) => row.pending).map((row) => row.request), [requestRows]);
  function setRequests(incoming: SessionRequestData[]) {
    setRequestRows((previous) => {
      if (!incoming.length && !previous.some(row => row.pending)) return previous;
      const next = new Map(incoming.map((request) => [request.id, request]));
      const rows = previous.map((row) => {
        const request = next.get(row.request.id);
        next.delete(row.request.id);
        return row.receipt || !request ? { ...row, pending: false } : { request, pending: true };
      });
      return [...rows, ...Array.from(next.values(), (request) => ({ request, pending: true }))];
    });
  }
  const draftKey = scopedKey('cala.session.draft.' + 'host.' + (hostId ? hostId + '.' : '') + task.id);
  const refKey = draftReferencesKey(hostId, task.id);
  const [unconfirmed, setUnconfirmed] = useState(() => Boolean(localStorage.getItem(deliveryKey)));
  const draftRevision = useRef(0);
  function recordDelivery(pending?: PendingSend) {
    if (!samePairing()) return;
    if (pending) localStorage.setItem(deliveryKey, JSON.stringify(pending));
    else localStorage.removeItem(deliveryKey);
    setUnconfirmed(!!pending);
  }
  function editAttachments(files: DraftAttachment[]) {
    const pending = outstanding(localStorage.getItem(deliveryKey));
    if (pending && !pending.filesEdited) recordDelivery({ ...pending, filesEdited: true });
    setAttachments(files);
  }
  const [drafts, setDrafts] = useState<Record<string, string>>({});
  const draft = drafts[draftKey] ?? localStorage.getItem(draftKey) ?? '';
  function setDraft(value: string) {
    draftRevision.current++;
    setDrafts((old) => ({ ...old, [draftKey]: value }));
    try {
      const pending = outstanding(localStorage.getItem(deliveryKey));
      if (pending && !pending.edited) recordDelivery({ ...pending, edited: true });
      if (value) localStorage.setItem(draftKey, value);
      else localStorage.removeItem(draftKey);
    } catch {
      setError(uiText('draftSaveFailed'));
    }
  }
  useEffect(() => {
    if (!visible || snapshotOnly || delivery || !unconfirmed) return;
    const saved = localStorage.getItem(deliveryKey);
    if (!saved || outstanding(saved)) return;
    const id = saved.startsWith('{') ? JSON.parse(saved).id : saved;
    let active = true;
    void deliveryStatus(apiRef.current, id, hostId).then(status => {
      if (!active || !samePairing() || localStorage.getItem(deliveryKey) !== saved || !status || status >= 500) return;
      recordDelivery();
      if (status < 300 && saved === JSON.stringify({ id, draft, files: attachments.map(({ name, id }) => ({ name, id })) }) && (localStorage.getItem(draftKey) ?? '') === draft) {
        setDraft('');
        setAttachments(current => current === attachments ? [] : current);
        setError('');
      }
    });
    return () => { active = false; };
  }, [visible, snapshotOnly, delivery, unconfirmed, deliveryKey, hostId]);
  const [draftReferences, setDraftReferencesState] = useState<MessageReference[]>(() => readDraftReferences(refKey));
  useEffect(() => {
    setDraftReferencesState(readDraftReferences(refKey));
    const onRefs = (e: Event) => {
      const detail = (e as CustomEvent<{ key?: string }>).detail;
      if (!detail?.key || detail.key === refKey) setDraftReferencesState(readDraftReferences(refKey));
    };
    const onText = (e: Event) => {
      const detail = (e as CustomEvent<{ key?: string; value?: string }>).detail;
      if (detail?.key === draftKey && typeof detail.value === 'string') {
        setDrafts((old) => ({ ...old, [draftKey]: detail.value! }));
      }
    };
    window.addEventListener('cala:draft-references', onRefs);
    window.addEventListener('cala:draft-text', onText);
    return () => {
      window.removeEventListener('cala:draft-references', onRefs);
      window.removeEventListener('cala:draft-text', onText);
    };
  }, [refKey, draftKey]);
  function setDraftReferences(next: MessageReference[]) {
    setDraftReferencesState(next);
    writeDraftReferences(refKey, next);
  }
  const page = useRef<HTMLElement>(null),
    scroller = useRef<HTMLDivElement>(null),
    stick = useRef(true),
    composer = useRef<HTMLTextAreaElement>(null);
  const lastSendClick = useRef(-Infinity);
  const [hasEarlier, setHasEarlier] = useState(false);
  const detail = useRef<(id: number) => Promise<void>>(async () => {});
  const [hasLater, setHasLater] = useState(false);
  const latest = useRef<() => Promise<void>>(async () => {});
  const later = useRef<() => Promise<void>>(async () => {});
  const laterSentinel = useRef<HTMLDivElement>(null);
  const [laterError, setLaterError] = useState('');
  const earlier = useRef<() => Promise<void>>(async () => {});

  const loadEarlier = useCallback(() => {
    void earlier.current().catch((e) => setError(workspaceError(e)));
  }, []);
  useEffect(() => {
    if (visible && !snapshotOnly && hasEarlier && !hasLater && needsReplyStart(events)) loadEarlier();
  }, [visible, snapshotOnly, hasEarlier, hasLater, events, loadEarlier]);
  const positionKey = JSON.stringify([hostId, task.id]);
  const [position] = useState(() =>
    searchHit || attentionVisit || adoptionOrigin || task.unread_event ? undefined : interaction.initialPosition || readingPositions.get(positionKey),
  );
  const dimensions = useRef({ width: 0, height: 0 });
  useLayoutEffect(() => {
    const node = scroller.current;
    if (!node) return;
    const size = () => ({ width: node.clientWidth, height: node.clientHeight });
    dimensions.current = size();
    const observer = new ResizeObserver(() => {
      const next = size(),
        previous = dimensions.current;
      if (!next.width || !next.height || (previous.width === next.width && previous.height === next.height)) return;
      dimensions.current = next;
      // A growing composer must keep the latest response above the input, even on desktop.
      if (stick.current) node.scrollTop = node.scrollHeight;

      interaction.onResize?.(node, stick.current, next.width !== previous.width);
    });
    observer.observe(node);
    return () => observer.disconnect();
  }, [positionKey]);
  const restored = useRef(false);
  const [jumpAnchor, setJumpAnchor] = useState<string>();
  const jumpToTurn = useCallback((id: string) => {
    const node = scroller.current!;
    restored.current = true;
    stick.current = false;
    const selector = '[data-reading-id="' + CSS.escape(id) + '"] > .chat-user';
    let target = node.querySelector<HTMLElement>(selector);
    if (!target) {
      flushSync(() => setJumpAnchor(id));
      target = node.querySelector<HTMLElement>(selector)!;
    }
    node.scrollTop += target.getBoundingClientRect().top - node.getBoundingClientRect().top - 16;
    stick.current = node.scrollHeight - node.scrollTop - node.clientHeight <= 2 && !hasLater;
    if (!matchMedia('(prefers-reduced-motion: reduce)').matches) {
      target.animate([{ boxShadow: '0 0 0 2px var(--action-focus)' }, { boxShadow: '0 0 0 2px transparent' }], {
        duration: 650,
        easing: 'ease-out',
      });
    }
  }, [hasLater]);
  const historyStart = useRef<string>(undefined);
  useLayoutEffect(() => {
    const node = scroller.current;
    if (restored.current || !position || !node || !events.length) return;
    if (
      !position.bottom &&
      position.event &&
      position.id &&
      !node.querySelector('[data-reading-id="' + CSS.escape(position.id) + '"]')
    )
      return;
    stick.current = position.bottom;
    restorePosition(node, position);
    restored.current = true;
  }, [events, position]);
  useLayoutEffect(() => {
    const node = scroller.current;
    if (!node) return;
    return () => {
      // The last scroll can coincide with a composer resize. Persist the same
      // final anchor for returning immediately and for reopening the app.
      if (node.clientHeight && (restored.current || !position)) {
        const final = interaction.savePosition?.(node, stick.current) ?? capturePosition(node, stick.current);
        readingPositions.set(positionKey, final);
      }
    };
  }, [positionKey, position, readingPositions]);
  const inactive = task.race_state === 'inactive';
  const running = task && ['running', 'waiting_for_approval', 'needs_input'].includes(task.status);
  const activeAgent = task.session.agent;
  const commandRevision = useMemo(() => {
    const thread = task.session.native_session_id;
    if (!thread || activeAgent === 'codex') return;
    const update = events.findLast(({payload}) => payload?.params?.threadId === thread && (
      payload.params.event?.params?.update?.sessionUpdate === 'available_commands_update' ||
      payload.params.event?.slash_commands
    ));
    return thread + ':' + (update?.id ?? 0);
  }, [events, activeAgent, task.session.native_session_id]);
  const [panelOperation, setPanelOperation] = useState<string>();
  const last = !hasLater && !running ? events.findLast(e =>
    e.kind === 'session.compact' || e.kind === 'session.compact.turn' || e.kind === 'turn.started') : undefined;
  // The panel sees acceptance before the next transcript poll, especially on a quick retry.
  const inHistory = last?.kind === 'session.compact.turn' ||
    (last?.kind === 'session.compact' && last.payload.status === 'running');
  const compactId = !running && panelOperation && last?.payload.id !== panelOperation
    ? panelOperation : inHistory ? last.payload.id : undefined;
  const compacting = !!compactId;
  const waiting = !running && (compacting || queued.some(m => m.state !== 'paused'));
  // Context commands run between turns. Keep subsequent prompts behind them.
  const commandPending = (!attachments.length && !draftReferences.length && isContextCommand(draft)) ||
    queued.some(m => !m.attachments?.length && !m.references?.length && isContextCommand(m.prompt) && m.state !== 'paused');
  const action = waiting ? 'queue' : running ? (commandPending || sendMode === 'queue' || !canSteer ? 'queue' : 'steer') : 'reply';
  const hasMessage = !!draft.trim() || attachments.length > 0 || draftReferences.length > 0;
  const showStop = pending === 'stop' || ((running || compacting) && !hasMessage && pending !== 'send');
  const question = sideQuestion(draft);
  const actionLabel =
    question !== undefined
      ? uiText('sideChat')
      : showStop
        ? t('chatStop')
        : action === 'steer'
          ? uiText('steerAction')
          : action === 'queue'
            ? uiText('queue')
            : t('chatSend');
  useLayoutEffect(() => {
    if (!visible) return;
    page.current?.focus({ preventScroll: true });
  }, [visible]);
  useLayoutEffect(() => {
    const panel = page.current?.querySelector('.session-work-area');
    if (!panel || !adoptionOrigin || matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    const bounds = panel.getBoundingClientRect();
    const { top, right, bottom, left } = adoptionOrigin;
    const inset = [top - bounds.top, bounds.right - right, bounds.bottom - bottom, left - bounds.left]
      .map(distance => Math.max(0, distance) + 'px');
    const animation = panel.animate([
      { clipPath: 'inset(' + inset.join(' ') + ')' },
      { clipPath: 'inset(0)' },
    ], { duration: 220, easing: 'cubic-bezier(.2,.8,.2,1)' });
    return () => animation.cancel();
  }, [adoptionOrigin]);
  const syncSession = useRef<() => void>(null);
  const syncCompaction = useCallback((operation?: string) => {
    setPanelOperation(operation);
    syncSession.current?.();
  }, []);
  const [historyAnchor, setHistoryAnchor] = useState(searchHit?.event);
  useLayoutEffect(() => {
    if (!searchHit) return;
    restored.current = true;
    stick.current = false;
    setJumpAnchor(undefined);
  }, [searchHit]);
  useEffect(() => {
    // A fast next/previous can overtake an earlier page request.
    if (searchHit && jumped.current !== searchHit && !events.some(row => row.id === searchHit.event)) setHistoryAnchor(searchHit.event);
  }, [searchHit, events]);
  const activeTurn = useRef(false);
  activeTurn.current = task.status === 'running';
  useEffect(() => {
    if (!visible || !task || snapshotOnly) return;
    let cancelled = false,
      timer: ReturnType<typeof setTimeout>;
    const pairing = offlineScope();
    const requestsKey = 'requests.' + cacheTask;
    let gotRequests = false;
    let savedRequests: string | undefined;
    if (pairing)
      void readWorkspace<SessionRequestData[]>(requestsKey)
        .then((saved) => {
          if (gotRequests || cancelled) return;
          savedRequests = JSON.stringify(saved ?? []);
          if (saved) setRequests(saved);
        })
        .catch(() => {});
    let oldest = 0, newest = 0;
    let lastOutput = -Infinity;
    const history = sessionHistory(
      task.id,
      apiRef.current,
      (rows) => {
        const tail = rows.at(-1);
        if (tail && tail.id > newest) {
          if (newest && (tail.kind === 'session.cleared' ||
              (tail.kind === 'session.compact' && tail.payload.status === 'succeeded'))) contextCompacted();
          newest = tail.id;
          lastOutput = performance.now();
        }
        const node = scroller.current;
        const first = rows[0]?.id ?? 0;
        const prepend = first && first < oldest;
        oldest = first;
        if (prepend && node && !stick.current) {
          // The reader may have moved while the previous page was in flight.
          preserveReadingPosition(node, () => flushSync(() => setEvents(rows)));
        } else setEvents(rows);
      },
      () => !cancelled,
      setHasEarlier,
      historyAnchor ?? (position?.bottom ? undefined : position?.event),
      setHasLater,
      cacheTask,
      () => stick.current,
    );
    detail.current = history.detail;
    setHasLater(false);
    setLaterError('');
    latest.current = history.latest;
    later.current = history.later;
    earlier.current = history.earlier;
    setVerified(!interaction.validateReply);
    const hydrated = history.hydrate();
    function receiveRequests(items: SessionRequestData[]) {
      if (cancelled) return;
      gotRequests = true;
      setRequests(items);
      setVerified(true);
      if (!pairing) return;
      const cacheable = items.filter(
        r => r.interaction?.kind === 'question' && r.interaction.questions.every(q => !q.secret),
      );
      const key = JSON.stringify(cacheable);
      if (savedRequests === key) return;
      savedRequests = key;
      void saveWorkspace(requestsKey, cacheable, pairing).catch(() => { savedRequests = undefined; });
    }
    async function checkDelivery() {
      if (deliveries.has(deliveryKey) || !samePairing()) return;
      const pending = outstanding(localStorage.getItem(deliveryKey));
      if (!pending) return;
      const result = await reconcile(api, hostId, task.id, pending.key, pending.turn);
      if (!result || cancelled || !samePairing()) return;
      const current = outstanding(localStorage.getItem(deliveryKey));
      if (!current || current.key !== pending.key) return;
      if (result.error && (current.edited || current.filesEdited)) {
        queue.add({ task: task.id, topic: topic.id, hostId, prompt: current.prompt,
          attachments: current.attachments, error: result.error });
      }
      recordDelivery();
      setError(result.error);
      // Text and attachments can be edited independently while offline.
      if (!current.edited && (!result.error || current.filesEdited)) setDraft('');
      if (!current.filesEdited) setAttachments(result.error && !current.edited ? current.attachments : []);
    }
    let polling = false,
      again = false;
    async function poll() {
      if (cancelled || displayPaused()) return;
      // A write can finish while the previous cursor is still in flight.
      if (polling) {
        again = true;
        return;
      }
      clearTimeout(timer);
      polling = true;
      let failure = '';
      let received = false;
      try {
        await hydrated;
        await history.refresh((items) => {
          received = true;
          receiveRequests(items);
        });
        if (!cancelled) await checkDelivery();
        // Older hosts only expose approvals on their dedicated endpoint.
        if (!received && !cancelled)
          receiveRequests((await api<{ requests: SessionRequestData[] }>('requests', { id: task.id })).requests);
      } catch (error) {
        if (!cancelled && !received) setVerified(false);
        failure = workspaceError(error);
      }
      polling = false;
      if (cancelled) return;
      if (again) {
        again = false;
        void poll();
        return;
      }
      setReadError(failure);
      // Follow only a visible live turn closely. Back off during tool calls and idle sessions.
      const quiet = performance.now() - lastOutput;
      const delay = !activeTurn.current ? 1500 : quiet < 600 ? 120 : quiet < 2500 ? 300 : 600;
      timer = setTimeout(poll, failure ? 5000 : delay);
    }
    syncSession.current = poll;
    void poll();
    document.addEventListener('visibilitychange', poll);
    window.addEventListener('online', poll);
    return () => {
      cancelled = true;
      syncSession.current = null;
      clearTimeout(timer);
      document.removeEventListener('visibilitychange', poll);
      window.removeEventListener('online', poll);
    };
  }, [task?.id, hostId, visible, snapshotOnly, historyAnchor]);
  useEffect(() => {
    const node = laterSentinel.current;
    if (!node || !visible || snapshotOnly || laterError) return;
    return observeLaterMessages(scroller.current!, node, later.current, error => setLaterError(workspaceError(error)));
  }, [hasLater, visible, snapshotOnly, laterError]);
  // A batch can reveal several lines after the network update. Respect manual scrollback.
  useLayoutEffect(() => {
    const node = scroller.current;
    const content = node?.querySelector('.session-transcript');
    if (!node || !content || hasLater) return;
    const observer = new ResizeObserver(() => {
      if (stick.current && (!position || restored.current)) node.scrollTop = node.scrollHeight;
    });
    observer.observe(content);
    return () => observer.disconnect();
  }, [position, hasLater]);
  // Replacing the initial prompt with Core history can reset WebKit's scroll offset.
  // Restore the bottom before that layout change is read as a user scroll.
  useLayoutEffect(() => {
    const node = scroller.current;
    if (node && stick.current && !hasLater && (!position || restored.current)) node.scrollTop = node.scrollHeight;
  }, [events, requests, hasLater, position, appearance.chatFontSize, task.attention?.kind]);

  const canSend =
    !busy &&
    !savingConfig &&
    verified &&
    !unconfirmed &&
    !missingAttachments &&
    hasMessage &&
    (!running || canSteer !== undefined) &&
    task.status !== 'queued';
  function showSide() {
    setChildId(undefined);
    setInspecting(undefined);
    resizeSession(() => {
      setExpanded(true);
      setToolsOpen(!!sideBySide);
      if (sideBySide) requestSide(n => n + 1);
      else setSide('side');
    });
  }
  function startSide(prompt = '') {
    if (!canSend) return;
    if (attachments.length) {
      setError(uiText('sideAttachments'));
      return;
    }
    setError('');
    if (prompt && chat.pending) return showSide();
    setDraft('');
    showSide();
    if (prompt) void chat.ask(prompt, true);
  }
  function returnToMain(close = false) {
    resizeSession(() => {
      setSide(close ? 'closed' : 'main');
      if (interaction.focusOnSend) requestAnimationFrame(() => composer.current?.focus({ preventScroll: true }));
    });
  }
  function send() {
    if (!canSend) return;
    if (question !== undefined) {
      startSide(question);
      return;
    }

    setError('');

    if (interaction.focusOnSend) composer.current?.focus({ preventScroll: true });
    // Render the receipt immediately, but wait for Core's current turn before
    // deciding whether the next Enter should reply, steer or queue.
    const sent = deliver();
    const ready = sent
      .then(async (error) => {
        if (error === undefined && action !== 'queue' && samePairing()) await refresh();
      })
      .finally(() => deliveries.delete(deliveryKey));
    const current = { sent, ready };
    deliveries.set(deliveryKey, current);
    setDelivery(current);
  }
  useEffect(() => {
    if (!delivery) return;
    let active = true;
    delivery.sent.then((message) => {
      if (!active || !samePairing()) return;
      setUnconfirmed(Boolean(localStorage.getItem(deliveryKey)));
      if (message !== undefined) {
        setError(message);
        return;
      }
      setAttachments([]);
      stick.current = true;
      syncSession.current?.();
    });
    delivery.ready.then(() => {
      if (active) setDelivery(undefined);
    });
    return () => {
      active = false;
    };
  }, [delivery]);
  async function deliver() {
    const prompt = draft;
    const revision = draftRevision.current;
    const refs = draftReferences;
    try {
      const uploaded = await uploadAttachments(api, hostId || '', attachments);
      if (!samePairing()) return;
      const message = { id: task.id, topic: topic.id, prompt, attachments: uploaded, references: refs };
      const enqueue = () => queue.add({
        task: task.id,
        topic: topic.id,
        hostId,
        prompt,
        attachments: uploaded,
        references: refs.length ? refs : undefined,
      });
      if (action === 'queue') {
        enqueue();
      } else {
        const session = action === 'steer'
          ? (await api<Pick<SessionTask, 'session'>>('getTask', { id: task.id, metrics: true })).session
          : undefined;
        if (!samePairing()) return;
        async function write(op: 'reply' | 'steer', expected_turn_id?: string) {
          const key = newId();
          try {
            recordDelivery({ key, prompt, attachments: uploaded, turn: expected_turn_id, edited: revision !== draftRevision.current });
          } catch {
            throw Error(uiText('draftSaveFailed'));
          }
          const result = await api<{id?: string; status?: string; turnId?: string}>(op, {
            ...message, expected_turn_id, expected_idle: true, idempotencyKey: key,
          });
          if (!accepted(result, task.id, expected_turn_id)) throw Error(uiText('deliveryUnknown'));
        }
        await sendTurn(session?.active_turn_id, {
          scheduled: !!session?.active_schedule,
          steer: expected_turn_id => write('steer', expected_turn_id),
          reply: () => write('reply'),
          enqueue,
          samePairing,
          workspaceError,
        });
      }
      if (!samePairing()) return;
      recordDelivery();
      if (revision === draftRevision.current && (localStorage.getItem(draftKey) ?? '') === draft) setDraft('');
      if (refs.length) setDraftReferences([]);
      offlineDrafts()?.removeItem(attachmentKey);
      draftFiles.delete(deliveryKey);
    } catch (e) {
      const message = workspaceError(e);
      if (/^HTTP 4/.test(message)) recordDelivery();
      if (message.startsWith('HTTP 409') && samePairing()) await refresh();
      return prompt.trim() === '/compact' ? compactError(message) : message;
    }
  }
  async function control(action: 'run' | 'stop') {
    setPending(action);
    setError('');
    try {
      await api(action, { id: task.id, compactId });
      syncSession.current?.();
      await refresh();
    } catch (e) {
      setError(workspaceError(e));
    } finally {
      setPending(undefined);
    }
  }
  const responseFocus = useRef('');
  async function answerMessage(request: SessionRequestData, response: SessionReply) {
    if (!asyncQuestion?.question || busy) return;
    const prompt = responseReceipt(request.interaction, response).text;
    setPending('respond');
    setError('');
    try {
      await api('steer', {
        id: task.id, topic: topic.id, prompt, attachments: [],
        expected_turn_id: asyncQuestion.question.turn,
      });
      if (!samePairing()) return;
      offlineDrafts()?.removeItem(scopedKey('answer.' + request.id));
      syncSession.current?.();
      await refresh();
    } catch (e) {
      setError(workspaceError(e));
    } finally {
      setPending(undefined);
    }
  }
  async function respond(request: SessionRequestData, response: SessionReply) {
    setPending('respond');
    setError('');
    try {
      const updated = await interaction.validateReply?.(request);
      if (updated) {
        setRequests(updated);
        await refresh();
        return;
      }
      if (!samePairing()) return;
      await api('respond', { id: task.id, request: request.id, response });
      if (!samePairing()) return;
      offlineDrafts()?.removeItem(scopedKey('answer.' + request.id));
      const privateAnswer =
        request.interaction.kind === 'question' && request.interaction.questions.some((q) => q.secret);
      const receipt: ChatEntry = {
        kind: 'receipt',
        id: 'receipt-' + request.id,
        ...responseReceipt(request.interaction, privateAnswer ? null : response),
      };
      const active = document.activeElement?.closest('.session-request');
      if (active?.getAttribute('data-request-id') === request.id || document.activeElement === document.body)
        responseFocus.current = request.id;
      setRequestRows((rows) =>
        rows.map((row) => (row.request.id === request.id ? { request, pending: false, receipt } : row)),
      );
      syncSession.current?.();
      await refresh();
    } catch (e) {
      setError(workspaceError(e));
      try {
        const current = await api<{ requests: SessionRequestData[] }>('requests', { id: task.id });
        setRequests(current.requests);
        await refresh();
      } catch (refreshError) {
        setError(workspaceError(refreshError));
      }
    } finally {
      setPending(undefined);
    }
  }
  useLayoutEffect(() => {
    if (!responseFocus.current) return;
    const next =
      page.current?.querySelector<HTMLElement>('.session-request') ??
      page.current?.querySelector<HTMLElement>(
        '[data-request-id="' + CSS.escape(responseFocus.current) + '"] .session-receipt',
      );
    next?.focus({ preventScroll: true });
    responseFocus.current = '';
  }, [requestRows]);
  const review = !inactive && task.status === 'completed' && task.attention?.id &&
    (task.attention.kind === 'reply' || task.attention.kind === 'unknown') ? task.attention : undefined;
  const change = !snapshotOnly && verified && replyChange(task);
  const [changingReview, setChangingReview] = useState(false);
  async function toggleReview() {
    if (!change || changingReview) return;
    setChangingReview(true);
    setError('');
    try {
      await api('replyReview', { id: task.id, ...change });
      await refresh();
    } catch (e) {
      setError(workspaceError(e));
    } finally {
      setChangingReview(false);
    }
  }
  const focusedVisit = useRef(0);
  useEffect(() => {
    if (!attentionVisit || focusedVisit.current === attentionVisit) return;
    const requested = attentionRequest
      ? page.current?.querySelector<HTMLElement>(
          '[data-request-id="' +
            CSS.escape(attentionRequest) +
            '"],[data-reading-id="receipt-' +
            CSS.escape(attentionRequest) +
            '"]',
        )
      : page.current?.querySelector<HTMLElement>(review ? '.session-reply-review' : '.chat-approval');
    const issue = ['failed', 'interrupted'].includes(task.status);
    const activity = issue
      ? Array.from(page.current?.querySelectorAll<HTMLDetailsElement>('.chat-activity[data-failed]') || []).at(-1)
      : undefined;
    const target =
      requested?.querySelector<HTMLElement>('.session-receipt') ||
      requested ||
      activity?.querySelector<HTMLElement>('summary') ||
      (issue ? page.current?.querySelector<HTMLElement>('.chat-run') : undefined);
    if (!target) return;
    focusedVisit.current = attentionVisit;
    stick.current = false;
    target.scrollIntoView({ block: 'center' });

    (interaction.focusRequest?.(target) || target).focus({ preventScroll: true });
  }, [attentionVisit, attentionRequest, requestRows, events, task.status, review]);
  // Only acknowledge the exact completion loaded into the foreground transcript.
  useEffect(() => {
    const node = scroller.current;
    const event = task.unread_event;
    if (!visible || !verified || snapshotOnly || !node || hasLater || !event ||
        !events.some(row => row.id === event && row.kind === 'completed')) return;
    let sent = false;
    function check() {
      if (sent || !document.hasFocus() || !node?.clientHeight ||
          node.scrollHeight - node.scrollTop - node.clientHeight > 3) return;
      sent = true;
      void api('markRead', { events: { [task.id]: event } }).then(() => refresh()).catch(() => { sent = false });
    }
    const frame = requestAnimationFrame(check);
    window.addEventListener('focus', check);
    node.addEventListener('scroll', check);
    return () => {
      cancelAnimationFrame(frame);
      window.removeEventListener('focus', check);
      node.removeEventListener('scroll', check);
    };
  }, [visible, verified, snapshotOnly, hasLater, task.id, task.unread_event, events, api, refresh]);
  const predictionTurn = useMemo(() => {
    if (
      !visible ||
      hasLater ||
      activeAgent !== 'codex' ||
      task.status !== 'completed' ||
      task.race_state ||
      task.orchestration_id
    )
      return;
    for (let i = events.length - 1; i >= 0; i--) {
      const event = events[i];
      if (event.kind === 'completed') return event.payload.turn?.id as string | undefined;
      if (['turn.started', 'session.ready', 'session.compact', 'session.cleared'].includes(event.kind)) return;
    }
  }, [visible, hasLater, activeAgent, task.status, task.race_state, task.orchestration_id, events]);
  const entries = useMemo(
    () => {
      const rows = transcript(events, { ...task, prompt }, hasEarlier);
      const first = rows[0];
      // The desktop comparison header already shows a short, shared opening message.
      if (!hasEarlier && (!searchHit || first?.sourceEvent !== searchHit.event) && first?.kind === 'user' && !first.attachments?.length &&
          first.text === interaction.sharedPrompt) return rows.slice(1);
      return rows;
    },
    [events, task.id, task.status, prompt, hasEarlier, appearance.locale, interaction.sharedPrompt, searchHit],
  );
  const searchEntry = searchHit && entries.find(row =>
    row.sourceEvent === searchHit.event || row.completionEvent === searchHit.event);
  const jumped = useRef<SessionProps['searchHit']>(undefined);
  useLayoutEffect(() => {
    const node = scroller.current;
    if (!visible || !node || !searchHit || !searchEntry) return;
    const body = node.querySelector<HTMLElement>(
      '[data-reading-id="' + CSS.escape(searchEntry.id) + '"] > .chat-message > .markdown-content',
    );
    if (!body) return;
    const ranges = searchHit.query ? renderedMatches(body, searchHit.query, '.message-code-bar') : [];
    // Wrap from the end so earlier offsets in the same text node stay valid.
    const marks = ranges.reverse().map(range => {
      const mark = document.createElement('mark');
      mark.className = 'goto-match';
      range.surroundContents(mark);
      return mark;
    });
    const current = marks.at(-1 - (searchHit.occurrence ?? 0)) ?? marks.at(-1);
    if (searchHit.occurrence != null) current?.classList.add('session-find-current');
    if (jumped.current !== searchHit) {
      jumped.current = searchHit;
      stick.current = false;
      const box = (current ?? body).getBoundingClientRect();
      node.scrollTop += box.top - node.getBoundingClientRect().top - node.clientHeight / 3;
    }
    return () => {
      for (const mark of marks) mark.replaceWith(...mark.childNodes);
      body.normalize();
    };
  }, [visible, searchHit, searchEntry]);
  const revision = useMemo(() => workspaceRevision(entries), [entries]);
  // Keep replies already displayed in place next to their requests. Composer
  // edits must not regroup or render any of the transcript or turn rail.
  const working = task.status === 'running' && verified && !snapshotOnly;
  const asyncQuestion = working && !hasLater ? entries.findLast((entry) => entry.question) : undefined;
  const { receipts, messages: transcriptRows } = useMemo(() => {
    const live = new Set(requestRows.filter((row) => !row.pending).map((row) => 'receipt-' + row.request.id));
    const receipts = new Map<string, ChatEntry>();
    if (!live.size && !asyncQuestion) return { receipts, messages: entries };
    const messages = entries.filter((entry) => {
      if (entry === asyncQuestion) return false;
      if (!live.has(entry.id)) return true;
      receipts.set(entry.id, entry);
      return false;
    });
    return { receipts, messages };
  }, [requestRows, entries, asyncQuestion]);
  const inspectedGroup = expanded && !toolsOpen && side === 'closed' && !child && inspecting
    ? entries.find((row) => row.id === inspecting.entryId && row.kind === 'subagents')?.subagents
    : undefined;
  const inspected = inspectedGroup?.find((row) => row.id === inspecting!.agentId);
  const parallel = !!child || !!inspected;
  const loadEventDetails = useCallback((ids: number[]) => {
    for (const id of ids) {
      const row = events.find((e) => e.id === id);
      if (row?.cacheDetail) void detail.current(row.id).catch((err) => setError(workspaceError(err)));
    }
  }, [events]);
  const displayStatus = boardTaskStatus(task);
  const status = displayStatus === 'completed'
      ? uiText(task.status === 'failed' ? 'taskFailed' : task.status === 'interrupted' ? 'interrupted' : 'sessionCompleted')
      : review?.kind === 'unknown'
        ? t('pendingVerification')
        : t(
            ['needs_input', 'waiting_for_approval', 'failed', 'interrupted'].includes(displayStatus)
              ? 'boardNeedsYou'
              : task.status === 'queued'
                ? 'chatReady'
                : 'boardWorking',
          );
  const sessionMeta = (
    <div className="session-meta">
      <span className="session-status" data-status={displayStatus} data-working={working || undefined} title={status}>
        <span>{status}</span>
      </span>
      {!task.race_state && <GitStatus git={topic.git} details />}
    </div>
  );
  const runLabel =
    task.status === 'queued'
      ? t('spaceRun')
      : !inactive && task.status === 'failed' && !task.session.native_session_id && !events.some(row => row.kind === 'session.cleared')
        ? uiText('retry')
        : undefined;

  const [selectionForward, setSelectionForward] = useState<{
    entry: ChatEntry;
    text: string;
    x: number;
    y: number;
  } | null>(null);
  useEffect(() => {
    if (interaction.holdToCopy || !onForward || !visible) {
      setSelectionForward(null);
      return;
    }
    const read = () => {
      const sel = window.getSelection();
      if (!sel || sel.isCollapsed || !sel.rangeCount) {
        setSelectionForward(null);
        return;
      }
      const text = sel.toString().trim();
      if (!text) {
        setSelectionForward(null);
        return;
      }
      const range = sel.getRangeAt(0);
      const container = range.commonAncestorContainer;
      const el = container instanceof Element ? container : container.parentElement;
      const article = el?.closest<HTMLElement>('.chat-message[data-chat-entry-id]');
      const host = scroller.current;
      if (!article || !host || !host.contains(article)) {
        setSelectionForward(null);
        return;
      }
      const id = article.dataset.chatEntryId;
      const entry = transcriptRows.find((row) => row.id === id);
      if (!entry) {
        setSelectionForward(null);
        return;
      }
      const rect = range.getBoundingClientRect();
      if (!rect.width && !rect.height) {
        setSelectionForward(null);
        return;
      }
      setSelectionForward({
        entry,
        text,
        x: Math.min(window.innerWidth - 130, Math.max(16, rect.left + rect.width / 2)),
        y: Math.max(56, rect.top - 38),
      });
    };
    const clear = () => setSelectionForward(null);
    document.addEventListener('selectionchange', read);
    window.addEventListener('resize', clear);
    return () => {
      document.removeEventListener('selectionchange', read);
      window.removeEventListener('resize', clear);
    };
  }, [interaction.holdToCopy, onForward, visible, transcriptRows]);

  function messages(separateStop = false) {
    return (
      <div className="session-reading">
        <div
          ref={scroller}
          tabIndex={-1}
          className="session-scroll"
          onTouchMove={() => {
            restored.current = true;
          }}
          onWheel={() => {
            restored.current = true;
          }}
          onScroll={(e) => {
            if (selectionForward) setSelectionForward(null);
            const el = e.currentTarget;
            if (el.clientWidth !== dimensions.current.width || el.clientHeight !== dimensions.current.height)
              return;
            stick.current = el.scrollHeight - el.scrollTop - el.clientHeight <= 2 && !hasLater;
            historyStart.current = stick.current
              ? undefined
              : el.querySelector<HTMLElement>('.session-entry-anchor')?.dataset.readingId;
            if (!position || restored.current) interaction.savePosition?.(el, stick.current);
          }}
        >
          <div
            className="session-transcript"
            onClickCapture={(e) => {
              const target = e.target as HTMLElement;
              if (!target.closest('summary,button')) return;
              const step = target.closest<HTMLDetailsElement>('details[data-event-entry]');
              const duration = target.closest('.chat-duration');
              const nativeToggle = target.closest('.native-agents-header, .native-agent-row');
              if (duration || step || nativeToggle) {
                // Pause bottom-follow before a refresh can race the disclosure's layout.
                const node = scroller.current!;
                stick.current = false;
                if (nativeToggle) return;
                if (step?.open || duration?.getAttribute('aria-expanded') === 'true') {
                  requestAnimationFrame(() => {
                    stick.current = node.scrollHeight - node.scrollTop - node.clientHeight <= 2 && !hasLater;
                  });
                  return;
                }
                if (duration) return;
              }
              const id =
                step?.dataset.eventEntry ?? target.closest<HTMLElement>('[data-reading-id]')?.dataset.readingId;
              if (!id) return;
              const groupIds = new Set([id]);
              if (!step)
                target
                  .closest('.activity-group')
                  ?.querySelectorAll<HTMLElement>('[data-event-entry]')
                  .forEach((n) => groupIds.add(n.dataset.eventEntry!));
              const source = Number(step?.dataset.sourceEvent);
              for (const row of events)
                if (
                  row.cacheDetail &&
                  (row.id === source || transcript([row], task).some((entry) => groupIds.has(entry.id)))
                )
                  void detail.current(row.id).catch((err) => setError(workspaceError(err)));
            }}
          >
            {related&&task.fork_from&&!hasEarlier&&<ForkHistory key={task.id} {...{api,task,related}}
              content={{...contentProps,open:openFromChat}}/>}
            <SessionTranscript
              anchor={jumpAnchor ?? searchEntry?.id ?? position?.id}
              earlierBefore={hasEarlier && visible && !snapshotOnly ? events[0]?.id : undefined}
              loadEarlier={loadEarlier}
              firstRenderedGroup={historyStart.current}
              working={!hasLater && working}
              fileExists={fileExists}
              entries={transcriptRows}
              forkTurn={related?.onAdd && verified && !snapshotOnly && !inactive ? (event, text) => {
                const preview = answerPreview(text).replace(/\s+/g, ' ').trim().slice(0, 120);
                related.onAdd?.({ ...task, id: workspaceKey(hostId, task.id), turn: { event, preview } });
              } : undefined}
              renderChildren={related && ((ids) => <ChildSessions ids={ids} tasks={related.tasks} selected={child?.id}
                openTask={id=>{
                  if(!sideBySide||!expanded||side!=='closed'||(page.current?.clientWidth??0)<720)return related.openTask(id);
                  resizeSession(()=>{setToolsOpen(false);setInspecting(undefined);setChildId(id)});
                }}/>)}
              subagents={{
                sheet: interaction.subagentSheet,
                sideBySide: Boolean(sideBySide && expanded && side === 'closed'),
                selected: inspected && inspecting ? { entryId: inspecting.entryId, agentId: inspected.id } : undefined,
                onInspect: sideBySide ? (entryId, agentId, order) => {
                  resizeSession(() => {
                    setToolsOpen(false);
                    setChildId(undefined);
                    setExpanded(true);
                    setInspecting({ entryId, agentId, order });
                  });
                } : undefined,
                onLoadDetail: loadEventDetails,
              }}
              retryImage={!running&&!busy&&verified&&!snapshotOnly&&!inactive&&task.status!=='queued'?async()=>{
                await api('reply',{id:task.id,topic:topic.id,prompt:uiText('retryImagePrompt'),expected_idle:true});
                await refresh();
              }:undefined}
              agent={activeAgent}
              {...contentProps}
              open={openFromChat}
            />
            {!hasLater && review && (
              <div className="session-reply-review" tabIndex={-1} data-dismissed={review.dismissed || undefined}>
                <MessageSquare size={15} aria-hidden="true" />
                <span role="status">
                  {review.dismissed ? t('noReplyNeeded') : review.manual ? uiText('replyLater') : review.title || t('pendingVerification')}
                </span>
                <button
                  type="button"
                  disabled={changingReview || !verified || snapshotOnly}
                  aria-busy={changingReview}
                  onClick={() => void toggleReview()}
                >
                  {changingReview && <LoaderCircle size={14} className="spin" />}
                  {review.dismissed ? t('undoMove') : t('noReplyNeeded')}
                </button>
              </div>
            )}
            {hasLater && visible && !snapshotOnly && (laterError ? (
              <button type="button" onClick={() => setLaterError('')}>
                {laterError} · {uiText('retry')}
              </button>
            ) : (
              <div ref={laterSentinel} role="status" aria-label={uiText('loading')} style={{ alignSelf: 'center' }}>
                <LoaderCircle className="spin" size={16} />
              </div>
            ))}
            {snapshotOnly && (
              <p role="status" className="session-error">
                {uiText('connectSessionHost')}
              </p>
            )}
            {!snapshotOnly && runLabel && (
              <button
                className="chat-run"
                disabled={busy || !verified}
                aria-busy={pending === 'run'}
                onClick={() => void control('run')}
              >
                <span>{runLabel}</span>
                {pending === 'run' && <LoaderCircle className="spin" size={16} />}
              </button>
            )}
            {cachedAttention && !verified && !requests.length && (
              <div className="chat-approval" role="status">
                {cachedAttention}
              </div>
            )}
            {asyncQuestion?.question && (
              <SessionRequest
                key={asyncQuestion.id}
                request={{ id: asyncQuestion.id, interaction: asyncQuestion.question.interaction }}
                respond={answerMessage}
                busy={busy}
                separateStop={false}
              />
            )}
            <div className="session-requests">
              {requestRows.map((row) => {
                const { request } = row;
                if (row.pending)
                  return (
                    <SessionRequest
                      key={request.id + JSON.stringify(request.interaction)}
                      {...{ request, respond, busy }}
                      separateStop={separateStop}
                      verified={verified}
                    />
                  );
                const id = 'receipt-' + request.id;
                const receipt = receipts.get(id) ||
                  row.receipt || { id, kind: 'receipt', text: '', status: 'unavailable' };
                return (
                  <div key={request.id} data-reading-id={id} data-request-id={request.id}>
                    <SessionReceipt entry={receipt} live />
                  </div>
                );
              })}
            </div>
          </div>
        </div>
        <LatestButton scroller={scroller} entries={entries} working={working} hasLater={hasLater}
          jump={async () => {
            if (hasLater) await latest.current();
            const node = scroller.current;
            if (!node) return;
            restored.current = stick.current = true;
            historyStart.current = undefined;
            setJumpAnchor(undefined);
            node.scrollTop = node.scrollHeight;
            interaction.savePosition?.(node, true);
          }} />
        <TurnNavigator entries={entries} scroller={scroller} jump={jumpToTurn} />
        {selectionForward && (
          <button
            type="button"
            className="selection-forward-pill"
            style={{ left: selectionForward.x, top: selectionForward.y }}
            onPointerDown={(e) => e.preventDefault()}
            onClick={(e) => {
              const { entry, text } = selectionForward;
              window.getSelection()?.removeAllRanges();
              setSelectionForward(null);
              forwardFromEntry(entry, text, e.currentTarget);
            }}
          >
            <Forward size={13} aria-hidden="true" />
            <span>{uiText('forwardSelection')}</span>
          </button>
        )}
      </div>
    );
  }
  function compose({
    rows,
    tabHint,
    emptyMeter,
    contextSheet,
  }: {
    rows?: number;
    tabHint?: string;
    contextSheet?: boolean;
    emptyMeter?: React.ComponentProps<typeof ContextWindow>['emptyMeter'];
  } = {}) {
    return (
      !snapshotOnly &&
      !inactive && (
        <div className="session-compose-wrap">
          {verified && raceAction?.(raceFeedback)}
          {unconfirmed && !busy && (
            <div role="status" className="session-queue">
              {uiText('previousDeliveryIsUnconfirmed')}
              <button
                type="button"
                disabled={!verified}
                onClick={(event) => {
                  recordDelivery();
                  setError('');
                  if (interaction.focusOnSend || event.detail === 0)
                    composer.current?.focus({ preventScroll: true });
                }}
              >
                {uiText('iCheckedTheConversation')}
              </button>
            </div>
          )}
          {queued.length > 0 && (
            <div className="session-queue" aria-label={uiText('queue')}>
              {queued.map((m) => (
                <div key={m.id}>
                  <ListPlus size={14} />
                  <span>
                    {m.prompt.trim() || m.references?.[0]?.text || m.attachments?.map(file => file.name).join(', ')}
                    {m.state === 'sending' && <small role="status">{uiText('sending')}</small>}
                    {m.error && <small role="alert">{m.error}</small>}
                  </span>
                  <button
                    type="button"
                    disabled={
                      m.state === 'sending' ||
                      busy ||
                      attachments.length + (m.attachments?.length || 0) > 8 ||
                      draftReferences.length + (m.references?.length || 0) > MAX_REFERENCES
                    }
                    aria-label={uiText('restoreQueuedMessage')}
                    onClick={() => {
                      setDraft([draft, m.prompt].filter(Boolean).join('\n'));
                      editAttachments([...attachments, ...(m.attachments || [])]);
                      if (m.references?.length) setDraftReferences([...draftReferences, ...m.references]);
                      queue.remove(m.id);
                    }}
                  >
                    <CornerUpRight size={14} />
                  </button>
                </div>
              ))}
            </div>
          )}
          {(error || readError || previewError) && (
            <p className="session-error" role="alert">
              {error || readError || previewError}
              {!error && readError && <button type="button" onClick={() => syncSession.current?.()}>{uiText('retry')}</button>}
            </p>
          )}
          <form
            className="session-compose"
            onSubmit={(e) => {
              e.preventDefault();
              void send();
            }}
          >
            <input
              ref={attachmentInput}
              type="file"
              multiple
              hidden
              onChange={(e) => {
                attach(e.currentTarget.files);
                e.currentTarget.value = '';
              }}
            />
            <DraftReferences
              references={draftReferences}
              disabled={busy}
              onRemove={(index) => setDraftReferences(draftReferences.filter((_, n) => n !== index))}
            />
            {attachments.length > 0 && (
              <div ref={tray} className="session-attachments">
                {attachments.map((item, i) => (
                  <div className="session-attachment" key={i}>
                    {item.file?.type.startsWith('image/') ? (
                      <span className="attachment-thumbnail">
                        <AttachmentThumbnail file={item.file} />
                      </span>
                    ) : (
                      <FileText size={14} />
                    )}
                    <AttachmentName
                      name={item.name}
                      files={attachments}
                      notice={needsFile(item) ? uiText('selectAgain') : ''}
                    />
                    <button
                      type="button"
                      disabled={busy}
                      aria-label={uiText('removePrefix') + item.name}
                      onClick={(e) => {
                        if (i === attachments.length - 1) focusBesideAttachment(e.currentTarget);
                        if (error === uiText('upTo8Attachments8MiBEach')) setError('');
                        editAttachments(attachments.filter((_, n) => n !== i));
                      }}
                    >
                      <X size={13} />
                    </button>
                  </div>
                ))}
              </div>
            )}
            <ComposerInput
              recall={async () => {
                const last = !hasLater && entries.findLast(row => row.kind === 'user');
                if (last) return last.text;
                try {
                  const page = await api<{events: SessionEvent[]}>('events', {task_id: task.id, latest_prompt: true});
                  return transcript(page.events, { ...task, prompt }).findLast(row => row.kind === 'user')?.text;
                } catch (error) {
                  setError(workspaceError(error));
                }
              }}
              openSide={() => startSide()}
              multiline={interaction.multiline}
              key={draftKey + ':' + activeAgent}
              composer={composer}
              api={api}
              agent={activeAgent}
              taskId={task.id}
              draft={draft}
              setDraft={setDraft}
              send={() => void send()}
              rows={rows}
              tabHint={tabHint}
              disabled={task.status === 'queued'}
              label={t('chatMessage')}
              placeholder={draftReferences.length ? uiText('composeOrForwardQuote') : undefined}
              paste={(event) => {
                if (!busy) pasteImages(event, attach);
              }}
              turn={predictionTurn}
              commandRevision={commandRevision}
            />
            <div className="session-compose-actions">
              <button
                type="button"
                className="session-attach"
                disabled={busy || (!missingAttachments && attachments.length >= 8)}
                aria-label={uiText('attachFiles')}
                title={uiText('attachFiles')}
                onClick={() => attachmentInput.current?.click()}
              >
                <Plus size={22} />
              </button>
              {!compact && <>
                <SessionConfiguration
                  id={task.id}
                  api={api}
                  options={agentOptions}
                  autoSwitch={task.session.auto_switch}
                  visible={visible}
                  sending={pending === 'send'}
                  saving={savingConfig}
                  setSaving={setSavingConfig}
                />
                <ContextWindow
                  emptyMeter={emptyMeter}
                  sheet={contextSheet}
                  key={task.id}
                  usage={contextUsage}
                  id={task.id}
                  api={api}
                  onCompacted={contextCompacted}
                  onOperation={syncCompaction}
                />
              </>}
              <div className="session-send-actions">
                <VoiceInput
                  compact
                  onSetup={openVoiceSettings}
                  deviceId={localStorage.getItem('cala.voice.microphone') || ''}
                  key={task.id}
                  disabled={busy || task.status === 'queued'}
                  onText={(text) => setDraft([draft, text].filter(Boolean).join(' '))}
                />
                <button
                  type={showStop ? 'button' : 'submit'}
                  className={showStop ? 'chat-stop' : 'chat-send'}
                  disabled={showStop ? busy || !verified : !canSend}
                  aria-busy={pending === 'stop' || pending === 'send'}
                  aria-label={pending === 'send' ? uiText('sending') : actionLabel}
                  title={actionLabel}
                  onClick={(e) => {
                    if (!showStop) {
                      lastSendClick.current = e.timeStamp;
                      return;
                    }
                    // WebKit reports both taps as single clicks when Queue flips to Stop.
                    if (e.detail === 0 || (e.detail === 1 && e.timeStamp - lastSendClick.current >= 300))
                      void control('stop');
                  }}
                  onPointerDown={(e) => {
                    // A trackpad can also blur the editor and dismiss the
                    // iOS keyboard inset while the send target is still busy.
                    if (e.button === 0 && document.activeElement === composer.current) e.preventDefault();
                  }}
                >
                  <ArrowUp size={20} />
                  <Square size={13} fill="currentColor" />
                  {(pending === 'stop' || pending === 'send') && <LoaderCircle size={18} className="spin" />}
                </button>
              </div>
            </div>
          </form>
        </div>
      )
    );
  }
  const onToolTabsRef = useRef(interaction.onToolTabs);
  onToolTabsRef.current = interaction.onToolTabs;
  const openLocalFileRef = useRef<(() => void) | null>(null);
  const handleToolTabs = useCallback((hasTabs: boolean) => {
    setHasToolTabs(hasTabs);
    onToolTabsRef.current?.(hasTabs);
  }, []);
  function tools(afterAnnotate: () => void) {
    return (
      <SessionTools
        restoredPanel={restoredPanel}
        localFiles={!hostId && !deviceToken()}
        filePanel={interaction.filePanel}
        resolveFile={resolveFile}
        rootCache={fileRoot}
        renderTerminal={interaction.renderTerminal}
        sideRequest={sideRequest}
        renderSide={sideBySide ? active => (
          <SideChat chat={chat} agent={activeAgent} visible={active} inTool {...contentProps} />
        ) : undefined}
        toolRequest={toolRequest}
        onTerminalActive={setTerminalActive}
        onHasTabsChange={handleToolTabs}
        onCollapseEmpty={() => {
          interaction.onExplorerClose?.();
          hideTools();
        }}
        openFileRef={openLocalFileRef}
        onFilePicked={() => {
          resizeSession(() => {
            setExpanded(true);
            setToolsOpen(true);
            setInspecting(undefined);
            setRestoredPanel(false);
          });
        }}
        api={api}
        taskId={task.id}
        artifact={artifact}
        contentProps={contentProps}
        appearance={appearance}
        onEmpty={() =>
          resizeSession(() => {
            if (!interaction.keepExplorerOnEmpty) setToolsOpen(false);
            requestAnimationFrame(() => scroller.current?.focus({ preventScroll: true }));
          })
        }
        visible={visible && expanded && toolsOpen}
        changeVersion={task.status + ':' + revision.edit}
        commandVersion={revision.command} editVersion={revision.edit}
        onAnnotate={
          inactive
            ? undefined
            : (feedback) => {
                setDraft([draft, feedback].filter(Boolean).join('\n\n'));
                afterAnnotate();
              }
        }
      />
    );
  }

  function raceFeedback(text:string){
    setDraft([draft,text].filter(Boolean).join('\n\n'));
    requestAnimationFrame(()=>composer.current?.focus());
  }
  const metadata = (
    <>
      {!snapshotOnly && sources}
      {related&&task.orchestration_id&&<SessionDelegations current={task} {...related}/>}
    </>
  );
  const image = visible && picture && <SessionImageDialog image={picture} closed={() => setPicture(undefined)} />;
  return {
    raceFeedback,
    reminderLabel: uiText(replyAction(task, !!change && !!change.dismissed)),
    needsReply: !!change && !!change.dismissed,
    toggleReview: change ? toggleReview : undefined,
    changingReview,
    page,
    visible,
    appearance,
    scroller,
    composer,
    expanded,
    setExpanded,
    resizeSession,
    toolsOpen,
    setToolsOpen,
    hasToolTabs,
    setRestoredPanel,
    hideTools,
    openLocalFile: () => openLocalFileRef.current?.(),
    openArtifact,
    showTool,
    taskName,
    heading,
    sessionMeta,
    inactive,
    side,
    setSide,
    switches,
    showingSide,
    parallel,
    showSide,
    returnToMain,
    closeChild: child ? ()=>resizeSession(()=>setChildId(undefined)) : inspected ? ()=>resizeSession(()=>setInspecting(undefined)) : undefined,
    sideChat: child && related ? (
      <ChildPane key={child.id} visible={visible} task={{...child,id:workspaceRef(child.id).id,topic_id:topic.id}}
        appearance={appearance} topic={topic} project={project} api={api} hostId={hostId}
        refresh={refresh} readingPositions={readingPositions} openVoiceSettings={openVoiceSettings}
        related={related} close={()=>resizeSession(()=>setChildId(undefined))} />
    ) : inspected && inspectedGroup ? (
      <NativeAgentInspector
        rows={inspectedGroup}
        order={inspecting?.order}
        agentId={inspected.id}
        working={!hasLater && working}
        onSelect={(agentId) => setInspecting((prev) => prev ? { ...prev, agentId } : undefined)}
        onClose={() => resizeSession(() => setInspecting(undefined))}
        onLoadDetail={loadEventDetails}
        renderMarkdown={(text) => <Markdown assistant text={text} {...contentProps} open={openFromChat} />}
      />
    ) : side !== 'closed' && (
      <SideChat
        multiline={interaction.multiline}
        chat={chat}
        agent={activeAgent}
        visible={visible && showingSide}
        {...contentProps}
      />
    ),
    context,
    running,
    busy,
    verified,
    control,
    metadata,
    image,
    messages,
    compose,
    tools,
  };
}

export type SessionSwipe = Pick<React.HTMLAttributes<HTMLElement>, 'onTouchStart' | 'onTouchEnd' | 'onTouchCancel'>;

function ChildPane(props:SessionProps){
  const session=useSession(props,{focusOnSend:true});
  return <aside ref={session.page} className="side-chat" aria-label={props.task.title}>
    <header className="side-heading">
      <strong title={props.task.title}>{props.task.title}</strong>
      <button className="session-back" type="button" onClick={props.close} aria-label={uiText('close')}><X size={16}/></button>
    </header>
    {session.toolsOpen||session.showingSide?<><button type="button" className="session-back" onClick={()=>session.toolsOpen?session.hideTools():session.returnToMain()}>{uiText('back')}</button>
      {session.toolsOpen?session.tools(session.hideTools):session.sideChat}</>:<>
      {session.messages(session.running)}
      {session.compose({rows:1})}
    </>}
    {session.image}
  </aside>
}

export function SessionFrame({
  session,
  header,
  swipe,
  leave,
  initialSplit,
  tools,
  children,
}: {
  session: ReturnType<typeof useSession>;
  header: React.ReactNode;
  swipe?: SessionSwipe;
  leave: () => void;
  initialSplit: number;
  tools: React.ReactNode;
  children: React.ReactNode;
}) {
  const { page, visible, appearance, expanded, toolsOpen, hasToolTabs, metadata, image } = session;
  const { t } = appearance;
  const { sideChat, parallel, showingSide, switches, setSide, returnToMain } = session;
  const [toolSplit, setToolSplit] = useState(initialSplit),
    [sideSplit, setSideSplit] = useState(56);
  const split = parallel ? sideSplit : toolSplit,
    setSplit = parallel ? setSideSplit : setToolSplit,
    [dragging, setDragging] = useState(false);
  const splitArea = useRef<HTMLDivElement>(null);
  const dragStart = useRef({ x: 0, split: initialSplit, width: 0 });
  const resize = (value: number) => setSplit(Math.min(65, Math.max(30, value)));

  return (
    <section
      style={
        {
          display: visible ? undefined : 'none',
          '--chat-size': appearance.chatFontSize + 'px',
        } as React.CSSProperties
      }
      ref={page}
      {...swipe}
      tabIndex={-1}
      className="session-page"
      data-expanded={expanded}
      data-tools-open={toolsOpen}
      data-tools-mode={toolsOpen ? (hasToolTabs ? 'tabs' : 'explorer') : undefined}
      data-parallel={parallel}
      aria-label={t('chatSession')}
      onKeyDown={(e) => {
        if (
          e.key === 'Escape' &&
          !e.defaultPrevented &&
          !(e.target as Element).closest('.base-popup') &&
          !document.querySelector('[popover]:popover-open') &&
          !document.querySelector('dialog[open]') &&
          !document.querySelector('.base-dialog,.base-popup[data-open]')
        ) {
          e.stopPropagation();
          if(session.closeChild)session.closeChild();else void leave();
        }
      }}
    >
      <header className="session-header">
        {header}
        {metadata}
      </header>
      {switches && (
        <ChatSwitch
          side={showingSide}
          select={(value) => setSide(value ? 'side' : 'main')}
          close={() => returnToMain(true)}
        />
      )}
      <div
        ref={splitArea}
        className="session-work-area"
        data-dragging={dragging}
        style={{ '--chat-split': split + '%', '--chat-track': split + 'fr', '--tool-track': (100 - split) + 'fr' } as React.CSSProperties}
      >
        <div className="session-chat-pane" hidden={switches && showingSide}>
          {parallel && (
            <header className="side-heading">
              <MessageSquare size={16} />
              <strong>{uiText('mainChat')}</strong>
            </header>
          )}
          {children}
        </div>
        <div
          className="session-divider"
          role="separator"
          aria-orientation="vertical"
          aria-label={t('toolsResize')}
          aria-valuemin={30}
          aria-valuemax={65}
          aria-valuenow={split}
          tabIndex={parallel || (expanded && toolsOpen) ? 0 : -1}
          onPointerDown={(e) => {
            if (e.button !== 0) return;
            const area = splitArea.current!;
            const explorer = area.querySelector<HTMLElement>('.desktop-app .session-explorer');
            dragStart.current = { x: e.clientX, split, width: area.clientWidth - (explorer?.offsetWidth ?? 0) };
            e.currentTarget.setPointerCapture(e.pointerId);
            setDragging(true);
          }}
          onPointerMove={(e) => {
            if (e.currentTarget.hasPointerCapture(e.pointerId) && splitArea.current)
              resize(
                dragStart.current.split + ((e.clientX - dragStart.current.x) / dragStart.current.width) * 100,
              );
          }}
          onPointerUp={(e) => {
            if (e.currentTarget.hasPointerCapture(e.pointerId)) e.currentTarget.releasePointerCapture(e.pointerId);
          }}
          onLostPointerCapture={() => setDragging(false)}
          onDoubleClick={() => resize(parallel ? 56 : initialSplit)}
          onKeyDown={(e) => {
            if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
              e.preventDefault();
              resize(split + (e.key === 'ArrowRight' ? 2 : -2));
            } else if (e.key === 'Home' || e.key === 'End') {
              e.preventDefault();
              resize(e.key === 'Home' ? 30 : 65);
            }
          }}
        />

        {sideChat}
        {tools}
      </div>
      {image}
    </section>
  );
}
