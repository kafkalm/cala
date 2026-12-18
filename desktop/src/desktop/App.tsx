import { useEffect, useState } from 'react';
import { Setup } from './setup/Setup';
import { setupStatus, type SetupStatus } from '../api/setup';
import { SpaceWorkspace } from '../shared/spaces/SpaceWorkspace';
import { useConnection } from '../shared/spaces/useConnection';
import { DesktopWorkspace } from './spaces/Workspace';
import { BrowserPairing } from './spaces/BrowserPairing';

export default function DesktopApp() {
  const [connected, setConnected] = useConnection();
  const [setup, setSetup] = useState<SetupStatus | null>(null);
  const [checking, setChecking] = useState(connected);
  const [error, setError] = useState('');
  useEffect(() => {
    if (!connected) {
      setChecking(false);
      return;
    }
    let active = true;
    const open = () => {
      void setupStatus()
        .then((s) => {
          if (active) setSetup(s);
        })
        .catch((e) => {
          if (active) setError(String(e));
        });
    };
    setChecking(true);
    setError('');
    void setupStatus()
      .then((s) => {
        if (active && (!s.complete || location.hash === '#setup')) setSetup(s);
      })
      .catch((e) => {
        if (active) setError(String(e));
      })
      .finally(() => {
        if (active) setChecking(false);
      });
    window.addEventListener('cala-open-setup', open);
    return () => {
      active = false;
      window.removeEventListener('cala-open-setup', open);
    };
  }, [connected]);

  if (!connected)
    return (
      <BrowserPairing
        connected={() => {
          setChecking(true);
          setConnected(true);
        }}
      />
    );
  if (error)
    return (
      <main className="setup-page">
        <p role="alert">{error}</p>
        <button onClick={() => location.reload()}>↻</button>
      </main>
    );
  if (checking)
    return (
      <div className="setup-page" role="status">
        Cala
      </div>
    );
  if (setup)
    return (
      <Setup
        initial={setup}
        complete={() => {
          setSetup(null);
          if (location.hash === '#setup') history.replaceState(null, '', location.pathname + location.search);
        }}
      />
    );

  return (
    <SpaceWorkspace
      className="desktop-app"
      spaceTrigger=".space-switcher .agent-picker-trigger"
      board={DesktopWorkspace}
      brand={<span className="connection-brand">Cala</span>}
    />
  );
}
