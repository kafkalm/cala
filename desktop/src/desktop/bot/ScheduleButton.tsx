import { Popover } from '@base-ui/react/popover';
import { CalendarClock, ChevronDown, ChevronRight, MessageSquare, Plus } from 'lucide-react';
import { createContext, useContext, useEffect, useReducer, useRef, useState } from 'react';
import { uiText as t } from '../../i18n';
import { End, SearchBox, useList } from '../../shared/bot/lists';
import { readAgent, type Detail, type Schedule, type Workspace } from '../../shared/bot/model';
import {
  ScheduleDetail,
  ScheduleForm,
  ScheduleRows,
  useScheduleClock,
  type ScheduleControls,
} from '../../shared/bot/Schedules';

export const ScheduleWorkspace = createContext<Workspace | null>(null);

type Scope = { task?: string; topic?: string };

export function ScheduleButton({ task, topic, count }: Scope & { count: number }) {
  const [open, show] = useState(false);
  const label = t('botSchedules');
  return (
    <Popover.Root open={open} onOpenChange={show}>
      <Popover.Trigger
        className={task ? 'schedule-clock' : 'schedule-clock topic-clock'}
        title={label}
        aria-label={count ? label + ' · ' + count : label}
      >
        <CalendarClock size={task ? 16 : 14} />
        {count || null}
      </Popover.Trigger>
      <Popover.Portal container={document.querySelector('.workspace-layout')}>
        <Popover.Positioner className="base-positioner" align="end" sideOffset={8} collisionPadding={12}>
          <Popover.Popup className="base-popup schedule-pop" aria-label={label}>
            <SchedulePanel task={task} topic={topic} close={() => show(false)} label={label} />
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}

function SchedulePanel({ task, topic, close, label }: Scope & { close: () => void; label: string }) {
  const workspace = useContext(ScheduleWorkspace)!;
  const [q, search] = useState('');
  const [revision, refresh] = useReducer((n) => n + 1, 0);
  const [stack, setStack] = useState<Detail[]>([]);
  const [toggled, setToggled] = useState<Record<string, boolean>>({});
  const detailRef = useRef<HTMLDivElement>(null);
  const rootRef = useRef<HTMLDivElement>(null);
  const depthRef = useRef(0);
  const detail = stack.at(-1);
  const back = () => setStack((prev) => prev.slice(0, -1));

  // Move focus cleanly into the active view without fighting scroll position.
  useEffect(() => {
    const prevDepth = depthRef.current;
    depthRef.current = stack.length;
    if (stack.length > prevDepth) {
      detailRef.current?.querySelector<HTMLElement>('.schedule-back, input, button')?.focus({ preventScroll: true });
    } else if (stack.length < prevDepth) {
      const host = stack.length ? detailRef.current : rootRef.current;
      host?.querySelector<HTMLElement>('button, input')?.focus({ preventScroll: true });
    }
  }, [stack.length]);

  const list = useList<Schedule>(
    'botSchedules',
    {
      ...(task ? { task } : { topic: topic! }),
      ...(q ? { q } : {}),
    },
    revision,
  );
  useScheduleClock(list.items, refresh);
  const controls: ScheduleControls = {
    workspace,
    revision,
    agent: readAgent(workspace.host),
    nav: {
      refresh,
      inspect: (next) => setStack((prev) => [...prev, next]),
      reveal: (target) => {
        if (workspace.reveal(target)) close();
      },
      latest: close,
      jump: close,
    },
  };
  const groups = new Map<string, Schedule[]>();
  for (const row of list.items) {
    const id = row.task!;
    if (!groups.has(id)) groups.set(id, []);
    groups.get(id)!.push(row);
  }
  const groupEntries = Array.from(groups);
  const collapsible = Boolean(topic && groupEntries.length > 1);
  const dense = list.items.length > 12;

  function isGroupOpen(id: string, index: number) {
    if (q) return true;
    if (id in toggled) return toggled[id];
    return !dense || index === 0;
  }

  return (
    <div
      className="schedule-panel-wrap"
      onKeyDown={(e) => {
        if (e.key === 'Escape' && !e.nativeEvent.isComposing && stack.length > 0) {
          e.preventDefault();
          e.stopPropagation();
          back();
          return;
        }
        e.stopPropagation();
      }}
    >
      <div className="bot-tool-scroll bot-tool-sheet" ref={rootRef} inert={!!detail}>
        <header className="schedule-pop-head">
          <div className="schedule-pop-titlebar">
            <h2>
              <span>{label}</span>
              {list.items.length > 0 && <span className="schedule-group-count">{list.items.length}</span>}
            </h2>
            <button
              type="button"
              className="schedule-icon-btn"
              title={t('botNewSchedule')}
              aria-label={t('botNewSchedule')}
              onClick={() => controls.nav.inspect({ kind: 'editor' })}
            >
              <Plus size={16} />
            </button>
          </div>
          {(q || list.items.length > 7) && (
            <search>
              <SearchBox q={q} set={search} placeholder={t('scheduleFind')} />
            </search>
          )}
        </header>

        <div className="schedule-pop-body">
          {topic ? (
            groupEntries.map(([id, rows], index) => {
              const open = isGroupOpen(id, index);
              return (
                <section key={id} className="schedule-group">
                  {collapsible ? (
                    <button
                      type="button"
                      className="schedule-group-head"
                      aria-expanded={open}
                      onClick={() => setToggled((prev) => ({ ...prev, [id]: !open }))}
                    >
                      {open ? <ChevronDown size={13} /> : <ChevronRight size={13} />}
                      <MessageSquare size={12} />
                      <span className="schedule-group-name">{rows[0].taskName}</span>
                      <span className="schedule-group-count">{rows.length}</span>
                    </button>
                  ) : (
                    <div className="schedule-group-head schedule-group-static">
                      <MessageSquare size={12} />
                      <span className="schedule-group-name">{rows[0].taskName}</span>
                      <span className="schedule-group-count">{rows.length}</span>
                    </div>
                  )}
                  {open && <ScheduleRows items={rows} nav={controls.nav} scoped />}
                </section>
              );
            })
          ) : (
            <ScheduleRows items={list.items} nav={controls.nav} scoped />
          )}
          <End list={list} empty={q ? t('scheduleNoMatch') : t('botEmpty')} />
          {!list.loading && !list.error && !list.items.length && !q && (
            <button
              type="button"
              className="bot-primary schedule-empty-cta"
              onClick={() => controls.nav.inspect({ kind: 'editor' })}
            >
              <Plus size={15} />
              {t('botNewSchedule')}
            </button>
          )}
        </div>
      </div>

      {detail && (
        <div className="bot-tool-scroll bot-tool-sheet" ref={detailRef} key={stack.length}>
          {detail.kind === 'schedule' && (
            <ScheduleDetail
              id={detail.id}
              controls={controls}
              back={back}
              backLabel={stack.length > 1 ? t('back') : label}
            />
          )}
          {detail.kind === 'editor' && (
            <ScheduleForm
              controls={controls}
              item={detail.schedule}
              initialTask={task}
              topic={topic}
              back={back}
              backLabel={stack.length > 1 ? t('back') : label}
            />
          )}
        </div>
      )}
    </div>
  );
}
