import { useState } from 'react';
import { Bookmark, Check, ChevronRight, LoaderCircle, Pencil, Trash2 } from 'lucide-react';
import { uiText as t } from '../../i18n';
import { workspaceApi as api } from '../../api/workspace';
import { AgentPicker, useInstalledAgents } from '../topics/AgentPicker';
import { saveAgent, type Controls, type Navigation } from './model';
import { Choice, End, SearchBox, useList } from './lists';

export function Preferences({ controls: { agent, workspace, nav } }: { controls: Controls }) {
  const host = workspace.botHost ?? workspace.host;
  const installed = useInstalledAgents(api, host || '', true);
  const [saving, setSaving] = useState(false);
  return (
    <section className="bot-settings bot-section">
      <h2>{t('settings')}</h2>
      <AgentPicker
        value={agent}
        api={api}
        installed={installed}
        hostId={host}
        busy={saving}
        onChange={(next) => {
          setSaving(true);
          void saveAgent(next, host).catch(nav.error).finally(() => setSaving(false));
        }}
      />
      <button className="bot-line" onClick={() => nav.open('memory')}>
        <Bookmark size={16} />
        {t('botMemory')}
        <ChevronRight size={15} />
      </button>
    </section>
  );
}
type Memory = {
  id?: string;
  project?: string;
  revision: number;
  scope: string;
  owner: string;
  key: string;
  kind: string;
  value: string;
  flow?: string;
  choices?: [string, string][];
  source?: string;
  sourceName?: string;
};
function MemoryItem({ m, owner, nav }: { m: Memory; owner: string; nav: Navigation }) {
  const [draft, set] = useState(m.value);
  const [action, act] = useState<'edit' | 'delete'>();
  const [busy, wait] = useState(false);
  async function update(selected?: [string,string]) {
    wait(true);
    try {
      const { revision, scope, owner, key, kind } = m;
      if (action === 'delete') await api('botForget', { revision, source:m.source });
      else await api('botRemember', { expected: revision, scope, owner, key, source:m.source,
        kind:selected?.[0] ?? kind, value:selected?.[1] ?? draft.trim() });
      act(undefined);
      nav.refresh();
    } catch (e) {
      nav.error(e);
    } finally {
      wait(false);
    }
  }
  return (
    <section className="bot-section bot-memory">
      <div className="bot-section-heading">
        <strong>{m.key}</strong>
        <small>{owner}{m.sourceName && m.scope !== 'project' && ' · ' + m.sourceName}</small>
      </div>
      {action === 'edit' ? (
        <textarea aria-label={m.key} value={draft} maxLength={600} rows={4} onChange={(e) => set(e.target.value)} />
      ) : m.choices ? (
        <div className="bot-links">
          {m.choices.map(choice=><button key={JSON.stringify(choice)} disabled={busy}
            className="bot-secondary" onClick={()=>void update(choice)}>
            <Check size={14}/>{choice[1]}
          </button>)}
        </div>
      ) : (
        <p className="bot-prose">{m.value}</p>
      )}
      {action ? (
        <div className="bot-links">
          <button
            className="bot-secondary"
            onClick={() => {
              act(undefined);
              set(m.value);
            }}
          >
            {t('cancelEdit')}
          </button>
          <button
            className={'bot-secondary' + (action === 'delete' ? ' bot-remove' : '')}
            disabled={busy || !draft.trim()}
            onClick={()=>void update()}
          >
            {busy ? <LoaderCircle size={14} className="spin" /> : <Check size={14} />}
            {action === 'delete' ? t('botForget') : t('save')}
          </button>
        </div>
      ) : (
        <div className="bot-memory-actions">
          {m.flow && <button onClick={() => nav.jump(m.flow!)}>{t('botOriginal')}</button>}
          <button title={t('edit')} aria-label={t('edit')} onClick={() => act('edit')}>
            <Pencil size={15} />
          </button>
          <button title={t('botForget')} aria-label={t('botForget')} onClick={() => act('delete')}>
            <Trash2 size={15} />
          </button>
        </div>
      )}
    </section>
  );
}
export function Memories({ controls: { revision, workspace, nav } }: { controls: Controls }) {
  const [q, set] = useState('');
  const [project, choose] = useState(workspace.host ? '' : workspace.project || '');
  const data = useList<Memory>('botMemory', project ? { q, project } : { q, space: workspace.space }, revision);
  // Global facts replicate between Cores. Keep distinct values and conflicts
  // visible, and prefer the selected Core's copy when editing a shared fact.
  const facts = new Map<string, Memory>();
  for (const item of data.items) {
    const key = item.scope === 'global'
      ? JSON.stringify([item.key, item.kind, item.value, item.choices])
      : item.id || String(item.revision);
    if (!facts.has(key) || item.source === workspace.botHost) facts.set(key, item);
  }
  return (
    <>
      <div className="bot-section-heading">
        <h2>{t('botMemory')}</h2>
        <Choice
          label={t('project')}
          value={project}
          onChange={choose}
          items={[['', t('botSpace')], ...workspace.projects.map((p) => [p.id, p.name] as [string, string])]}
        />
      </div>
      <SearchBox q={q} set={set} placeholder={t('botFindMemory')} />
      {Array.from(facts.values(), (m) => (
        <MemoryItem
          key={m.id ?? m.revision}
          m={m}
          nav={nav}
          owner={
            m.scope === 'global'
              ? t('botGlobal')
              : m.scope === 'space'
                ? t('botSpace')
                : workspace.projects.find((p) => p.id === (m.project || m.owner))?.name || m.owner
          }
        />
      ))}
      <End list={data} />
    </>
  );
}
