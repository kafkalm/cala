import { useEffect, useLayoutEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react';
import {
  ArrowDown,
  ArrowLeft,
  ArrowUpRight,
  AudioLines,
  CalendarClock,
  ChevronRight,
  CircleAlert,
  CircleCheck,
  LoaderCircle,
  Milestone,
  Reply,
  RotateCcw,
  ScanSearch,
} from 'lucide-react';
import { uiText as t } from '../../i18n';
import { renderedMatches } from '../../ui/textMatches';
import { workspaceApi as api } from '../../api/workspace';
import { BotMessage, BotLinks, decision, type Entry } from './BotMessage';
import { type Controls, type Delivery, type Job, stamp, target, title } from './model';
import { BotMarkdown } from './BotMarkdown';
import { BotConnection } from './BotConnection';
import { Puffin } from './Puffin';
import { Jobs, JobStep, StateIcon } from './Jobs';
import { FileCard } from './Deliveries';
import { useBotUnread } from './useBotUnread';
import type { Timeline } from './useConversation';

export type Destination = { id: string; expand?: string; query?: string };
type Props = {
  empty: React.ReactNode;
  controls: Controls;
  timeline: Timeline;
  visible: boolean;
  covered: boolean;
  destination?: Destination;
  latest: () => void;
  edit: (text: string) => void;
  retry: (job: Job) => void;
};

function ClientReceipt({
  entry: e,
  controls: {
    nav,
    workspace: { client },
  },
}: {
  entry: Entry;
  controls: Controls;
}) {
  const status = e.answer && 'status' in e.answer ? e.answer.status : undefined;
  const service = e.data?.action === 'connect' && e.data.service;
  const connection = e.pending && service && client.connections.find((request) => request.id === e.id);
  if (connection) return <BotConnection request={connection} />;
  const canOpen = e.data?.action === 'reveal' && e.project;
  const view = e.data?.action === 'navigate' ? e.data.view : undefined;
  const value = e.data?.value;
  const theme =
    e.data?.key === 'theme' && (value === 'dark' || value === 'light' || value === 'system')
      ? t('theme') + ' · ' + t(value === 'system' ? 'followSystem' : value)
      : null;
  const connector = service === 'feishu' ? t('feishu') : service === 'lark' ? 'Lark' : service === 'slack' ? 'Slack' : '';
  const name =
    (connector && (status === 'applied' ? connector + ' · ' + t('connected') : connector)) ||
    theme ||
    (canOpen
      ? [e.projectName, e.topicTitle].filter(Boolean).join(' · ')
      : view === 'radar'
        ? e.projectName
        : e.text);
  const Icon = e.pending ? LoaderCircle : status === 'applied' ? CircleCheck : CircleAlert;
  return (
    <div className="bot-receipt" data-state={status}>
      <Icon size={16} className={e.pending ? 'spin' : ''} />
      <span>{name || e.text}</span>
      {status && status !== 'applied' && (
        <small>
          {status === 'cancelled'
            ? t('botCancelled')
            : status === 'interrupted'
              ? t('botInterrupted')
              : t('botFailed')}
        </small>
      )}
      {service && e.answer && 'error' in e.answer && e.answer.error && <small>{e.answer.error}</small>}
      {canOpen && !e.pending && (
        <button className="bot-link" onClick={() => nav.reveal({ ...target(e), requestId: e.data?.request })}>
          {e.task ? t('openSession') : t('botOpen')}
          <ArrowUpRight size={14} />
        </button>
      )}
      {view && !e.pending && (
        <button className="bot-link" onClick={() => void client.navigate(view, e.project).catch(nav.error)}>
          {view === 'radar' ? t('openRadar') : t('botOpen')}
          <ArrowUpRight size={14} />
        </button>
      )}
    </div>
  );
}

function Result({
  entry: e,
  controls,
  job,
  retry,
}: {
  entry: Entry;
  controls: Controls;
  job?: Job;
  retry: Props['retry'];
}) {
  const {
    nav,
    workspace: { client, pending },
  } = controls;
  const [busy, setBusy] = useState(false);
  async function respond(body: unknown) {
    setBusy(true);
    try {
      await api('botAction', { ...(body as object), client: await client.context() });
      client.wake();
      nav.refresh();
    } catch (err) {
      nav.error(err);
    } finally {
      setBusy(false);
    }
  }
  if (e.kind === 'file' && e.data) {
    const file = { ...e.data, at: e.at, projectName: e.projectName } as Delivery;
    return <FileCard file={file} open={() => nav.inspect({ kind: 'file', id: file.id })} />;
  }
  if (e.kind === 'client') return <ClientReceipt entry={e} controls={controls} />;
  if (e.kind === 'notice')
    return (
      <button className="bot-link" onClick={() => nav.inspect({ kind: 'entry', entry: e })}>
        {e.projectName} · {e.text} · {e.data?.status === 'done' ? t('boardDone') : t('boardNeedsYou')}
        <ChevronRight size={15} />
      </button>
    );
  const links = <BotLinks entry={e} reveal={nav.reveal} pending={pending} />;
  if (e.kind === 'error')
    return (
      <div className="bot-failed">
        <div>
          <CircleAlert size={16} />
          <span>{e.text}</span>
        </div>
        {links}
        {job?.state === 'error' && job.result === e.id && (
          <button className="bot-link" onClick={() => retry(job)}>
            <RotateCcw size={15} />
            {t('retry')}
          </button>
        )}
      </div>
    );
  if (e.decision && e.answer) {
    const reply = decision(e);
    return (
      <>
        <button className="bot-answer" onClick={() => nav.inspect({ kind: 'entry', entry: e })}>
          <CircleCheck size={17} />
          <span>
            <strong>{reply.title}</strong>
            <small>{reply.choice || t('answered')}</small>
          </span>
          <ChevronRight size={15} />
        </button>
        {links}
      </>
    );
  }
  return <BotMessage entry={e} busy={busy} respond={respond}>{links}</BotMessage>;
}

function Request({ entry: e, job, controls }: { entry: Entry; job?: Job; controls: Controls }) {
  const { nav, jobs } = controls;
  const ref = e.data?.forward ?? (job && !e.data?.home && e.id !== job.id ? job.id : undefined);
  const parent = ref ? jobs.find((j) => j.id === ref) : undefined;
  const dispatch = e.data?.dispatch;
  return (
    <div className="bot-user">
      {e.data?.schedule && (
        <button className="bot-source" onClick={() => nav.inspect({ kind: 'schedule', id: e.data!.schedule! })}>
          <CalendarClock size={14} />
          {e.data.name}
        </button>
      )}
      {parent && (
        <button className="bot-source" onClick={() => nav.jump(parent.parent || parent.id, parent.id)}>
          <Reply size={14} />
          {title(parent, jobs)}
        </button>
      )}
      {e.data?.reference && (
        <button className="bot-source" onClick={() => nav.jump(e.data!.reference!)}>
          <Reply size={14} />
          {e.data.name}
        </button>
      )}
      <div className="bot-bubble">
        {e.data?.voice && <AudioLines size={19} />}
        {e.text}
      </div>
      {dispatch && (
        <small>
          {dispatch === 'delivered'
            ? t('botDeliveredToJob')
            : dispatch === 'unsent'
              ? t('botUnsent')
              : dispatch === 'next'
                ? t('botNextTurn')
                : t('botQueued')}
        </small>
      )}
    </div>
  );
}

export function Suggestions({ start }: { start: (text: string) => void }) {
  return (
    <section className="bot-section bot-first">
      <h3>{t('botShortcuts')}</h3>
      <button type="button" className="bot-line" onClick={() => start(t('botTriage'))}>
        <ScanSearch size={16} />
        <span>{t('botTriage')}</span>
        <ArrowUpRight size={14} />
      </button>
      <button type="button" className="bot-line" onClick={() => start(t('botBrief'))}>
        <Milestone size={16} />
        <span>{t('botBrief')}</span>
        <ArrowUpRight size={14} />
      </button>
    </section>
  );
}

function LiveReplies({ timeline, controls }: Pick<Props, 'timeline' | 'controls'>) {
  const { replies } = timeline;
  const drafts = useSyncExternalStore(replies.subscribe, replies.read);
  const { jobs, nav } = controls;
  return Object.entries(drafts).map(([flow, text]) => {
    const job = jobs.find((j) => j.id === flow);
    if (job?.state !== 'running') return null;
    const compact = !job.parent && timeline.entries.at(-1)?.flow === flow;
    return (
      <article key={flow} data-stream={flow} className="bot-entry" data-kind="show" data-compact={compact}>
        <div className="bot-response">
          {!compact && <Puffin />}
          <div className="bot-result">
            {!compact && (
              <button className="bot-source" onClick={() => nav.jump(job.anchor, job.id)}>
                <Reply size={14} />
                {title(job, jobs)}
              </button>
            )}
            <BotMarkdown text={text} />
          </div>
        </div>
      </article>
    );
  });
}

type Position = { id: string; top: number };
export function Conversation({ covered, empty, timeline, controls, visible, destination, latest, edit, retry }: Props) {
  const { nav, jobs, active } = controls;
  const { entries, reading } = timeline;
  const list = useRef<HTMLDivElement>(null);
  const stick = useRef(true),
    anchor = useRef<Position | undefined>(undefined),
    previous = useRef<Position | undefined>(undefined);
  const pinnedTop = useRef<number | undefined>(undefined);
  const handled = useRef<Destination | undefined>(undefined);
  const [expanded, setExpanded] = useState<string>();
  const [offscreen, setOffscreen] = useState(false);
  const [returnTo, setReturnTo] = useState(false);
  const [seen, setSeen] = useState(0);
  const index = useMemo(() => {
    const byId = new Map(jobs.map((j) => [j.id, j]));
    const children = new Map<string, Job[]>();
    for (const j of byId.values()) {
      if (j.parent) children.set(j.anchor, [...(children.get(j.anchor) ?? []), j]);
    }
    const work = new Map(children);
    const replies = new Set<string>();
    const lastUser = new Map<string, string>();
    let latestUser = '';
    for (const e of entries) {
      const j = e.flow && byId.get(e.flow);
      if (e.kind === 'user') {
        latestUser = e.id;
        if (j && !e.data?.dispatch) lastUser.set(j.id, e.id);
      } else if (j && (j.parent || lastUser.get(j.id) !== latestUser)) replies.add(e.id);
    }
    for (const [id, last] of lastUser) {
      const j = byId.get(id)!;
      if (j.forward || (!j.parent && j.anchor !== last)) continue;
      const items = children.get(last) ?? [];
      if (j.split && items.length)
        work.set(
          last,
          j.state === 'waiting' || j.state === 'error' || j.state === 'interrupted' ? [j, ...items] : items,
        );
      else if (
        j.tasks?.length ||
        j.request ||
        j.progress ||
        j.state === 'running' ||
        j.state === 'stopping' ||
        j.state === 'stopped' ||
        j.state === 'interrupted' ||
        j.state === 'error' ||
        (j.result && replies.has(j.result))
      )
        work.set(last, [j]);
    }
    // Group only adjacent entries. A late task must never pull its answer
    // back above another user's message or another job's delivery.
    const rows: Entry[] = [];
    const plans = new Map<string, Entry>();
    // The job owns the session shortcut while its original request is visible.
    // A historical reply must still work on its own after the home flow moves on.
    const visible = new Map([...work.values()].flat().map((j) => [j.result, j]));
    for (let e of entries) {
      const job = visible.get(e.id);
      if (job?.tasks?.length && job.seq < e.seq && e.data?.links?.length) {
        const links = e.data.links.filter(
          ({ target }) =>
            target.requestId ||
            !job.tasks?.some((task) =>
              target.taskId ? task.id === target.taskId : target.topicId && task.topic === target.topicId,
            ),
        );
        e = { ...e, data: { ...e.data, links } };
      }
      const prev = rows.at(-1);
      if (
        e.kind === 'show' &&
        e.flow &&
        prev?.flow === e.flow &&
        prev.kind === 'user' &&
        children.has(prev.id) &&
        !plans.has(prev.id) &&
        work.has(prev.id) &&
        e.at - prev.at < 60000
      ) {
        plans.set(prev.id, e);
        continue;
      }
      let at = rows.length;
      if (e.kind === 'show' && e.flow)
        while (
          at &&
          rows[at - 1].kind === 'file' &&
          rows[at - 1].flow === e.flow &&
          e.at - rows[at - 1].at < 60000
        )
          at--;
      rows.splice(at, 0, e);
    }
    return { byId, work, replies, plans, rows };
  }, [entries, jobs]);
  const find = (id: string) =>
    list.current?.querySelector<HTMLElement>('[data-entry-id="' + CSS.escape(id) + '"]');
  function expand(id?: string) {
    // An earlier row should grow down from the chip that was pressed.
    // Pinning to the bottom here can push that chip off the top.
    const work = id ? list.current?.querySelector('[data-job="' + CSS.escape(id) + '"]') : null;
    if (work?.closest('.bot-entry')?.nextElementSibling) stick.current = false;
    setExpanded(id);
  }
  function locate() {
    const el = list.current;
    if (!visible || !el || !el.clientHeight) return;
    const y = el.getBoundingClientRect().top;
    let item: HTMLElement | undefined;
    for (const row of el.querySelectorAll<HTMLElement>('[data-entry-id]')) {
      if (row.getBoundingClientRect().bottom > y) {
        item = row;
        break;
      }
    }
    if (item) anchor.current = { id: item.dataset.entryId!, top: item.getBoundingClientRect().top - y };
    if (stick.current) setSeen(timeline.newest);
    setOffscreen(
      active.some((j) => {
        const row = find(j.anchor);
        return !row || row.getBoundingClientRect().bottom <= y + 2;
      }),
    );
  }
  function restore(p?: Position) {
    const el = list.current,
      node = p && find(p.id);
    if (!el || !node || !p) return;
    el.scrollTop += node.getBoundingClientRect().top - el.getBoundingClientRect().top - p.top;
  }
  function followTail(el: HTMLElement) {
    el.scrollTop = el.scrollHeight;
    pinnedTop.current = el.scrollTop;
  }
  function onScroll() {
    const el = list.current;
    if (!el || !visible || !el.clientHeight) return;
    const bottom = el.scrollHeight - el.clientHeight - el.scrollTop;
    // A width transition can wrap another line between our scroll and the
    // browser's scroll event. Only a different position means the user moved.
    if (!stick.current || el.scrollTop !== pinnedTop.current) stick.current = !reading && bottom <= 28;
    locate();
    if (el.scrollTop < 110 && timeline.before && el.scrollHeight > el.clientHeight) void timeline.more(true);
    if (bottom < 100 && timeline.after) void timeline.more(false);
  }
  useLayoutEffect(() => {
    const el = list.current;
    if (!visible || !el) return;
    if (destination && handled.current !== destination) {
      const node = destination.id ? find(destination.id) : null;
      if (destination.id && !node) return;
      handled.current = destination;
      // A visible task at the live edge hasn't taken the reader into history.
      // Follow its expansion so the actions stay clear of the composer.
      const follow =
        !!node &&
        !!destination.expand &&
        stick.current &&
        !reading &&
        node.getBoundingClientRect().top >= el.getBoundingClientRect().top;
      stick.current = !node || (follow && !node.nextElementSibling);
      if (node) {
        if (destination.expand) setExpanded(destination.expand);
        if (follow) {
          setReturnTo(false);
          if (stick.current) followTail(el);
        } else {
          if (!returnTo) previous.current = anchor.current;
          setReturnTo(true);
          el.scrollTop += node.getBoundingClientRect().top - el.getBoundingClientRect().top - 24;
        }
        node.getAnimations().forEach((a) => a.cancel());
        if (!matchMedia('(prefers-reduced-motion:reduce)').matches) {
          node.animate([{ backgroundColor: 'var(--bot-focus)' }, { backgroundColor: 'transparent' }], {
            duration: 1350,
            easing: 'ease-out',
          });
        }
      } else {
        setReturnTo(false);
        followTail(el);
      }
    } else if (stick.current && !reading) followTail(el);
    else restore(anchor.current);
    locate();
  }, [
    entries,
    destination,
    visible,
    reading,
    expanded,
    controls.workspace.mode,
    nav.pane,
    offscreen,
    timeline.newest,
  ]);
  useLayoutEffect(() => {
    if (!visible || !destination?.query) return;
    const row = find(destination.id);
    const scroller = list.current;
    if (!row || !scroller) return;
    const body = row.querySelector<HTMLElement>('.bot-bubble, .bot-result') ?? row;
    const hits = renderedMatches(body, destination.query, '.bot-source, .bot-response-actions');
    if (!hits.length) return;
    const hit = hits[0].getBoundingClientRect();
    const viewport = scroller.getBoundingClientRect();
    if (hit.bottom > viewport.bottom - 32 || hit.top < viewport.top) {
      scroller.scrollTop += hit.top - viewport.top - viewport.height / 3;
      locate();
    }
    if (!CSS.highlights) return;
    const highlight = new Highlight();
    for (const range of hits) highlight.add(range);
    CSS.highlights.set('cala-bot-match', highlight);
    const clear = () => CSS.highlights.delete('cala-bot-match');
    const timer = nav.pane === 'search' ? undefined : setTimeout(clear, 4500);
    return () => {
      clearTimeout(timer);
      clear();
    };
  }, [destination, visible]);
  useEffect(() => {
    if (!visible || !list.current) return;
    const el = list.current;
    const resize = new ResizeObserver(() => {
      if (!el.clientHeight) return;
      if (stick.current && !reading) followTail(el);
      else restore(anchor.current);
    });
    resize.observe(el);
    if (el.firstElementChild) resize.observe(el.firstElementChild);
    return () => resize.disconnect();
  }, [visible, reading]);
  // Reveal the expanding control, even when there are newer replies below
  // it. Once fully open, progress updates must not move a reader's viewport.
  useLayoutEffect(() => {
    const el = list.current;
    if (!visible || !el || !expanded) return;
    const work = el.querySelector<HTMLElement>('[data-job="' + CSS.escape(expanded) + '"]');
    const detail = work?.querySelector<HTMLElement>('.bot-expand[data-open=true]');
    if (!work || !detail) return;
    const observer = new ResizeObserver(() => {
      if (detail.clientHeight >= detail.firstElementChild!.scrollHeight) {
        observer.disconnect();
        if (!reading && el.scrollHeight <= el.clientHeight) stick.current = true;
      }
      if (stick.current) return;
      const bounds = el.getBoundingClientRect(),
        row = work.getBoundingClientRect();
      const margin = el.parentElement?.querySelector('.bot-jumps button') ? 62 : 14;
      const overflow = Math.min(row.top - bounds.top - 8, row.bottom - bounds.bottom + margin);
      if (overflow > 0) {
        el.scrollTop += overflow;
        locate();
      }
    });
    observer.observe(detail);
    return () => observer.disconnect();
  }, [expanded, visible]);
  useBotUnread(list, visible && !covered, entries, timeline.unread, controls.workspace.onUnread);
  const summary =
    active.length > 0 && offscreen && (!nav.pane || (nav.pane !== 'pulse' && nav.pane !== 'jobs'));
  const unread =
    seen > 0 ? entries.filter((e) => e.at > seen && !['user', 'client'].includes(e.kind)).length : 0;
  const last = active[0];
  return (
    <>
      {summary && (
        <button
          className="bot-summary"
          onClick={() => (active.length === 1 ? nav.jump(last.anchor, last.id) : nav.open('jobs'))}
        >
          <StateIcon job={last} />
          <strong>
            {active.length === 1 ? title(last, jobs) : t('botActiveCount', { count: active.length })}
          </strong>
          {active.length === 1 && (
            <span>
              <JobStep job={last} />
            </span>
          )}
          <ChevronRight size={15} />
        </button>
      )}
      <div className="bot-scroll-area">
        <div
          className="bot-chat-scroll"
          ref={list}
          onScroll={onScroll}
          role="region"
          aria-label={t('botHistory')}
          tabIndex={0}
        >
          <div className="bot-transcript">
            {timeline.before && (
              <button className="bot-earlier" disabled={timeline.loading} onClick={() => timeline.more(true)}>
                {timeline.loading ? <LoaderCircle className="spin" size={15} /> : t('botMore')}
              </button>
            )}
            {timeline.loaded && !entries.length && empty}
            {index.rows.map((e, i) => {
              const job = e.flow ? index.byId.get(e.flow) : undefined;
              const prev = index.rows[i - 1],
                next = index.rows[i + 1];
              const plan = index.plans.get(e.id);
              const rows = index.work.get(e.id);
              const gap = !prev || e.at - prev.at > 15 * 60 * 1000;
              const user = e.kind === 'user';
              const compact =
                !user &&
                e.flow &&
                prev?.flow === e.flow &&
                (prev.kind !== 'user' || index.work.has(prev.id)) &&
                !gap;
              const end =
                !next || next.flow !== e.flow || next.kind === 'user' || next.at - e.at > 15 * 60 * 1000;
              const source = !compact && job && index.replies.has(e.id);
              return (
                <article
                  key={e.id}
                  data-entry-id={e.id}
                  className="bot-entry"
                  data-kind={e.kind}
                  data-compact={!!compact}
                >
                  {gap && <time>{stamp(e.at)}</time>}
                  {user && <Request entry={e} controls={controls} job={job} />}
                  {rows && (
                    <div className="bot-response bot-progress">
                      <Puffin />
                      <div>
                        {plan && (
                          <div data-entry-id={plan.id} className="bot-plan">
                            <Result entry={plan} controls={controls} job={job} retry={retry} />
                          </div>
                        )}
                        <Jobs replies={timeline.replies} items={rows} expanded={expanded} setExpanded={expand} controls={controls} />
                        {job?.state === 'interrupted' && (
                          <button className="bot-link" onClick={() => retry(job)}>
                            <RotateCcw size={14} />
                            {t('retry')}
                          </button>
                        )}
                        {(job?.state === 'error' || job?.state === 'interrupted') && (
                          <button className="bot-link" onClick={() => edit(e.text)}>
                            {t('edit')}
                          </button>
                        )}
                      </div>
                    </div>
                  )}
                  {!user && (
                    <div className="bot-response">
                      {!compact && <Puffin />}
                      <div className="bot-result">
                        {source && job && (
                          <button className="bot-source" onClick={() => nav.jump(job.anchor, job.id)}>
                            <Reply size={14} />
                            {title(job, jobs)}
                          </button>
                        )}
                        <Result entry={e} controls={controls} job={job} retry={retry} />
                        {job && !e.pending && end && (
                          <div className="bot-response-actions">
                            <button
                              title={t('botQuote')}
                              aria-label={t('botQuote')}
                              onClick={() => nav.quote({ flow: job.id, name: title(job, jobs) })}
                            >
                              <Reply size={14} />
                            </button>
                            <button
                              title={t('botDetails')}
                              aria-label={t('botDetails')}
                              onClick={() => nav.inspect({ kind: 'entry', entry: e })}
                            >
                              <ChevronRight size={15} />
                            </button>
                          </div>
                        )}
                      </div>
                    </div>
                  )}
                </article>
              );
            })}
            {!reading && visible && <LiveReplies timeline={timeline} controls={controls} />}
          </div>
        </div>
        <div className="bot-jumps">
          {returnTo && previous.current && (
            <button
              onClick={async () => {
                const p = previous.current!;
                await timeline.locate(p.id).then(() => {
                  stick.current = false;
                  anchor.current = p;
                  requestAnimationFrame(() => {
                    restore(p);
                    locate();
                  });
                  setReturnTo(false);
                }, nav.error);
              }}
            >
              <ArrowLeft size={15} />
              {t('back')}
            </button>
          )}
          {(reading || returnTo || unread > 0) && (
            <button onClick={latest}>
              <ArrowDown size={15} />
              {unread && !reading ? t('botUnread', { count: unread }) : t('botLatest')}
            </button>
          )}
        </div>
      </div>
    </>
  );
}
