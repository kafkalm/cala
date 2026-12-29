import { useEffect, useState } from 'react';
import { SpaceWorkspace } from '../shared/spaces/SpaceWorkspace';
import { useConnection } from '../shared/spaces/useConnection';
import { PhonePairing } from './spaces/onboarding/PhonePairing';
import { IOSWorkspace } from './spaces/Workspace';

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
        <PhonePairing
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
