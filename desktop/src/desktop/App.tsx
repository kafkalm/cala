import { useEffect, useState } from 'react';
import { Setup } from './setup/Setup';
import { isSetupComplete } from '../api/setup';
import { SpaceWorkspace } from '../shared/spaces/SpaceWorkspace';
import { useConnection } from '../shared/spaces/useConnection';
import { DesktopWorkspace } from './spaces/Workspace';
import { BrowserPairing } from './spaces/BrowserPairing';

export default function DesktopApp() {
  const [connected, setConnected] = useConnection();
  const [setup, setSetup] = useState(false);
  const [checking, setChecking] = useState(connected);
  const [error, setError] = useState('');
  useEffect(() => {
    if (!connected) {
      setChecking(false);
      return;
    }
    let active = true;
    setChecking(true);
    setError('');
    void isSetupComplete()
      .then((complete) => {
        if (active) setSetup(!complete || location.hash === '#setup');
      })
      .catch((e) => {
        if (active) setError(String(e));
      })
      .finally(() => {
        if (active) setChecking(false);
      });
    return () => {
      active = false;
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
        complete={() => {
          setSetup(false);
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
