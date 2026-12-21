import { useEffect, useRef, useState } from 'react';
import { Switch } from '@base-ui/react/switch';
import {
  CalendarClock,
  ChevronRight,
  CircleAlert,
  CircleCheck,
  FileText,
  LoaderCircle,
  Pencil,
  Play,
  Plus,
  Trash2,
} from 'lucide-react';
import { currentLocale, uiText as t } from '../../i18n';
import { newId } from '../../ui/newId';
import { workspaceApi as api, workspaceError } from '../../api/workspace';
import { type Controls, type Navigation, type Schedule, type State, status, stamp, timeZone } from './model';
import { Choice, CollectionHeader, End, SearchBox, useList } from './lists';
import { TooltipButton } from '../../ui/TooltipButton';
import { ProjectLabel } from '../../ui/ProjectLabel';

const week = [1, 2, 3, 4, 5, 6, 7];
const weekdays = week.slice(0, 5);
// Keep a retry bound to the original commit when the reply was lost.
function useScheduleWrite() {
  const attempt = useRef<{ key: string; body: string }>(undefined);
  return async (route: string, payload: Record<string, unknown>) => {
    const body = JSON.stringify(payload);
    if (attempt.current?.body !== body) attempt.current = { body, key: newId() };
    const receipt = await api<{ operation_id?: string }>(route, {
      ...payload,
      idempotencyKey: attempt.current.key,
    });
    if (receipt.operation_id) throw Error(t('operationUnknown', { id: receipt.operation_id }));
    attempt.current = undefined;
  };
}
const weekday = (day: number) =>
  new Date(2026, 5, day).toLocaleDateString(currentLocale(), { weekday: 'short' });
function frequency(days: number[]) {
  const key = days.join(',');
  return key === week.join(',')
    ? t('botEveryDay')
    : key === weekdays.join(',')
      ? t('botWeekdays')
      : days.map(weekday).join(' · ');
}

function Toggle({ item, nav }: { item: Schedule; nav: Navigation }) {
  const write = useScheduleWrite();
  const [busy, set] = useState(false);
  const [error, fail] = useState('');
  async function save(enabled: boolean) {
    set(true);
    fail('');
    try {
      await write('botSaveSchedule', { id: item.id, enabled, updated: item.updated });
      nav.refresh();
    } catch (e) {
      fail(workspaceError(e));
    } finally {
      set(false);
    }
  }
  return (
    <div className="bot-toggle">
      {error && (
        <button onClick={() => void save(!item.enabled)} title={error} aria-label={t('retry')}>
          <CircleAlert size={15} />
        </button>
      )}
      <Switch.Root
        className="topic-switch"
        checked={item.enabled}
        disabled={busy}
        aria-label={item.name}
        onCheckedChange={save}
      >
        <Switch.Thumb>{busy && <LoaderCircle size={12} className="spin" />}</Switch.Thumb>
      </Switch.Root>
    </div>
  );
}

export function NewSchedule({ nav }: { nav: Navigation }) {
  return (
    <TooltipButton
      className="bot-icon"
      label={t('botNewSchedule')}
      onClick={() => nav.inspect({ kind: 'editor' })}
    >
      <Plus size={18} />
    </TooltipButton>
  );
}

export function Schedules({ controls: { nav, revision } }: { controls: Controls }) {
  const [q, search] = useState('');
  const list = useList<Schedule>('botSchedules', q ? { q } : {}, revision);
  return (
    <>
      <CollectionHeader nav={nav} title={t('botSchedules')} action={<NewSchedule nav={nav} />}>
        {(q || list.items.length > 7) && <SearchBox q={q} set={search} placeholder={t('botFindJob')} />}
      </CollectionHeader>
      {[true, false].map((enabled) => {
        const rows = list.items.filter((s) => s.enabled === enabled);
        return rows.length ? (
          <section key={String(enabled)} className="bot-section">
            <h3>{enabled ? t('botUpcoming') : t('botPaused')}</h3>
            {rows.map((item) => (
              <div key={item.id} className="bot-schedule">
                <button className="bot-record" onClick={() => nav.inspect({ kind: 'schedule', id: item.id })}>
                  <CalendarClock size={17} />
                  <span>
                    <strong>{item.name}</strong>
                    <small className="bot-metadata">
                      <ProjectLabel name={item.projectName} />
                      <span>{enabled ? stamp(item.next, item.zone) : frequency(item.days) + ' ' + item.time}</span>
                    </small>
                  </span>
                </button>
                <Toggle item={item} nav={nav} />
              </div>
            ))}
          </section>
        ) : null;
      })}
      <End list={list} />
      {!list.loading && !list.items.length && !q && (
        <button className="bot-primary" onClick={() => nav.inspect({ kind: 'editor' })}>
          <Plus size={16} />
          {t('botNewSchedule')}
        </button>
      )}
    </>
  );
}

type Run = { id: string; at: number; state: State; file?: string; result?: string };
export function ScheduleDetail({ id, controls, back }: { id: string; controls: Controls; back: () => void }) {
  const write = useScheduleWrite();
  const { nav, revision } = controls;
  const [item, set] = useState<Schedule>(),
    [busy, wait] = useState(false),
    [confirm, ask] = useState(false);
  const [error, fail] = useState('');
  const history = useList<Run>('botRuns', { id }, revision);
  useEffect(() => {
    let active = true;
    void api<Schedule>('botSchedule', { id }).then(
      (r) => {
        if (active) {
          set(r);
          fail('');
        }
      },
      (e) => {
        if (active) fail(workspaceError(e));
      },
    );
    return () => {
      active = false;
    };
  }, [id, revision]);
  async function run() {
    wait(true);
    try {
      await write('botRun', { id });
      nav.refresh();
      nav.latest();
    } catch (e) {
      fail(workspaceError(e));
    } finally {
      wait(false);
    }
  }
  async function remove() {
    wait(true);
    try {
      await api('botDeleteSchedule', { id });
      nav.refresh();
      back();
    } catch (e) {
      fail(workspaceError(e));
    } finally {
      wait(false);
    }
  }
  if (!item) return error ? <p className="bot-empty">{error}</p> : <LoaderCircle className="spin" size={17} />;
  return (
    <>
      <div className="bot-section-heading">
        <h2>{item.name}</h2>
        <Toggle item={item} nav={nav} />
      </div>
      <p className="bot-next">
        {item.enabled ? t('botNext') + ' · ' + stamp(item.next, item.zone) : t('botPaused')}
      </p>
      <section className="bot-section">
        <div className="bot-line">
          <CalendarClock size={16} />
          <span>
            {frequency(item.days)} {item.time}
          </span>
          <small>{item.zone}</small>
        </div>
        <div className="bot-line">
          <ProjectLabel name={item.projectName} />
        </div>
        <p className="bot-prose">{item.prompt}</p>
        <div className="bot-links">
          <button className="bot-secondary" onClick={() => nav.inspect({ kind: 'editor', schedule: item })}>
            <Pencil size={15} />
            {t('botEditSchedule')}
          </button>
          <button className="bot-secondary" onClick={run} disabled={busy || item.busy}>
            {busy ? <LoaderCircle className="spin" size={15} /> : <Play size={15} />}
            {item.busy ? t('botWorking') : t('botRun')}
          </button>
        </div>
        {error && <p role="alert">{error}</p>}
      </section>
      <section className="bot-section">
        <h3>{t('botRuns')}</h3>
        {history.items.map((r) => (
          <button
            key={r.id}
            className="bot-record"
            data-state={r.state}
            onClick={() =>
              r.file && r.state === 'idle'
                ? nav.inspect({ kind: 'file', id: r.file })
                : nav.jump(r.result || r.id)
            }
          >
            {r.state === 'idle' ? (
              <CircleCheck size={15} />
            ) : r.state === 'running' ? (
              <LoaderCircle className="spin" size={15} />
            ) : (
              <CircleAlert size={15} />
            )}
            <span>
              <small>{stamp(r.at, item.zone)}</small>
              <strong>
                {r.file && <FileText size={14} />} {status(r.state)}
              </strong>
            </span>
            <ChevronRight size={15} />
          </button>
        ))}
        <End list={history} />
      </section>
      <div className="bot-links">
        {confirm && (
          <button className="bot-secondary" onClick={() => ask(false)}>
            {t('cancelEdit')}
          </button>
        )}
        <button
          className="bot-secondary bot-remove"
          disabled={busy}
          onClick={() => (confirm ? remove() : ask(true))}
        >
          <Trash2 size={15} />
          {confirm ? t('botConfirmDelete') : t('delete')}
        </button>
      </div>
    </>
  );
}

export function ScheduleForm({
  item,
  controls,
  back,
}: {
  item?: Schedule;
  controls: Controls;
  back: () => void;
}) {
  const write = useScheduleWrite();
  const { nav, workspace, agent } = controls;
  const [name, setName] = useState(item?.name || ''),
    [prompt, setPrompt] = useState(item?.prompt || '');
  const [project, choose] = useState(item ? item.project || '' : (!workspace.host && workspace.project) || '');
  const [days, pick] = useState(item?.days || weekdays),
    [time, setTime] = useState(item?.time || '09:00');
  const [zone, setZone] = useState(item?.zone || timeZone());
  const [next, setNext] = useState(0),
    [error, fail] = useState(''),
    [busy, wait] = useState(false);
  const [zones] = useState(() => [
    ...new Set([zone, timeZone(), 'UTC', ...(Intl.supportedValuesOf?.('timeZone') || [])]),
  ]);
  const dayList = days.join(',');
  const preset = dayList === week.join(',') ? 'daily' : dayList === weekdays.join(',') ? 'work' : 'custom';
  const [custom, show] = useState(preset === 'custom');
  useEffect(() => {
    let active = true;
    setNext(0);
    fail('');
    if (!dayList || !time || !zone) return;
    const timer = setTimeout(
      () =>
        void api<{ next: number }>('botNext', { days: dayList, time, zone }).then(
          (r) => {
            if (active) setNext(r.next);
          },
          (e) => {
            if (active) fail(workspaceError(e));
          },
        ),
      100,
    );
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [dayList, time, zone]);
  async function save() {
    wait(true);
    fail('');
    try {
      await write('botSaveSchedule', {
        ...agent,
        id: item?.id,
        updated: item?.updated,
        space: workspace.space,
        project: project || null,
        name,
        prompt,
        time,
        days,
        zone,
      });
      nav.refresh();
      back();
    } catch (e) {
      fail(workspaceError(e));
    } finally {
      wait(false);
    }
  }
  return (
    <form
      className="bot-editor"
      onSubmit={(e) => {
        e.preventDefault();
        void save();
      }}
    >
      <h2>{item ? t('botEditSchedule') : t('botNewSchedule')}</h2>
      <label>
        {t('botName')}
        <input required maxLength={120} value={name} onChange={(e) => setName(e.target.value)} />
      </label>
      <div>
        <span>{t('project')}</span>
        <Choice
          label={t('project')}
          value={project}
          onChange={choose}
          items={[['', t('allProjects')], ...workspace.projects.map((p) => [p.id, p.name] as [string, string])]}
        />
      </div>
      <div>
        <div className="bot-section-heading">
          <span>{t('botWhen')}</span>
          <Choice label={t('botZone')} value={zone} onChange={setZone} items={zones.map((z) => [z, z])} />
        </div>
        <div className="bot-links">
          <Choice
            label={t('botRepeat')}
            value={custom ? 'custom' : preset}
            onChange={(s) => {
              show(s === 'custom');
              if (s !== 'custom') pick(s === 'daily' ? week : weekdays);
            }}
            items={[
              ['work', t('botWeekdays')],
              ['daily', t('botEveryDay')],
              ['custom', t('botCustom')],
            ]}
          />
          <input
            type="time"
            aria-label={t('botWhen')}
            required
            value={time}
            onChange={(e) => setTime(e.target.value)}
          />
        </div>
        {custom && (
          <div className="bot-days">
            {week.map((d) => (
              <button
                key={d}
                type="button"
                aria-pressed={days.includes(d)}
                onClick={() =>
                  pick((prev) => (prev.includes(d) ? prev.filter((n) => n !== d) : [...prev, d].sort()))
                }
              >
                {weekday(d)}
              </button>
            ))}
          </div>
        )}
      </div>
      <label>
        {t('botPrompt')}
        <textarea required rows={6} value={prompt} onChange={(e) => setPrompt(e.target.value)} />
      </label>
      <span className="bot-line">
        <CalendarClock size={16} />
        {t('botNext')} · {next ? stamp(next, zone) : '—'}
      </span>
      {error && <p role="alert">{error}</p>}
      <div className="bot-links">
        <button type="button" className="bot-secondary" disabled={busy} onClick={back}>
          {t('cancelEdit')}
        </button>
        <button
          type="submit"
          className="bot-primary"
          disabled={!name.trim() || !prompt.trim() || busy || !next}
        >
          {busy ? <LoaderCircle size={16} className="spin" /> : t('save')}
        </button>
      </div>
    </form>
  );
}
