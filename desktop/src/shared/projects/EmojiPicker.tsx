import { Popover } from '@base-ui/react/popover';
import React, { useMemo, useRef, useState } from 'react';
import { icons, translations, groups as categoriesByLocale } from 'cala:emoji';
import type { Appearance } from '../../useAppearance';

const categories = ['🙂', '👋', '🧑‍🦰', '🌿', '🍋', '⛵', '🎯', '💡', '🔣', '🏳️'];

type Emoji = { icon: string; group: number; label: string; search: string };
let recent: { locale: Appearance['locale']; rows: Emoji[] } | undefined;
function emojiCatalog(locale: Appearance['locale']) {
  if (recent?.locale === locale) return recent.rows;
  const base: [string, number, string, string][] = JSON.parse(icons);
  const local: ([string, string] | null)[] = JSON.parse(translations[locale] ?? '[]');
  const rows = base.map(([icon, group, label, tags], i) => ({
    icon,
    group,
    label: local[i]?.[0] ?? label,
    search: [icon, label, local[i]?.[0], tags, local[i]?.[1]].join(' ').toLowerCase(),
  }));
  recent = { locale, rows };
  return rows;
}
const pageSize = 96;

export function EmojiPicker({
  value,
  disabled,
  label,
  onChange,
  locale,
  t,
}: {
  value: string;
  disabled?: boolean;
  label: string;
  onChange: (icon: string) => void;
  locale: Appearance['locale'];
  t: Appearance['t'];
}) {
  const [open, setOpen] = useState(false);
  const trigger = useRef<HTMLButtonElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const results = useRef<HTMLDivElement>(null);
  const [category, setCategory] = useState(0);
  const [query, setQuery] = useState('');
  const [limit, setLimit] = useState(pageSize);
  const term = query.trim().toLowerCase();
  const catalog = useMemo(() => (open ? emojiCatalog(locale) : []), [open, locale]);
  const matches = useMemo(
    () => catalog.filter((item) => (term ? item.search.includes(term) : item.group === category)),
    [catalog, term, category],
  );
  const groups = categoriesByLocale[locale];
  function resetPage() {
    setLimit(pageSize);
    results.current?.scrollTo(0, 0);
  }
  function loadNearBottom(event: React.UIEvent<HTMLDivElement>) {
    const { scrollHeight, scrollTop, clientHeight } = event.currentTarget;
    if (limit < matches.length && scrollHeight - scrollTop - clientHeight <= 64) {
      setLimit(Math.min(limit + pageSize, matches.length));
    }
  }
  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger disabled={disabled} ref={trigger} className="emoji-trigger" aria-label={label} title={label}>
        {value}
      </Popover.Trigger>
      <Popover.Portal container={document.querySelector('.workspace-app')}>
        <Popover.Positioner className="base-positioner" align="start" sideOffset={6} collisionPadding={12}>
          <Popover.Popup
            ref={panel}
            className="emoji-panel base-popup"
            aria-label={label}
            initialFocus={() => panel.current?.querySelector('input') || true}
          >
            <input
              type="search"
              aria-label={t('emojiSearch')}
              placeholder={t('emojiSearch')}
              value={query}
              onKeyDown={(e) => {
                if (e.key === 'Enter') e.preventDefault();
              }}
              onChange={(e) => {
                setQuery(e.target.value);
                resetPage();
              }}
            />
            <div className="emoji-categories">
              {groups.map((group) => (
                <button
                  key={group.order}
                  type="button"
                  title={group.message}
                  aria-label={group.message}
                  aria-pressed={!term && category === group.order}
                  onClick={() => {
                    setCategory(group.order);
                    setQuery('');
                    resetPage();
                  }}
                >
                  {categories[group.order]}
                </button>
              ))}
            </div>
            <div className="emoji-results" ref={results} onScroll={loadNearBottom}>
              <div className="emoji-grid">
                {matches.slice(0, limit).map((item) => (
                  <button
                    type="button"
                    key={item.icon}
                    title={item.label}
                    aria-pressed={value === item.icon}
                    onClick={() => {
                      onChange(item.icon);
                      setOpen(false);
                    }}
                  >
                    {item.icon}
                  </button>
                ))}
              </div>
              {!matches.length && <p>{t('emojiEmpty')}</p>}
            </div>
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}
