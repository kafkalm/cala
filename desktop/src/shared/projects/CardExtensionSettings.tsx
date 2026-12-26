import type { WorkspaceApi } from '../../api/workspace';
import React, { useRef, useState } from 'react';
import { Switch } from '@base-ui/react/switch';
import { ChevronDown, ChevronUp, GripVertical } from 'lucide-react';
import { uiText as t } from '../../i18n';
import {
  extensionName,
  moveSetting,
  movable,
  settingZone,
  zones,
  type Zone,
  type ExtensionSetting,
} from '../topics/cardExtensionModel';

import { Sample } from '../topics/CardExtensions';
import { ExtensionPreview, examples } from './ExtensionPreview';
import type { SettingsProject } from './ProjectSettings';

export type ExtensionLayoutProps = {
  rows: ExtensionSetting[];
  preview: React.ReactNode;
  renderList: (rows: ExtensionSetting[], reorder: boolean) => React.ReactNode;
};
function ExtensionList({ rows, preview, renderList }: ExtensionLayoutProps) {
  return (
    <>
      {preview}
      {renderList(rows, true)}
    </>
  );
}
export type ExtensionInstallProps = {
  api: WorkspaceApi;
  project: SettingsProject;
  disabled: boolean;
  installed: (entry: ExtensionSetting) => void;
};
export const ExtensionViews = React.createContext<{
  Layout: React.ComponentType<ExtensionLayoutProps>;
  Install?: React.ComponentType<ExtensionInstallProps>;
}>({ Layout: ExtensionList });

type Props = {
  project: SettingsProject;
  rows: ExtensionSetting[];
  disabled: boolean;
  change: (rows: ExtensionSetting[]) => void;
};
export function CardExtensionSettings({ project, rows: savedRows, disabled, change }: Props) {
  const { Layout } = React.useContext(ExtensionViews);
  const [drag, setDrag] = useState<string>();
  const list = useRef<HTMLDivElement>(null);
  const [previewRows, setPreviewRows] = useState<ExtensionSetting[]>();
  const rows = previewRows ?? savedRows;
  const pointer = useRef(0);
  const groups = {
    below_title: rows.filter((r) => movable(r) && settingZone(r) === 'below_title'),
    footer: rows.filter((r) => movable(r) && settingZone(r) === 'footer'),
  };
  function move(id: string, zone: Zone, index: number) {
    if (disabled) return;
    const next = moveSetting(rows, id, zone, index);
    if (next !== rows) {
      if (drag) setPreviewRows(next);
      else change(next);
    }
  }
  function step(row: ExtensionSetting, index: number, direction: -1 | 1) {
    const zone = settingZone(row);
    const to = index + direction;
    if (to < 0) move(row.id, 'below_title', groups.below_title.length);
    else if (to >= groups[zone].length) move(row.id, 'footer', 0);
    else move(row.id, zone, to);
    requestAnimationFrame(() =>
      list.current
        ?.querySelector<HTMLElement>('[data-id="' + CSS.escape(row.id) + '"]')
        ?.scrollIntoView({ block: 'nearest' }),
    );
  }
  function dragTo(y: number) {
    if (!drag || !list.current) return;
    const targets = list.current.querySelectorAll<HTMLElement>('[data-drop]');
    const el = Array.from(targets).find((node) => node.getBoundingClientRect().bottom > y);
    if (el) move(drag, el.dataset.drop as Zone, Number(el.dataset.index));
    else move(drag, 'footer', groups.footer.length);
  }
  const dragAfterScroll = React.useEffectEvent(() => dragTo(pointer.current));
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
    function renderRow(row: ExtensionSetting, index = 0) {
      const canMove = reorder && movable(row);
      const zone = settingZone(row);
      const name = row.name || extensionName(row.id);
      return (
        <div
          className="extension-setting"
          key={row.id}
          data-id={row.id}
          data-drop={canMove ? zone : undefined}
          data-index={canMove ? index : undefined}
          data-provider={(reorder && row.input === 'source') || undefined}
          data-moving={drag === row.id || undefined}
        >
          {canMove && (
            <button
              type="button"
              className="extension-grip"
              disabled={disabled}
              aria-label={t('cardOrder', { value: name })}
              onKeyDown={(e) => {
                if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
                  e.preventDefault();
                  step(row, index, e.key === 'ArrowUp' ? -1 : 1);
                }
              }}
              onPointerDown={(e) => {
                if (e.button !== 0) return;
                pointer.current = e.clientY;
                setDrag(row.id);
                list.current?.setPointerCapture(e.pointerId);
              }}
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
          {canMove && (
            <>
              <button
                type="button"
                aria-label={t('moveUp', { value: name })}
                disabled={disabled || (zone === 'below_title' && index === 0)}
                onClick={() => step(row, index, -1)}
              >
                <ChevronUp size={15} />
              </button>
              <button
                type="button"
                aria-label={t('moveDown', { value: name })}
                disabled={disabled || (zone === 'footer' && index === groups.footer.length - 1)}
                onClick={() => step(row, index, 1)}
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
    }
    const providers = rows.filter((r) => r.input === 'source');
    return (
      <div
        className="project-settings-glass extension-settings"
        data-reorder={reorder}
        ref={reorder ? list : undefined}
        onPointerMove={(e) => {
          if (!drag) return;
          pointer.current = e.clientY;
          dragTo(e.clientY);
        }}
        onLostPointerCapture={() => {
          setPreviewRows(undefined);
          setDrag(undefined);
        }}
        onPointerUp={() => {
          if (drag && previewRows) change(previewRows);
          setPreviewRows(undefined);
          setDrag(undefined);
        }}
      >
        {reorder ? (
          <>
            {zones.flatMap((zone) => [
              <h3 key={'zone-' + zone} className="extension-zone" data-drop={zone} data-index={0}>
                {t(zone === 'below_title' ? 'extensionBelowTitle' : 'extensionFooter')}
              </h3>,
              ...groups[zone].flatMap((row, index) => [
                renderRow(row, index),
                ...(row.id === 'sources' ? providers.map(renderRow) : []),
              ]),
            ])}
          </>
        ) : (
          visible.map(renderRow)
        )}
      </div>
    );
  }

  return <Layout rows={rows} preview={preview} renderList={renderList} />;
}
