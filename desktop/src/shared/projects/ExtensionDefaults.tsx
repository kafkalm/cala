import type { WorkspaceApi } from '../../api/workspace';
import React, { useEffect, useState } from 'react';
import { ArrowUpRight, ChevronRight, LoaderCircle } from 'lucide-react';
import { workspaceError } from '../../api/workspace';
import { uiText as t } from '../../i18n';
import { SubmitButton } from '../../ui/SubmitButton';
import { useSelectionMotion } from '../../ui/useSelectionMotion';

import type { ExtensionSetting } from '../topics/cardExtensionModel';
import type { SettingsProject } from './ProjectSettings';
import { CardExtensionSettings, ExtensionViews } from './CardExtensionSettings';
import { ExtensionPreview } from './ExtensionPreview';

type Props = { api: WorkspaceApi; hostId?: string; project: SettingsProject };
export const settingsEntries = (rows: ExtensionSetting[]) =>
  rows.map(({ id, enabled, zone }) => ({ id, enabled, zone }));

export function ExtensionMode({
  inherit,
  disabled,
  change,
}: {
  inherit: boolean;
  disabled: boolean;
  change: (inherit: boolean) => void;
}) {
  const ref = useSelectionMotion<HTMLDivElement>(String(inherit), '[aria-pressed=true]');
  return (
    <div className="settings-segment extension-mode" ref={ref} role="group" aria-label={t('cardExtensions')}>
      {[true, false].map((value) => (
        <button
          key={String(value)}
          type="button"
          disabled={disabled}
          aria-pressed={inherit === value}
          onClick={() => {
            if (inherit !== value) change(value);
          }}
        >
          {t(value ? 'followGlobal' : 'customExtensions')}
        </button>
      ))}
    </div>
  );
}

export function ExtensionEditor({
  api,
  hostId,
  project,
  rows,
  saving,
  change,
  installed,
  openDefaults,
  mode,
  inherited,
  global,
}: Props & {
  rows: ExtensionSetting[];
  saving: boolean;
  change: (rows: ExtensionSetting[]) => void;
  installed: (entry: ExtensionSetting) => void;
  openDefaults?: () => void;
  mode?: React.ReactNode;
  inherited?: boolean;
  global?: boolean;
}) {
  const { Install } = React.useContext(ExtensionViews);
  return (
    <section className="project-settings-section">
      <div className="extension-heading">
        {global ? <h1>{t('cardExtensions')}</h1> : <h2>{t('cardExtensions')}</h2>}
        {!hostId && !inherited && Install && (
          <Install api={api} project={project} disabled={saving} installed={installed} />
        )}
        {openDefaults && (
          <button type="button" className="settings-link" disabled={saving} onClick={openDefaults}>
            {t('globalSettings')}
            <ArrowUpRight size={14} />
          </button>
        )}
      </div>
      {mode}
      {inherited ? (
        <ExtensionPreview project={project} rows={rows} />
      ) : (
        <CardExtensionSettings project={project} rows={rows} disabled={saving} change={change} />
      )}
    </section>
  );
}

export function ExtensionDefaults({
  api,
  hostId = '',
  project,
  back,
  parent,
  onSaved,
  onInstalled,
}: Props & {
  parent: string;
  back: () => void;
  onSaved: (rows: ExtensionSetting[]) => Promise<void> | void;
  onInstalled?: (entry: ExtensionSetting) => void;
}) {
  const [rows, setRows] = useState<ExtensionSetting[]>();
  const [revision, retry] = useState(0);
  const [error, setError] = useState('');
  const [saving, setSaving] = useState(false);
  const [saved, setSaved] = useState(false);
  useEffect(() => {
    let current = true;
    setError('');
    api<ExtensionSetting[]>('cardExtensionDefaults', { hostId }).then(
      (data) => {
        if (current) setRows(data);
      },
      (e) => {
        if (current) setError(workspaceError(e));
      },
    );
    return () => {
      current = false;
    };
  }, [hostId, revision]);
  function change(next: ExtensionSetting[]) {
    setRows(next);
    setSaved(false);
    setError('');
  }
  async function save(event: React.FormEvent) {
    event.preventDefault();
    if (!rows || saving) return;
    setSaving(true);
    setError('');
    setSaved(false);
    try {
      await api('saveCardExtensionDefaults', { hostId, entries: settingsEntries(rows) });
      await onSaved(rows);
      setSaved(true);
    } catch (e) {
      setError(workspaceError(e));
    } finally {
      setSaving(false);
    }
  }
  return (
    <>
      <button type="button" className="settings-breadcrumb" autoFocus disabled={saving} onClick={back}>
        <span>{parent}</span>
        <ChevronRight size={13} />
        <span>{t('cardExtensions')}</span>
      </button>
      <form className="project-settings-page" onSubmit={save}>
        {rows ? (
          <ExtensionEditor
            global
            {...{ api, hostId, project, rows, saving, change }}
            installed={(entry) => {
              change([...rows, entry]);
              onInstalled?.(entry);
            }}
          />
        ) : (
          !error && <LoaderCircle size={16} className="spin" />
        )}
        {error && (
          <div className="project-settings-load-error" role="alert">
            {error}
            {!rows && (
              <button type="button" onClick={() => retry((n) => n + 1)}>
                {t('retry')}
              </button>
            )}
          </div>
        )}
        {rows && (
          <footer className="project-settings-footer">
            <SubmitButton busy={saving} saved={saved}>
              {t('save')}
            </SubmitButton>
          </footer>
        )}
      </form>
    </>
  );
}
