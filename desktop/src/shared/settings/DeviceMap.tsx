import { useEffect, useState } from 'react';
import Waves from '@assets/shared/devices/waves.inline.svg';
import type { WorkspaceApi } from '../../api/workspace';
import { uiText } from '../../i18n';
import { DeviceIllustration, deviceModel, type DeviceInfo } from './DeviceIsland';

export function DeviceMap({ api }: { api: WorkspaceApi }) {
  const [info, setInfo] = useState<DeviceInfo>();
  useEffect(() => {
    let active = true;
    void api<DeviceInfo>('deviceInfo').then(data => { if (active) setInfo(data); }).catch(() => {});
    return () => { active = false; };
  }, [api]);
  return <div className="device-map ocean-map" role="group" aria-label={uiText('deviceConnections')}>
    <div className="ocean-background" aria-hidden="true">
      {[0, 1].map(layer => <Waves key={layer} className={'ocean-wave ocean-wave-' + layer}/>)}
    </div>
    <div className="ocean-scroll">
      <div className="ocean-scene">
        <div className="device-node island-node">
          <DeviceIllustration info={info}/>
          <strong>{uiText('thisDevice')}</strong>
          <small>{deviceModel(info) || 'Cala'}</small>
        </div>
      </div>
    </div>
  </div>;
}
