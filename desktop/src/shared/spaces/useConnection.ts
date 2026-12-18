import { useEffect, useState } from 'react';
import { needsConnection, connectedToCore } from '../../api/workspace';

export function useConnection() {
  const [connected, setConnected] = useState(connectedToCore);
  useEffect(() => {
    if (!needsConnection) return;
    const unpaired = () => setConnected(false);
    window.addEventListener('cala:unpaired', unpaired);
    return () => window.removeEventListener('cala:unpaired', unpaired);
  }, []);
  return [connected, setConnected] as const;
}
