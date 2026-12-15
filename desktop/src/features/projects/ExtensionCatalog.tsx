import React, { useEffect, useRef, useState } from 'react';
import { Menu } from '@base-ui/react/menu';
import { ArrowUpDown, Check, Search, SlidersHorizontal, X } from 'lucide-react';
import { uiText as t } from '../../i18n';
import {
  browseExtensions,
  type ExtensionSetting,
  type ExtensionSource,
  type ExtensionState,
} from '../topics/cardExtensionModel';

function FilterOptions<T extends string>({
  title,
  value,
  change,
  options,
}: {
  title: string;
  value: T;
  change: (value: T) => void;
  options: Record<T, string>;
}) {
  return (
    <Menu.RadioGroup aria-label={title} value={value} onValueChange={(next) => change(next as T)}>
      <div className="extension-filter-title">{title}</div>
      {(Object.keys(options) as T[]).map((key) => (
        <Menu.RadioItem key={key} value={key} closeOnClick={false} nativeButton render={<button type="button" />}>
          <span className="choice-menu-label">{options[key]}</span>
          <Menu.RadioItemIndicator>
            <Check size={15} />
          </Menu.RadioItemIndicator>
        </Menu.RadioItem>
      ))}
    </Menu.RadioGroup>
  );
}

type Props = {
  rows: ExtensionSetting[];
  preview: React.ReactNode;
  renderList: (rows: ExtensionSetting[], reorder: boolean) => React.ReactNode;
};
const pageSize = 40;
export function ExtensionCatalog({ rows, preview, renderList }: Props) {
  const [query, setQuery] = useState('');
  const [source, setSource] = useState<ExtensionSource>('all');
  const [state, setState] = useState<ExtensionState>('all');
  const [ordering, setOrdering] = useState(false);
  const [limit, setLimit] = useState(pageSize);
  const catalog = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLInputElement>(null);
  const more = useRef<HTMLDivElement>(null);
  const previous = useRef(rows.length);
  const reveal = useRef<string>('');
  const deferred = React.useDeferredValue(query);
  const search = query && rows.length > pageSize ? deferred : query;
  const { builtin, community } = React.useMemo(
    () => browseExtensions(rows, search, source, state),
    [rows, search, source, state],
  );
  const filters = Number(source !== 'all') + Number(state !== 'all');
  const hasMore = !ordering && limit < community.length;
  // When filtering a scrolled page, reserve just the remaining viewport below
  // the toolbar. Shrinking to one match must not move the search field or menu.
  function startBrowsing() {
    const node = catalog.current;
    const page = node?.closest<HTMLElement>('.project-settings-page');
    const viewport = page?.closest<HTMLElement>('.settings-content');
    if (node && page && viewport) {
      const bounds = viewport.getBoundingClientRect();
      const top = bounds.top + parseFloat(getComputedStyle(viewport).paddingTop);
      const offset = node.getBoundingClientRect().top - top;
      if (offset < 0) viewport.scrollTop += offset;
      page.style.minHeight = Math.ceil(bounds.bottom - page.getBoundingClientRect().top) + 'px';
    }
    setLimit(pageSize);
  }
  useEffect(() => {
    const page = catalog.current?.closest<HTMLElement>('.project-settings-page');
    return () => {
      page?.style.removeProperty('min-height');
    };
  }, []);
  function reset() {
    setSource('all');
    setState('all');
    setQuery('');
    setLimit(pageSize);
  }

  useEffect(() => {
    if (!more.current) return;
    const observer = new IntersectionObserver(
      ([entry]) => {
        if (entry.isIntersecting) setLimit((n) => n + pageSize);
      },
      { rootMargin: '240px' },
    );
    observer.observe(more.current);
    return () => observer.disconnect();
  }, [hasMore, limit]);

  // Installation appends a disabled row in project order. Locate it by ID in the sorted view.
  React.useLayoutEffect(() => {
    if (rows.length > previous.current) {
      const added = rows[rows.length - 1];
      reveal.current = added.id;
      if (!ordering) {
        const index = community.indexOf(added);
        if (index < 0) reset();
        const position = index < 0 ? browseExtensions(rows, '', 'all', 'all').community.indexOf(added) : index;
        setLimit(Math.max(pageSize, position + 1));
      }
    }
    previous.current = rows.length;
    if (!reveal.current) return;
    const target = catalog.current?.querySelector<HTMLElement>('[data-id="' + CSS.escape(reveal.current) + '"]');
    if (target) {
      target.scrollIntoView({ block: 'nearest' });
      reveal.current = '';
    }
  });

  return (
    <div
      className="extension-catalog"
      aria-busy={search !== query}
      ref={catalog}
      onClickCapture={(event) => {
        if (ordering || state === 'all') return;
        const row = (event.target as HTMLElement).closest('.topic-switch')?.closest('.extension-setting');
        if (!row) return;
        const adjacent = row.nextElementSibling || row.previousElementSibling;
        const next = adjacent?.querySelector<HTMLButtonElement>('.topic-switch:enabled') || input.current;
        requestAnimationFrame(() => {
          if (!row.isConnected && document.activeElement === document.body) next?.focus();
        });
      }}
    >
      <div className="extension-catalog-header">
        {preview}
        <div className="extension-tools">
          {ordering ? (
            <strong>{t('extensionReorder')}</strong>
          ) : (
            <>
              <label className="extension-query">
                <Search size={15} />
                <input
                  ref={input}
                  type="search"
                  aria-label={t('extensionSearch')}
                  placeholder={t('extensionSearch')}
                  value={query}
                  onChange={(e) => {
                    startBrowsing();
                    setQuery(e.target.value);
                  }}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter' && !e.nativeEvent.isComposing) e.preventDefault();
                  }}
                />
                {query && (
                  <button
                    type="button"
                    aria-label={t('clear')}
                    onClick={() => {
                      setQuery('');
                      setLimit(pageSize);
                      input.current?.focus();
                    }}
                  >
                    <X size={14} />
                  </button>
                )}
              </label>
              <Menu.Root>
                <Menu.Trigger
                  className="extension-filter"
                  data-active={filters > 0 || undefined}
                  aria-label={t('extensionFilter')}
                >
                  <SlidersHorizontal size={15} />
                  <span>{t('extensionFilter')}</span>
                  {filters > 0 && <b>{filters}</b>}
                </Menu.Trigger>
                <Menu.Portal container={document.querySelector('.workspace-app')}>
                  <Menu.Positioner className="base-positioner" align="end" sideOffset={6} collisionPadding={10}>
                    <Menu.Popup className="agent-picker-menu base-popup choice-menu extension-filter-popup">
                      <FilterOptions
                        title={t('source')}
                        value={source}
                        change={(v) => {
                          startBrowsing();
                          setSource(v);
                        }}
                        options={{
                          all: t('all'),
                          builtin: t('extensionBuiltin'),
                          community: t('extensionCommunity'),
                        }}
                      />
                      <FilterOptions
                        title={t('extensionState')}
                        value={state}
                        change={(v) => {
                          startBrowsing();
                          setState(v);
                        }}
                        options={{
                          all: t('all'),
                          enabled: t('extensionEnabled'),
                          disabled: t('extensionDisabled'),
                        }}
                      />
                    </Menu.Popup>
                  </Menu.Positioner>
                </Menu.Portal>
              </Menu.Root>
            </>
          )}
          <button
            type="button"
            className="extension-order"
            aria-pressed={ordering}
            onClick={() => {
              startBrowsing();
              setOrdering((v) => !v);
            }}
          >
            {ordering ? <Check size={15} /> : <ArrowUpDown size={15} />}
            {t(ordering ? 'extensionDone' : 'extensionReorder')}
          </button>
        </div>
      </div>
      {ordering ? (
        renderList(rows, true)
      ) : (
        <>
          {builtin.length > 0 && (
            <section>
              <h3>
                {t('extensionBuiltin')} <span>{builtin.length}</span>
              </h3>
              {renderList(builtin, false)}
            </section>
          )}
          {community.length > 0 && (
            <section>
              <h3>
                {t('extensionCommunity')} <span>{community.length}</span>
              </h3>
              {renderList(community.slice(0, limit), false)}
              {hasMore && <div ref={more} />}
            </section>
          )}
          {!builtin.length && !community.length && (
            <div className="extension-no-matches">
              <span role="status">{t('noResults')}</span>
              <button
                type="button"
                onClick={() => {
                  reset();
                  input.current?.focus();
                }}
              >
                {t('extensionReset')}
              </button>
            </div>
          )}
        </>
      )}
    </div>
  );
}
