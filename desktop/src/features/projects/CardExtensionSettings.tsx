import React, { useRef, useState } from 'react';
import { Switch } from '@base-ui/react/switch';
import { ChevronDown, ChevronUp, GripVertical } from 'lucide-react';
import { uiText as t } from '../../i18n';
import { ExtensionCatalog } from './ExtensionCatalog';
import { extensionName, moveSetting, type ExtensionSetting } from '../topics/cardExtensionModel';

import { ExtensionPreview, Sample, examples } from './ExtensionPreview';
import type { SettingsProject } from './ProjectSettings';
type Props = {
  compact?: boolean;
  project: SettingsProject;
  rows: ExtensionSetting[];
  disabled: boolean;
  change: (rows: ExtensionSetting[]) => void;
};
export function CardExtensionSettings({ compact, project, rows, disabled, change }: Props) {
  const [drag, setDrag] = useState<string>();
  const list = useRef<HTMLDivElement>(null);
  const initial = useRef(rows);
  const pointer = useRef(0);
  const count = useRef(rows.length);
  React.useEffect(() => {
    if (compact && rows.length > count.current) {
      list.current?.lastElementChild?.scrollIntoView({ block: 'nearest' });
    }
    count.current = rows.length;
  }, [compact, rows.length]);
  function move(from: number, to: number) {
    if (disabled || from === to || to < 0 || to >= rows.length) return;
    change(moveSetting(rows, from, to));
  }
  function dragTo(from: number, y: number) {
    const elements = list.current?.children;
    if (!elements?.length || from < 0) return;
    const to = Array.from(elements).findIndex((el) => el.getBoundingClientRect().bottom > y);
    move(from, to < 0 ? elements.length - 1 : to);
  }
  const dragAfterScroll = React.useEffectEvent(() => {
    dragTo(
      rows.findIndex((row) => row.id === drag),
      pointer.current,
    );
  });
  React.useEffect(() => {
    const viewport = list.current?.closest<HTMLElement>('.settings-content');
    if (!drag || !viewport) return;
    const header = list.current?.previousElementSibling;
    let frame: number;
    function scroll(container: HTMLElement) {
      const { top, bottom } = container.getBoundingClientRect();
      const edge = Math.max(top, header?.getBoundingClientRect().bottom ?? top);
      const y = pointer.current;
      const delta = y < edge + 28 ? -9 : y > bottom - 28 ? 9 : 0;
      const before = container.scrollTop;
      if (delta) container.scrollTop += delta;
      if (before !== container.scrollTop) dragAfterScroll();
      frame = requestAnimationFrame(() => scroll(container));
    }
    scroll(viewport);
    return () => cancelAnimationFrame(frame);
  }, [drag]);
  const items = examples(project, rows);
  const preview = <ExtensionPreview project={project} rows={rows} items={items} />;
  function renderList(visible: ExtensionSetting[], reorder: boolean) {
    return (
      <div
        className="project-settings-glass extension-settings"
        data-reorder={reorder}
        ref={reorder ? list : undefined}
      >
        {visible.map((row, index) => {
          const name = row.name || extensionName(row.id);
          return (
            <div
              className="extension-setting"
              key={row.id}
              data-id={row.id}
              data-moving={drag === row.id || undefined}
            >
              {reorder && (
                <button
                  type="button"
                  className="extension-grip"
                  disabled={disabled}
                  aria-label={t('cardOrder', { value: name })}
                  onKeyDown={(e) => {
                    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
                      e.preventDefault();
                      move(index, index + (e.key === 'ArrowUp' ? -1 : 1));
                    }
                  }}
                  onPointerDown={(e) => {
                    if (e.button !== 0) return;
                    initial.current = rows;
                    pointer.current = e.clientY;
                    setDrag(row.id);
                    e.currentTarget.setPointerCapture(e.pointerId);
                  }}
                  onPointerMove={(e) => {
                    if (drag !== row.id || !list.current) return;
                    pointer.current = e.clientY;
                    dragTo(index, e.clientY);
                  }}
                  onPointerCancel={() => {
                    change(initial.current);
                    setDrag(undefined);
                  }}
                  onPointerUp={() => setDrag(undefined)}
                >
                  <GripVertical size={16} />
                </button>
              )}
              <div className="extension-label" title={[name, row.version, row.author].filter(Boolean).join(' · ')}>
                <span>{name}</span>
                {reorder && row.name && <small>{t('extensionCommunity')}</small>}
              </div>
              <div className="extension-sample">
                <Sample item={items.get(row.id)?.[0]} topic={project.cardContext?.topic} />
              </div>
              {reorder && (
                <>
                  <button
                    type="button"
                    aria-label={t('moveUp', { value: name })}
                    disabled={disabled || !index}
                    onClick={() => move(index, index - 1)}
                  >
                    <ChevronUp size={15} />
                  </button>
                  <button
                    type="button"
                    aria-label={t('moveDown', { value: name })}
                    disabled={disabled || index === rows.length - 1}
                    onClick={() => move(index, index + 1)}
                  >
                    <ChevronDown size={15} />
                  </button>
                </>
              )}
              <Switch.Root
                className="topic-switch"
                checked={row.enabled}
                disabled={disabled || row.locked}
                aria-label={name}
                onCheckedChange={(enabled) => change(rows.map((r) => (r === row ? { ...r, enabled } : r)))}
              >
                <Switch.Thumb />
              </Switch.Root>
            </div>
          );
        })}
      </div>
    );
  }
  return compact ? (
    <>
      {preview}
      {renderList(rows, true)}
    </>
  ) : (
    <ExtensionCatalog rows={rows} preview={preview} renderList={renderList} />
  );
}
