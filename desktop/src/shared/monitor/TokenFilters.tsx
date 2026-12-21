import React, { useRef, useState } from 'react';
import { CalendarDays, Check, ChevronDown, ChevronLeft, ChevronRight, Folder, LayoutGrid, Search } from 'lucide-react';
import { currentLocale, uiText } from '../../i18n';
import { workspaceRef } from '../../api/workspaceSnapshot';
import { presets, presetPeriod, shiftDay, type Period } from './tokenActivity';

export type StatisticsProject = { id: string; name: string; deviceName?: string };
export type FilterProps = {
  projects: StatisticsProject[];
  scope: string;
  onScope: (scope: string) => void;
  today: number;
  period: Period;
  onPeriod: (period: Period) => void;
};

export type PickerProps = {
  label: string;
  value: string;
  icon: React.ReactNode;
  children: (close: () => void) => React.ReactNode;
};
export function filterTrigger({ icon, value, label }: PickerProps) {
  return {
    className: 'token-filter',
    title: value,
    'aria-label': label + ' · ' + value,
    children: (
      <>
        {icon}
        <span>{value}</span>
        <ChevronDown size={14} />
      </>
    ),
  };
}
function ProjectSearch({ projects, scope, onScope }: Pick<FilterProps, 'projects' | 'scope' | 'onScope'>) {
  const [query, setQuery] = useState('');
  const search = query.trim().toLowerCase();
  const rows = [{ id: 'ALL', name: uiText('allProjects'), deviceName: '' }, ...projects]
    .map((project) => {
      const host = workspaceRef(project.id).hostId;
      return { ...project, device: project.deviceName || (host ? host.slice(0, 8) : '') };
    })
    .filter((p) => (p.name + ' ' + p.device).toLowerCase().includes(search));
  return (
    <div className="token-project-search">
      <label>
        <Search size={16} />
        <input
          type="search"
          placeholder={uiText('projectDeviceSearch')}
          aria-label={uiText('projectDeviceSearch')}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={(e) => {
            if (e.nativeEvent.isComposing) return;
            if (e.key === 'Enter' && rows.length === 1) onScope(rows[0].id);
            if (e.key === 'ArrowDown') {
              e.preventDefault();
              e.currentTarget.closest('.token-project-search')?.querySelector('button')?.focus();
            }
          }}
        />
      </label>
      <div
        className="token-options"
        key={search}
        onKeyDown={(e) => {
          if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
          e.preventDefault();
          const row = e.target as HTMLElement;
          const next =
            e.key === 'ArrowDown'
              ? row.nextElementSibling
              : row.previousElementSibling || row.closest('.token-project-search')?.querySelector('input');
          if (next instanceof HTMLElement) next.focus();
        }}
      >
        {rows.map((p) => (
          <button key={p.id} aria-pressed={scope === p.id} onClick={() => onScope(p.id)}>
            {p.id === 'ALL' ? <LayoutGrid size={16} /> : <Folder size={16} />}
            <span>
              {p.name}
              {p.device && <small>{p.device}</small>}
            </span>
            {scope === p.id && <Check size={17} />}
          </button>
        ))}
        {!rows.length && <p role="status">{uiText('noMatchingProjects')}</p>}
      </div>
    </div>
  );
}

function monthStart(at: number, offset = 0) {
  const date = new Date(at);
  return +new Date(date.getFullYear(), date.getMonth() + offset, 1);
}
function rangeLabel({ from, to }: Period, omitYear = false) {
  const formatter = new Intl.DateTimeFormat(currentLocale(), {
    year: omitYear ? undefined : 'numeric',
    month: 'numeric',
    day: 'numeric',
  });
  return formatter.formatRange(from, to);
}

function DatePicker({
  monthsShown,
  today,
  period,
  onPeriod,
  close,
}: Pick<FilterProps, 'today' | 'period' | 'onPeriod'> & { monthsShown: 1 | 2; close: () => void }) {
  const [draft, setDraft] = useState(period),
    [pickingEnd, setPickingEnd] = useState(false);
  const [endMonth, setEndMonth] = useState(monthStart(period.to));
  const [focus, setFocus] = useState(period.to);
  const months = Array.from({ length: monthsShown }, (_, index) => monthStart(endMonth, index - monthsShown + 1));
  const grid = useRef<HTMLDivElement>(null);
  const locale = currentLocale();
  const label = new Intl.DateTimeFormat(locale, { dateStyle: 'long' });
  const weekday = new Intl.DateTimeFormat(locale, { weekday: 'narrow' });
  const earliest = pickingEnd ? shiftDay(draft.from, -365) : -Infinity;
  const latest = pickingEnd ? Math.min(shiftDay(draft.from, 365), today) : today;
  function moveMonth(offset: number) {
    const month = monthStart(endMonth, offset);
    setEndMonth(month);
    setFocus(Math.max(earliest, month));
  }
  function select(at: number) {
    if (!pickingEnd) setDraft({ preset: 'customRange', from: at, to: at });
    else setDraft({ preset: 'customRange', from: Math.min(draft.from, at), to: Math.max(draft.from, at) });
    setFocus(at);
    setPickingEnd(!pickingEnd);
  }
  function navigate(e: React.KeyboardEvent, at: number) {
    const delta = ({ ArrowLeft: -1, ArrowRight: 1, ArrowUp: -7, ArrowDown: 7 } as Record<string, number>)[e.key];
    if (!delta) return;
    e.preventDefault();
    const next = shiftDay(at, delta);
    if (next < earliest || next > latest) return;
    if (next < months[0]) moveMonth(-1);
    if (next >= monthStart(endMonth, 1)) moveMonth(1);
    setFocus(next);
    requestAnimationFrame(() => grid.current?.querySelector<HTMLButtonElement>('button[tabindex="0"]')?.focus());
  }
  return (
    <div className="token-range">
      <div className="token-presets">
        {presets.map((key) => (
          <button
            key={key}
            aria-pressed={draft.preset === key}
            onClick={() => {
              const value = presetPeriod(key, today);
              setDraft(value);
              setPickingEnd(false);
              setEndMonth(monthStart(value.to));
              setFocus(value.to);
            }}
          >
            {uiText(key)}
            {draft.preset === key && <Check size={14} />}
          </button>
        ))}
        <button
          aria-pressed={draft.preset === 'customRange'}
          onClick={() => {
            setDraft({ ...draft, preset: 'customRange' });
            setPickingEnd(false);
            grid.current?.querySelector<HTMLButtonElement>('button[tabindex="0"]')?.focus();
          }}
        >
          {uiText('customRange')}
          {draft.preset === 'customRange' && <Check size={14} />}
        </button>
      </div>
      <div ref={grid} className="token-month-picker">
        <button
          className="token-prev"
          aria-label={uiText('previousMonth')}
          disabled={months[0] <= earliest}
          onClick={() => moveMonth(-1)}
        >
          <ChevronLeft size={16} />
        </button>
        {months.map((month) => {
          const start = (new Date(month).getDay() + 6) % 7;
          const count = new Date(monthStart(month, 1) - 1).getDate();
          return (
            <div className="token-month" key={month}>
              <strong>{new Date(month).toLocaleDateString(locale, { month: 'long', year: 'numeric' })}</strong>
              {Array.from({ length: 7 }, (_, i) => (
                <span key={i}>{weekday.format(+new Date(2024, 0, i + 1))}</span>
              ))}
              {Array.from({ length: count }, (_, i) => {
                const at = shiftDay(month, i),
                  edge = at === draft.from || at === draft.to;
                return (
                  <button
                    key={at}
                    style={!i ? { gridColumnStart: start + 1 } : undefined}
                    aria-label={label.format(at)}
                    disabled={at < earliest || at > latest}
                    aria-pressed={at >= draft.from && at <= draft.to}
                    data-edge={edge}
                    tabIndex={focus === at ? 0 : -1}
                    onKeyDown={(e) => navigate(e, at)}
                    onClick={() => select(at)}
                  >
                    {i + 1}
                  </button>
                );
              })}
            </div>
          );
        })}
        <button
          className="token-next"
          aria-label={uiText('nextMonth')}
          disabled={endMonth >= monthStart(latest)}
          onClick={() => moveMonth(1)}
        >
          <ChevronRight size={16} />
        </button>
      </div>
      <footer>
        <span aria-live="polite">
          {rangeLabel(draft)}
          {pickingEnd && ' – …'}
        </span>
        <button className="settings-button settings-cancel" onClick={close}>
          {uiText('cancelEdit')}
        </button>
        <button className="settings-button settings-primary" onClick={() => onPeriod(draft)}>
          {uiText('applyRange')}
        </button>
      </footer>
    </div>
  );
}

export function TokenFilters({
  picker: Filter,
  monthsShown,
  shortenCurrentYear,
  projects,
  scope,
  onScope,
  today,
  period,
  onPeriod,
}: FilterProps & {
  picker: React.ComponentType<PickerProps>;
  monthsShown: 1 | 2;
  shortenCurrentYear?: boolean;
}) {
  const current = projects.find((p) => p.id === scope);
  const duplicate = current && projects.some((p) => p.id !== current.id && p.name === current.name);
  const device = current && (current.deviceName || workspaceRef(current.id).hostId.slice(0, 8));
  return (
    <div className="token-filters">
      <Filter
        label={uiText('project')}
        value={current ? current.name + (duplicate && device ? ' · ' + device : '') : uiText('allProjects')}
        icon={current ? <Folder size={16} /> : <LayoutGrid size={16} />}
      >
        {(close) => (
          <ProjectSearch
            {...{ projects, scope }}
            onScope={(id) => {
              onScope(id);
              close();
            }}
          />
        )}
      </Filter>
      <Filter
        label={uiText('dateRange')}
        value={
          period.preset === 'customRange'
            ? rangeLabel(
                period,
                shortenCurrentYear && new Date(period.from).getFullYear() === new Date(today).getFullYear(),
              )
            : uiText(period.preset)
        }
        icon={<CalendarDays size={16} />}
      >
        {(close) => (
          <DatePicker
            {...{ today, monthsShown, period, close }}
            onPeriod={(value) => {
              onPeriod(value);
              close();
            }}
          />
        )}
      </Filter>
    </div>
  );
}
