import { useRef, useEffect, useState } from 'react';
import { SpaceWorkspace } from '../shared/spaces/SpaceWorkspace';
import { useConnection } from '../shared/spaces/useConnection';
import { useAppearance } from '../useAppearance';
import { PhonePairing } from './spaces/onboarding/PhonePairing';
import { useKeyboard } from './useKeyboard';
import { IOSWorkspace } from './spaces/Workspace';

function Pairing({ connected }: { connected: (animate: boolean) => void }) {
  const ref = useRef<HTMLDivElement>(null);
  useKeyboard(ref);
  const { darkMode } = useAppearance();
  return (
    <main ref={ref} className="workspace-app ios-app mobile-intro" data-theme={darkMode ? 'dark' : 'light'}>
      <PhonePairing container={ref} connected={connected} />
    </main>
  );
}

export default function IOSApp() {
  const [connected, setConnected] = useConnection();
  const [opening, setOpening] = useState(false);
  // Load the workspace behind the pairing confirmation.
  useEffect(() => {
    if (!opening) return;
    const timer = setTimeout(() => setOpening(false), 670);
    return () => clearTimeout(timer);
  }, [opening]);
  return (
    <>
      {(!connected || opening) && (
        <Pairing
          connected={(animate) => {
            setOpening(animate);
            setConnected(true);
          }}
        />
      )}
      {connected && (
        <SpaceWorkspace
          className="ios-app"
          spaceTrigger=".cala-mobile-header .agent-picker-trigger"
          board={IOSWorkspace}
        />
      )}
    </>
  );
}
