import { useEffect, useState } from 'react';
import { connectedToCore } from '../../api/host';

export function useConnection() {
  const [connected, setConnected] = useState(connectedToCore);
  useEffect(() => {
    const unpaired = () => setConnected(false);
    window.addEventListener('cala:unpaired', unpaired);
    return () => window.removeEventListener('cala:unpaired', unpaired);
  }, []);
  return [connected, setConnected] as const;
}
