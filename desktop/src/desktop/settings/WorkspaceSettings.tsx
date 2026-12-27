import { ShortcutSettings } from './ShortcutSettings';
import lightDockIcon from '@assets/desktop/cala-macos-light.svg';
import darkDockIcon from '@assets/desktop/cala-macos.svg';
import { VoiceModels } from './VoiceModels';
import { dockIcon, filePicker, type DockIconMode } from '../../api/host';
import React, { useState, useEffect } from 'react';
import { X, Keyboard, SlidersHorizontal, Link2, Monitor, Bot, Layers, FolderOpen } from 'lucide-react';
import { uiText } from '../../i18n';
import { ChoicePicker } from '../../ui/ChoicePicker';
import { SettingsContent, settingsPage, type SettingsProps } from '../../shared/settings/SettingsContent';
import { ExtensionViews } from '../../shared/projects/CardExtensionSettings';
import { ExtensionCatalog } from './ExtensionCatalog';
import { InstallCardExtension } from './InstallCardExtension';
import { PairingWave } from './pairing/PairingWave';
import { DeviceTools } from './DeviceTools';

const extensionViews = { Layout: ExtensionCatalog, Install: filePicker && InstallCardExtension };

function DockIconSetting() {
  const [mode, setMode] = useState<DockIconMode>();
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    dockIcon?.().then(setMode, () => setFailed(true));
  }, []);
  if (!dockIcon) return null;

  async function select(value: DockIconMode) {
    try {
      setMode(await dockIcon!(value));
      setFailed(false);
    } catch {
      setFailed(true);
    }
  }
  return (
    <>
      <ChoicePicker
        label={uiText('dockIcon')}
        value={mode}
        onChange={select}
        items={(['light', 'dark'] as const).map((value) => ({
          value,
          label: value === 'light' ? uiText('light') : uiText('dark'),
          icon: (
            <img
              src={value === 'light' ? lightDockIcon : darkDockIcon}
              alt=""
              width="28"
              height="28"
            />
          ),
        }))}
      />
      {failed && <span role="alert">{uiText('couldNotUpdateTheDockIconTry')}</span>}
    </>
  );
}

export function WorkspaceSettings(props: SettingsProps) {
  const { view, setView, back } = props;
  const current = settingsPage(view);
  const links = [
    { id: 'GENERAL_SETTINGS', name: uiText('general'), Icon: SlidersHorizontal },
    { id: 'SHORTCUT_SETTINGS', name: uiText('shortcuts'), Icon: Keyboard },
    { id: 'CONNECTIONS', name: uiText('connections'), Icon: Link2 },
    { id: 'DEVICES', name: uiText('devices'), Icon: Monitor },
    { id: 'PROVIDERS', name: uiText('agentsLabel'), Icon: Bot },
    { id: 'SPACE_SETTINGS', name: uiText('spaceLabel'), Icon: Layers },
    { id: 'PROJECTS_SETTINGS', name: uiText('projects'), Icon: FolderOpen },
  ];

  return (
    <section className="workspace-settings">
      <nav className="settings-navigation" aria-label={uiText('settingsNavigation')}>
        <button className="settings-back" onClick={back}>
          <X size={16} />
          {uiText('dismissProject')}
        </button>
        <h2>{uiText('settings')}</h2>
        {links.map(({ id, name, Icon }) => (
          <React.Fragment key={id}>
            {id === 'CONNECTIONS' && <span className="settings-nav-group">{uiText('resources')}</span>}
            {id === 'SPACE_SETTINGS' && <span className="settings-nav-group">{uiText('workspace')}</span>}
            <button
              key={id}
              aria-current={
                current === id ||
                (id === 'GENERAL_SETTINGS' && (current === 'VOICE_SETTINGS' || current === 'CARD_EXTENSIONS')) ||
                (id === 'PROJECTS_SETTINGS' && (current === 'PROJECT_SETTINGS' || current === 'PROJECT_RADAR'))
                  ? 'page'
                  : undefined
              }
              onClick={() => setView(id)}
            >
              <Icon size={17} />
              {name}
            </button>
          </React.Fragment>
        ))}
      </nav>
      <ExtensionViews value={extensionViews}>
        <SettingsContent
          {...props}
          voiceModels={VoiceModels}
          appOptions={<DockIconSetting />}
          shortcuts={<ShortcutSettings />}
          deviceTools={DeviceTools}
          pairingMark={PairingWave}
        />
      </ExtensionViews>
    </section>
  );
}
