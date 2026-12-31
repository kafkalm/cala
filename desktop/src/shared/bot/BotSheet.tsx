import React, { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { ArrowUp, LoaderCircle, Reply, X } from 'lucide-react';
import { uiText as t } from '../../i18n';
import { workspaceApi as api, workspaceError } from '../../api/workspace';
import { offlineDrafts } from '../../api/offline';
import { meshTarget, offlineOwner } from '../../api/mesh';
import { newId } from '../../ui/newId';
import { VoiceInput } from '../session/VoiceInput';
import { Conversation, Suggestions, type Destination } from './Conversation';
import { BotTools } from './BotTools';
import { Puffin } from './Puffin';
import { useConversation } from './useConversation';
import { pendingLink } from './BotMessage';
import {
  draftKey,
  readAgent,
  syncAgent,
  timeZone,
  type Controls,
  type Detail,
  type Navigation,
  type Pane,
  type Quote,
  type Workspace,
} from './model';

type Draft = { text: string; quote?: Quote; retryOf?: number };
type Submission = { source: Draft; voice: boolean; body?: Record<string, unknown>; error: string };
function readDraft(key: string): Draft {
  const value = (offlineDrafts() ?? sessionStorage).getItem(key);
  return value ? JSON.parse(value) : { text: '' };
}

function parentPane(pane?: Pane): Pane | undefined {
  if (pane === 'jobs' || pane === 'files' || pane === 'schedules') return 'pulse';
  if (pane === 'memory') return 'settings';
}

export function useBot(
  workspace: Workspace,
  options: {
    layout: 'split' | 'stack' | 'overlay';
    close: () => void;
    autoFocus?: boolean;
  },
) {
  const { mode, client, space, project, botHost } = workspace;
  const host = botHost ?? workspace.host;
  const key = draftKey(botHost);
  const single = options.layout !== 'split';
  const overlay = options.layout === 'overlay';
  const sheet = useRef<HTMLElement>(null);
  const input = useRef<HTMLTextAreaElement>(null);
  const [draft, setDraft] = useState(() => readDraft(key));
  const [agent, setAgent] = useState(() => readAgent(host));
  const [error, setError] = useState('');
  const [pane, setPane] = useState<Pane | undefined>('pulse');
  const [details, setDetails] = useState<Detail[]>([]);
  const [group, setGroup] = useState<string>();
  const [auxiliary, setAuxiliary] = useState(false);
  const [destination, go] = useState<Destination>();
  const [sending, setSending] = useState(false);
  const [failed, setFailed] = useState<Submission[]>([]);
  const inFlight = useRef(new Set<Draft>());
  const [epoch, renew] = React.useReducer((n) => n + 1, 0);
  const timeline = useConversation(!!mode);
  const first = timeline.loaded && !timeline.entries.length;
  const shown = single && !auxiliary ? undefined : pane;
  const chat = !!mode && (options.layout !== 'stack' || !shown);
  const issue = (err: unknown) => setError(workspaceError(err));
  useEffect(() => {
    const store = offlineDrafts() ?? sessionStorage;
    if (draft.text || draft.quote) store.setItem(key, JSON.stringify(draft));
    else store.removeItem(key);
  }, [draft, key]);
  useEffect(() => {
    const update = () => setAgent(readAgent(host));
    const sync = () => void syncAgent(host).catch(() => {});
    update();
    sync();
    window.addEventListener('focus', sync);
    window.addEventListener('online', sync);
    window.addEventListener('cala:bot-settings', update);
    window.addEventListener('storage', update);
    return () => {
      window.removeEventListener('cala:bot-settings', update);
      window.removeEventListener('storage', update);
      window.removeEventListener('focus', sync);
      window.removeEventListener('online', sync);
    };
  }, [host, mode, pane === 'settings' ? timeline.version : null]);
  const focus = () => requestAnimationFrame(() => input.current?.focus({ preventScroll: true }));
  const previous = useRef(mode);
  useLayoutEffect(() => {
    if (mode) {
      if (!previous.current && options.autoFocus) focus();
      if (mode === 'side') setAuxiliary(false);
    } else {
      setAuxiliary(false);
    }
    previous.current = mode;
  }, [mode]);
  function close() {
    options.close();
    requestAnimationFrame(() =>
      document.querySelector<HTMLButtonElement>('.bot-trigger')?.focus({ preventScroll: true }),
    );
  }
  function open(next: Pane, parent?: string) {
    setPane(next);
    setGroup(parent);
    setAuxiliary(true);
    setDetails([]);
  }
  function dismiss() {
    if (single) setAuxiliary(false);
    else setPane(undefined);
  }
  const parent = parentPane(shown);
  function back() {
    if (details.length) setDetails((prev) => prev.slice(0, -1));
    else if (parent) open(parent);
    else dismiss();
  }
  function toggle(next: Pane) {
    if (next === (parent ?? shown)) dismiss();
    else open(next);
  }
  const nav: Navigation = {
    pane: shown,
    group,
    open,
    latest: showLatest,
    inspect(detail) {
      if (!shown) {
        setPane(detail.kind === 'file' ? 'files' : detail.kind === 'entry' ? 'search' : 'schedules');
        setDetails([detail]);
      } else setDetails((prev) => [...prev, detail]);
      setAuxiliary(true);
    },
    async jump(id, expand, query) {
      try {
        // A session's Bot assignment is never a visible chat message.
        const source = timeline.jobs.find((job) => job.id === id && job.topic)
          ?? timeline.active.find((job) => job.id === id && job.topic);
        if (source) {
          nav.reveal({ taskId: source.task || undefined, topicId: source.topic, space: source.space });
          return;
        }
        await timeline.locate(id);
        if (single) setAuxiliary(false);
        go({ id, expand, query });
      } catch (e) {
        issue(e);
      }
    },
    quote(quote) {
      setDraft((old) => ({ ...old, quote }));
      if (single) setAuxiliary(false);
      focus();
    },
    reveal(target) {
      if (!workspace.reveal(target)) setError(t('botMissing'));
    },
    refresh() {
      renew();
      timeline.refresh();
    },
    error: issue,
  };
  // A linked approval belongs to the Topic. Use the same live request for
  // both the message and the task list, without counting a second question.
  const jobs = React.useMemo(() => {
    if (!workspace.pending.length) return timeline.jobs;
    const entries = new Map(timeline.entries.map((item) => [item.id, item]));
    return timeline.jobs.map((job) => {
      const entry = job.state === 'idle' && job.result && entries.get(job.result);
      const request = job.state==='idle' && (workspace.pending.find(p=>job.tasks?.some(task=>task.id===p.id)) || (entry && pendingLink(entry, workspace.pending)));
      return request ? { ...job, request, state: 'waiting' as const } : job;
    });
  }, [timeline.entries, timeline.jobs, workspace.pending]);
  const controls: Controls = {
    workspace,
    nav,
    agent,
    jobs,
    active: timeline.active,
    selection: draft.quote,
    revision: epoch + timeline.version,
  };
  function showLatest() {
    timeline.latest();
    if (single) setAuxiliary(false);
    go({ id: '' });
  }
  async function send(source: Draft, voice = false) {
    const text = source.text;
    if (!text.trim() || inFlight.current.has(source)) return;
    inFlight.current.add(source);
    const previous = failed.find((item) => item.source === source);
    let body = previous?.body;
    setSending(true);
    setError('');
    if (previous) setFailed((items) => items.filter((v) => v !== previous));
    if (!voice && source === draft) setDraft({ text: '' });
    try {
      const message = body ?? {
        id: newId(),
        text,
        voice,
        retryOf: source.retryOf,
        ...agent,
        space,
        project,
        host: workspace.host,
        source: botHost,
        zone: timeZone(),
        home: !source.quote?.flow,
        flow: source.quote?.flow,
        appendTo: source.quote?.appendTo,
        reference: source.quote?.reference,
        client: await client.context(),
      };
      body = message;
      await api('botSend', message);
      client.wake();
      nav.refresh();
      showLatest();
    } catch (e) {
      const error = workspaceError(e);
      setFailed((items) => [...items, { source, voice, body, error }]);
      if (!voice && !source.retryOf) setDraft((old) => (old.text || old.quote ? old : source));
    } finally {
      inFlight.current.delete(source);
      setSending(inFlight.current.size > 0);
    }
  }
  function submit() {
    void send(draft);
  }
  useEffect(() => {
    if (!mode) return;
    const key = (e: KeyboardEvent) => {
      if (
        e.key !== 'Escape' ||
        e.defaultPrevented ||
        e.isComposing ||
        document.querySelector('.base-dialog,.base-popup[data-open],[role=dialog],[popover]:popover-open')
      )
        return;
      if (mode === 'side' && e.target instanceof Element && !sheet.current?.contains(e.target)) return;
      e.preventDefault();
      if (details.length || parent || (single && shown)) back();
      else if (draft.quote && document.activeElement === input.current) setDraft((old) => ({ text: old.text }));
      else if (shown && shown !== 'pulse') open('pulse');
      else close();
    };
    window.addEventListener('keydown', key);
    return () => window.removeEventListener('keydown', key);
  });
  const repeat = failed[0];
  const offline = !!botHost && !meshTarget(botHost);
  const message = repeat?.error || error || (offline ? t('deviceOffline') : timeline.error);
  const submitting = sending && !draft.text;
  const shortcuts = first && !offline && (
    <Suggestions
      start={(text) => {
        if (options.autoFocus) focus();
        void send({ text });
      }}
    />
  );

  // Keep panel contents mounted until the drawer finishes sliding out.
  const panel = overlay ? pane : shown;
  const tools = mode && panel && (
    <BotTools
      controls={controls}
      shortcuts={overlay ? undefined : shortcuts}
      pane={panel}
      details={details}
      back={back}
      single={single}
    />
  );
  const alert = message && (
    <div className="bot-error" role="alert">
      <span>
        {repeat && repeat.source !== draft && <strong>{repeat.source.text.slice(0, 60)} · </strong>}
        {message}
      </span>
      <button
        type="button"
        onClick={() => {
          if (repeat) void send(repeat.source, repeat.voice);
          else {
            setError('');
            nav.refresh();
          }
        }}
      >
        {t('retry')}
      </button>
      <button
        type="button"
        aria-label={t('close')}
        onClick={() => {
          setError('');
          if (repeat) setFailed((items) => items.slice(1));
        }}
      >
        <X size={14} />
      </button>
    </div>
  );
  return {
    workspace,
    mode,
    single,
    chat,
    shown,
    sheet,
    input,
    draft,
    setDraft,
    focus,
    send,
    submit,
    submitting,
    offline,
    controls,
    timeline,
    showLatest,
    destination,
    shortcuts: (overlay || !shown) && shortcuts,
    tools,
    panel,
    dismiss,
    canGoBack: !!details.length || !!parentPane(panel),
    detail: details.at(-1),
    alert,
    toggle,
    back,
    close,
    activePane: parent ?? shown,
    report: setError,
    showChat: () => {
      setAuxiliary(false);
      focus();
    },
  };
}
export type Bot = ReturnType<typeof useBot>;

export function BotConversation({
  bot,
  empty,
  voice,
  sendOnEnter,
}: {
  bot: Bot;
  empty: React.ReactNode;
  voice?: React.ReactNode;
  sendOnEnter: (event: React.KeyboardEvent<HTMLTextAreaElement>) => boolean;
}) {
  const {
    workspace: { voiceSettings },
    mode,
    chat,
    controls,
    timeline,
    destination,
    showLatest,
    setDraft,
    focus,
    send,
    shortcuts,
    submit,
    input,
    draft,
    submitting,
  } = bot;
  return (
    <div className="bot-conversation" hidden={!chat}>
      <Conversation
        empty={empty}
        controls={controls}
        timeline={timeline}
        visible={chat}
        covered={bot.single && !!bot.shown}
        destination={destination}
        latest={showLatest}
        edit={(text) => {
          setDraft((old) => ({ ...old, text: [old.text, text].filter(Boolean).join('\n') }));
          focus();
        }}
        retry={(job) =>
          send({ text: t('botRetryPrompt'), retryOf: job.latest, quote: { flow: job.id, name: job.title } })
        }
      />
      <footer className="bot-composer-wrap">
        {shortcuts}

        {voice}
        {mode && (
          <form
            className="bot-compose session-compose"
            onSubmit={(e) => {
              e.preventDefault();
              submit();
            }}
          >
            <textarea
              rows={1}
              aria-label={t('botAsk')}
              placeholder={t('botAsk')}
              ref={input}
              value={draft.text}
              onChange={(e) => setDraft({ ...draft, text: e.currentTarget.value })}
              onKeyDown={(e) => {
                if (
                  e.key === 'Enter' &&
                  !e.shiftKey &&
                  !e.nativeEvent.isComposing &&
                  e.keyCode !== 229 &&
                  sendOnEnter(e)
                ) {
                  e.preventDefault();
                  if (!e.repeat) submit();
                }
              }}
            />
            <div className="bot-compose-bar">
              <span className="bot-author">
                <Puffin size={22} />
                <span>Cala Bot</span>
              </span>
              {draft.quote && (
                <button
                  className="bot-quote"
                  type="button"
                  aria-label={t('botClear')}
                  title={draft.quote.name}
                  onClick={() => {
                    setDraft({ text: draft.text });
                    focus();
                  }}
                >
                  <Reply size={14} />
                  <span>{draft.quote.name}{offlineOwner(draft.quote.flow) && ' · '+offlineOwner(draft.quote.flow)+t('offline')}</span>
                  <X size={14} />
                </button>
              )}
              <div className="session-send-actions">
                {chat && (
                  <VoiceInput
                    compact
                    deviceId={localStorage.getItem('cala.voice.microphone') || ''}
                    onSetup={voiceSettings}
                    onText={(text) => {
                      setDraft((old) => ({ ...old, text: old.text + text }));
                      focus();
                    }}
                  />
                )}
                <button
                  type="submit"
                  aria-label={t('botSend')}
                  title={t('botSend')}
                  className="chat-send"
                  aria-busy={submitting}
                  disabled={bot.offline || !draft.text.trim() || !!offlineOwner(draft.quote?.flow)}
                  onPointerDown={(e) => {
                    if (document.activeElement === input.current) e.preventDefault();
                  }}
                >
                  <ArrowUp size={20} />
                  {submitting && <LoaderCircle size={18} className="spin" />}
                </button>
              </div>
            </div>
          </form>
        )}
      </footer>
    </div>
  );
}
