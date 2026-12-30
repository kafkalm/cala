import { useState, type ComponentType } from 'react';
import { KeyRound } from 'lucide-react';
import type { WorkspaceApi } from '../../api/workspace';
import { uiText } from '../../i18n';
import { DeviceMap } from './DeviceMap';
import { DeviceInvite } from './DeviceInvite';
import type { DeviceToolsProps } from './DeviceGit';
import { SessionRetention } from './SessionRetention';
import { DeviceExecution } from './DeviceExecution';

type DevicesPageProps = {
  api: WorkspaceApi;
  tools: ComponentType<DeviceToolsProps>;
};

export function DevicesPage({ api, tools: Tools }: DevicesPageProps) {
  const [invite, setInvite] = useState(false);
  return <div className="settings-page-content device-settings">
    <header className="settings-page-heading device-page-heading">
      <h1>{uiText('devices')}</h1>
      <div className="settings-row-actions">
        <button type="button" className="settings-button" aria-haspopup="dialog" onClick={() => setInvite(true)}>
          <KeyRound size={15} aria-hidden="true"/>{uiText('inviteNewDevice')}
        </button>
      </div>
    </header>
    {invite && <DeviceInvite api={api} close={() => setInvite(false)} />}
    <DeviceMap api={api} />
    <Tools api={api} hostId="" />
    <SessionRetention api={api} hostId="" />
    <DeviceExecution api={api} hostId="" />
  </div>;
}
