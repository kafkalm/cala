import React, { memo, useMemo, useRef, useState } from 'react';
import { Tooltip } from '@base-ui/react/tooltip';
import { uiText } from '../../i18n';
import { shiftDay, type ActivityDay } from './tokenActivity';

type Props = {
  locale: string;
  monthLabel: (date: Date, locale: string) => string;
  weekday: 'short' | 'narrow';
  days: ActivityDay[];
  selected: number;
  onSelect: (day: number) => void;
  peak: number | null;
  loading: boolean;
  disabled: boolean;
};

function labels(locale: string) {
  const date = new Intl.DateTimeFormat(locale, { year: 'numeric', month: 'long', day: 'numeric' }).format;
  const number = new Intl.NumberFormat(locale).format;
  const unit = uiText('tokenUnit');
  return { date, tokens: (n: number | null) => (n == null ? '—' : number(n)) + ' ' + unit };
}

const Day = memo(function Day({
  tooltip,
  item,
  short,
  level,
  selected,
  focused,
  disabled,
  format,
  onFocus,
  onSelect,
}: {
  tooltip: Tooltip.Handle<ActivityDay>;
  item: ActivityDay;
  short: boolean;
  level: number | 'loading';
  selected: boolean;
  focused: boolean;
  disabled: boolean;
  format: ReturnType<typeof labels>;
  onFocus: (at: number) => void;
  onSelect: (at: number) => void;
}) {
  const at = item.from_ms;
  return (
    <div role="gridcell" aria-selected={selected}>
      <Tooltip.Trigger
        handle={tooltip}
        payload={item}
        render={<button type="button" disabled={disabled} />}
        className="token-day"
        data-day={at}
        data-level={level}
        data-selected={selected}
        disabled={disabled}
        tabIndex={focused ? 0 : -1}
        aria-label={format.date(at) + ' · ' + format.tokens(item.total_tokens)}
        onFocus={() => onFocus(at)}
        onClick={() => onSelect(at)}
      >
        {short && new Date(at).getDate()}
      </Tooltip.Trigger>
    </div>
  );
});

// One tooltip for the entire calendar. Focusing a different date only
// changes the old and new cells, even with a leap year's worth of days.
export const ActivityCalendar = memo(function ActivityCalendar({
  locale,
  monthLabel,
  weekday,
  days,
  selected,
  onSelect,
  peak,
  loading,
  disabled,
}: Props) {
  const period = { from: days[0].from_ms, to: days[days.length - 1].from_ms };
  const [focused, setFocused] = useState(selected);
  const [tooltip] = useState(() => Tooltip.createHandle<ActivityDay>());
  const format = useMemo(() => labels(locale), [locale]);
  const firstWeekday = (new Date(period.from).getDay() + 6) % 7;
  const weeks = Math.ceil((days.length + firstWeekday) / 7);
  const short = days.length <= 42;
  const months = short
    ? []
    : days.flatMap(({ from_ms }, index) => {
        const date = new Date(from_ms);
        if (index !== 0 && date.getDate() !== 1) return [];
        if (index === 0 && date.getDate() > 14) return [];
        const column = Math.floor((index + firstWeekday) / 7) + 1;
        if (column > weeks - 1) return [];
        const label = monthLabel(date, locale);
        return [{ label, column }];
      });
  const weekdays = Array.from({ length: 7 }, (_, day) =>
    new Date(2024, 0, 1 + day).toLocaleDateString(locale, { weekday }),
  );
  function level(tokens: number | null) {
    return tokens ? Math.ceil((tokens / (peak || 1)) * 4) : 0;
  }
  function navigate(event: React.KeyboardEvent<HTMLDivElement>) {
    if (
      event.altKey ||
      event.ctrlKey ||
      event.metaKey ||
      event.shiftKey ||
      !['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown'].includes(event.key)
    )
      return;
    const origin = event.target as HTMLElement;
    if (!origin.matches('button[data-day]')) return;
    const horizontal = event.key === 'ArrowLeft' || event.key === 'ArrowRight';
    const offset = horizontal === short ? 1 : 7;
    const delta = event.key === 'ArrowLeft' || event.key === 'ArrowUp' ? -offset : offset;
    const at = shiftDay(Number(origin.dataset.day), delta);
    const next = event.currentTarget.querySelector<HTMLButtonElement>(
      'button[data-day="' + at + '"]:enabled',
    );
    if (!next) return;
    event.preventDefault();
    setFocused(Number(next.dataset.day));
    next.focus();
    next.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  }
  const calendarScroll = useRef<HTMLDivElement>(null);
  React.useLayoutEffect(() => {
    const scroll = calendarScroll.current;
    if (scroll) scroll.scrollLeft = scroll.scrollWidth;
  }, [period.from, period.to]);
  return (
    <div className="token-calendar-scroll" ref={calendarScroll}>
      <div className="token-calendar" data-short={short} style={{ '--weeks': weeks } as React.CSSProperties}>
        {short ? (
          <>
            <div className="token-period-title">
              {new Intl.DateTimeFormat(locale, { day: 'numeric', month: 'short' }).formatRange(
                period.from,
                period.to,
              )}
            </div>
            <div className="token-week-head" aria-hidden="true">
              {weekdays.map((name, i) => (
                <span key={i}>{name}</span>
              ))}
            </div>
          </>
        ) : (
          <>
            <div className="token-months">
              {months.map((month) => (
                <span key={month.column} style={{ gridColumnStart: month.column }}>
                  {month.label}
                </span>
              ))}
            </div>
            <div className="token-weekdays" aria-hidden="true">
              {weekdays.map((name, i) => (
                <span key={i}>{name}</span>
              ))}
            </div>
          </>
        )}
        <Tooltip.Provider delay={180}>
          <div
            className="token-grid"
            role="grid"
            aria-label={uiText('dailyTokenActivity')}
            onKeyDown={navigate}
          >
            {Array.from({ length: short ? weeks : 7 }, (_, row) => (
              <div role="row" key={row} className="token-grid-row">
                {Array.from({ length: short ? 7 : weeks }, (_, col) => {
                  const item = days[(short ? row * 7 + col : col * 7 + row) - firstWeekday];
                  if (!item) return <span role="gridcell" key={col} />;
                  const isSelected = item.from_ms === selected;
                  return (
                    <Day
                      key={col}
                      tooltip={tooltip}
                      item={item}
                      short={short}
                      level={loading ? 'loading' : level(item.total_tokens)}
                      selected={isSelected}
                      focused={item.from_ms === focused}
                      disabled={disabled}
                      format={format}
                      onFocus={setFocused}
                      onSelect={onSelect}
                    />
                  );
                })}
              </div>
            ))}
          </div>
          <Tooltip.Root handle={tooltip}>
            {({ payload }) =>
              payload && (
                <Tooltip.Portal container={document.querySelector('.workspace-app')}>
                  <Tooltip.Positioner sideOffset={8} data-slot="token-tooltip-positioner">
                    <Tooltip.Popup className="token-tooltip">
                      {format.date(payload.from_ms)}
                      <strong>{format.tokens(payload.total_tokens)}</strong>
                    </Tooltip.Popup>
                  </Tooltip.Positioner>
                </Tooltip.Portal>
              )
            }
          </Tooltip.Root>
        </Tooltip.Provider>
      </div>
    </div>
  );
});
