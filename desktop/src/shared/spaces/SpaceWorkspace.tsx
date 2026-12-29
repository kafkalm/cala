import React, { useEffect, useRef, useState } from 'react';
import { Unplug, RefreshCw } from 'lucide-react';
import { uiText } from '../../i18n';
import { offlineScope, readWorkspace, saveWorkspace, scopedKey } from '../../api/offline';
import { workspaceApi as host, type Space } from '../../api/workspace';
import { useAppearance } from '../../useAppearance';
import type { ChoiceRefresh } from '../../ui/ChoicePicker';
import type { BotTarget } from '../bot/BotMessage';
import { SessionMessaging } from '../session/SessionMessaging';
import { workspaceReader } from './workspacePolling';

export type WorkspaceTarget = BotTarget & { standalone?: boolean };
export type WorkspaceProps = {
  pendingDestination: React.RefObject<WorkspaceTarget | undefined>;
  space: Space;
  spaces: Space[];
  refreshSpaces: ChoiceRefresh;
  select: (id: string) => void;
  applySpace: (value: Space) => void;
};
type EntryProps = {
  board: React.ComponentType<WorkspaceProps>;
  brand?: React.ReactNode;
  className: string;
  spaceTrigger: string;
};

function WorkspaceConnection({
  className,
  brand,
  error,
  loading,
  retry,
}: {
  className: string;
  brand?: React.ReactNode;
  error: string;
  loading: boolean;
  retry: () => void;
}) {
  const { darkMode } = useAppearance();

  const title = loading ? uiText('connectingToWorkspace') : uiText('workspaceUnavailable');
  return (
    <main className={'workspace-app connection-screen ' + className} data-theme={darkMode ? 'dark' : 'light'}>
      <section className="connection-panel" aria-labelledby="connection-title" aria-busy={loading}>
        <div className="connection-symbol" aria-hidden="true">
          {loading ? <RefreshCw size={26} /> : <Unplug size={26} />}
        </div>
        {brand}
        <h1 id="connection-title" role="status">
          {title}
        </h1>
        {!loading && <p>{uiText('connectionRetryHint')}</p>}
        {error && (
          <>
            <button className="connection-retry" disabled={loading} onClick={retry}>
              <RefreshCw size={15} />
              {loading ? uiText('connecting') : uiText('reconnect')}
            </button>
            <details className="connection-details">
              <summary>{uiText('errorDetails')}</summary>
              <pre>{error}</pre>
            </details>
          </>
        )}
      </section>
    </main>
  );
}

export function SpaceWorkspace({ className, brand, board: Board, spaceTrigger }: EntryProps) {
  const pendingDestination = useRef<WorkspaceTarget | undefined>(undefined);
  const [spaces, setSpaces] = useState<Space[]>([]);
  const [active, setActive] = useState(() => localStorage.getItem(scopedKey('cala.activeSpace')) || 'personal');
  const [error, setError] = useState('');
  const [loading, setLoading] = useState(true);
  const [reader] = useState(() => workspaceReader(() => host<Space[]>('spaces'), setSpaces));
  async function load() {
    setLoading(true);
    try {
      await reader.poll();
      setError('');
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }
  function applySpace(next: Space) {
    reader.invalidate();
    setSpaces((current) =>
      current.some((s) => s.id === next.id)
        ? current.map((s) => (s.id === next.id ? next : s))
        : [...current, next],
    );
  }
  useEffect(() => {
    if (!offlineScope() || !spaces.length) return;
    const names = spaces.map(({ id, name, icon, inspiration_id }) => ({ id, name, icon, inspiration_id }));
    void saveWorkspace('spaces', names, offlineScope()).catch(() => {});
  }, [spaces]);
  useEffect(() => {
    let mounted = true;
    if (offlineScope())
      void readWorkspace<Space[]>('spaces')
        .then((cached) => {
          if (mounted && cached) setSpaces((current) => (current.length ? current : cached));
        })
        .catch(() => {});
    void load();
    return () => {
      mounted = false;
    };
  }, []);
  function select(id: string) {
    localStorage.setItem(scopedKey('cala.activeSpace'), id);
    setActive(id);
    // Changing Space replaces the whole board, including the original menu trigger.
    requestAnimationFrame(() =>
      document.querySelector<HTMLButtonElement>(spaceTrigger)?.focus({ preventScroll: true }),
    );
  }
  const space = spaces.find((s) => s.id === active) || spaces[0];
  if (!space)
    return <WorkspaceConnection className={className} brand={brand} error={error} loading={loading} retry={load} />;
  const refreshSpaces = { onOpen: load, loading, error: error ? uiText('connectionFailed') : '' };
  return (
    <SessionMessaging api={host}>
      <Board {...{ space, spaces, select, applySpace, refreshSpaces, pendingDestination }} />
    </SessionMessaging>
  );
}
