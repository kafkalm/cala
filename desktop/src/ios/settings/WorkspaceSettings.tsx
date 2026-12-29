import { useState } from 'react';
import { ArrowLeft, Monitor, Plus, Link2, Mic, FolderOpen, ChevronRight } from 'lucide-react';
import { uiText } from '../../i18n';
import { SettingsContent, settingsPage, type SettingsProps } from '../../shared/settings/SettingsContent';
import { SessionRetention } from '../../shared/settings/SessionRetention';
import { DeviceGit } from '../../shared/settings/DeviceGit';
import { DeviceInvite } from '../../shared/settings/DeviceInvite';
import { PhonePairing } from '../spaces/onboarding/PhonePairing';
import { botDevices, defaultHost, invalidateDirectory, phoneBotHost, selectBotHost } from '../../api/mesh';
import { ChoicePicker } from '../../ui/ChoicePicker';

function GeneralActions({ setView, api, refresh }: Pick<SettingsProps, 'setView' | 'api' | 'refresh'>) {
  const [inviteHost, setInviteHost] = useState<string>();
  const [pairing, setPairing] = useState(false);
  return (
    <>
      <button className="settings-project-item" aria-haspopup="dialog" onClick={() => setInviteHost(defaultHost())}>
        <Monitor size={18} />
        <span>{uiText('inviteNewDevice')}</span>
        <ChevronRight size={16} />
      </button>
      <button className="settings-project-item connect-computer" aria-haspopup="dialog" onClick={() => setPairing(true)}>
        <Plus size={18} />
        <span>{uiText('connectComputer')}</span>
        <ChevronRight size={16} />
      </button>
      {pairing && (
        <PhonePairing close={() => setPairing(false)} connected={(animate) => {
          invalidateDirectory();
          void refresh();
          setTimeout(() => setPairing(false), animate ? 670 : 0);
        }} />
      )}
      <button className="settings-project-item" onClick={() => setView('PROJECTS_SETTINGS')}>
        <FolderOpen size={18} />
        <span>{uiText('projects')}</span>
        <ChevronRight size={16} />
      </button>
      <button className="settings-project-item" onClick={() => setView('CONNECTIONS')}>
        <Link2 size={18} />
        <span>{uiText('connections')}</span>
        <ChevronRight size={16} />
      </button>
      <button className="settings-project-item" onClick={() => setView('VOICE_SETTINGS')}>
        <Mic size={18} />
        <span>{uiText('voiceInput')}</span>
        <ChevronRight size={16} />
      </button>
      <SessionRetention api={api} hostId=""/>
      {inviteHost != null && <DeviceInvite api={api} hostId={inviteHost} close={() => setInviteHost(undefined)} />}
    </>
  );
}

export function WorkspaceSettings(props: SettingsProps) {
  const [advanced, setAdvanced] = useState(false);
  const botHost = phoneBotHost();
  const current = settingsPage(props.view);
  const back =
    current === 'VOICE_SETTINGS' && props.voiceBack
      ? props.voiceBack
      : ['CONNECTIONS', 'PROJECTS_SETTINGS', 'VOICE_SETTINGS'].includes(current)
        ? () => props.setView('GENERAL_SETTINGS')
        : props.back;
  return (
    <section className="workspace-settings">
      <nav className="settings-navigation" aria-label={uiText('settingsNavigation')}>
        <button className="settings-back" onClick={back}>
          <ArrowLeft size={16} />
          {uiText('back')}
        </button>
        <h2>{uiText('settings')}</h2>
      </nav>
      <SettingsContent
        readOnlyConnections
        {...props}
        deviceTools={DeviceGit}
        appOptions={botHost && (
          <ChoicePicker
            label="Cala Bot"
            value={botHost}
            onChange={selectBotHost}
            items={botDevices().map((device) => ({
              value: device.host_id,
              label: device.name + (device.available ? '' : uiText('offline')),
              icon: <Monitor size={16} />,
            }))}
          />
        )}
        projectSummary={(p) => (
          <div key={p.id} className="settings-project-item project-summary">
            <FolderOpen size={20} />
            <span>
              <strong>{p.name}</strong>
              <small>
                {p.deviceName && p.deviceName + ' · '}
                {p.workdir || uiText('noRepositoryLinked')}
              </small>
            </span>
          </div>
        )}
        advancedActions={
          <details
            className="mobile-disclosure settings-advanced"
            open={advanced}
            onToggle={(event) => setAdvanced(event.currentTarget.open)}
          >
            <summary>
              {uiText('advanced')}
              <ChevronRight size={16} />
            </summary>
            <GeneralActions setView={props.setView} api={props.api} refresh={props.refresh} />
          </details>
        }
      />
    </section>
  );
}
