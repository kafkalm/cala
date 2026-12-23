import type { WorkspaceApi } from '../../api/workspace';
import { uiText } from '../../i18n';
import { supportsTerminal } from '../../api/host';
import { chatFontSizes } from '../../useTheme';
import { presets, terminalColors, type TerminalTheme } from '../session/terminalThemes';
import { AgentModelsSettings } from './AgentModelsSettings';
import { VoiceSettings } from './VoiceSettings';
import { Switch } from '@base-ui/react/switch';
import { ThemeSwitch } from '../../ui/ThemeSwitch';
import { RadarPage, type OpenRadarTopic } from '../projects/RadarPage';
import { useSendMode } from '../session/SessionMessaging';
import React, { useEffect, useRef, useState } from 'react';
import { FolderOpen, ChevronRight, Search, Mic, Puzzle } from 'lucide-react';
import type { Appearance } from '../../useAppearance';

import { SpaceSettings } from './SpaceSettings';
import type { Space } from '../../api/workspace';
import { ConnectionsPage } from './ConnectionsPage';
import { DevicesPage } from './DevicesPage';
import { languageOptions } from '../../ui/LanguageMap';
import { ChoicePicker } from '../../ui/ChoicePicker';
import { ExtensionDefaults } from '../projects/ExtensionDefaults';
import { ProjectSettings } from '../projects/ProjectSettings';

export type SettingsProps = {
  voiceBack?: () => void;
  view: string;
  setView: (view: string) => void;
  appearance: Appearance;
  api: WorkspaceApi;
  space: Space;
  applySpace: (value: Space) => void;
  projects: { id: string; name: string; deviceName?: string; workdir?: string | null }[];
  openProject: (id: string) => void;
  openRemoteProject: (host: string, project: import('./RemoteConnect').RemoteProject) => Promise<void>;
  project?: {
    id: string;
    name: string;
    workdir?: string | null;
    default_agent?: string;
    default_provider_id?: string | null;
    default_model?: string | null;
    default_worktree?: boolean;
  };
  hostId: string;
  refresh: () => Promise<void>;
  openTopic: OpenRadarTopic;
  back: () => void;
};

export function settingsPage(view: string) {
  if (view === 'SUBSCRIPTIONS') return 'PROVIDERS';
  return view === 'PROJECT_AGENT' ? 'PROJECT_SETTINGS' : view === 'CONNECTORS' ? 'CONNECTIONS' : view;
}

type Slots = {
  voiceModels?: React.ComponentProps<typeof VoiceSettings>['Models'];
  readOnlyConnections?: boolean;
  advancedActions?: React.ReactNode;
  projectSummary?: (p: SettingsProps['projects'][number]) => React.ReactNode;
  shortcuts?: React.ReactNode;
  appOptions?: React.ReactNode;
  deviceTools: React.ComponentProps<typeof DevicesPage>['tools'];
};
export function SettingsContent({
  voiceModels,
  readOnlyConnections,
  advancedActions,
  projectSummary,
  shortcuts,
  appOptions,
  deviceTools,
  view,
  setView,
  appearance,
  api,
  space,
  applySpace,
  projects,
  openProject,
  openRemoteProject,
  project,
  hostId,
  refresh,
  openTopic,
  voiceBack,
}: SettingsProps & Slots) {
  const [sendMode, setSendMode] = useSendMode();
  const [query, setQuery] = useState('');
  const content = useRef<HTMLDivElement>(null);
  const current = settingsPage(view);
  useEffect(() => {
    content.current?.focus();
  }, [current]);

  return (
    <div ref={content} tabIndex={-1} className="settings-content">
      <div className="settings-content-inner">
        {current === 'SHORTCUT_SETTINGS' ? shortcuts : current === 'CARD_EXTENSIONS' ? (
          <ExtensionDefaults
            api={api}
            project={project || { id: space.inspiration_id, name: appearance.t('inspiration') }}
            parent={uiText('general')}
            back={() => setView('GENERAL_SETTINGS')}
            onSaved={refresh}
          />
        ) : current === 'PROVIDERS' ? (
          <AgentModelsSettings api={api} subscriptionsHost={view === 'SUBSCRIPTIONS' ? hostId : undefined} />
        ) : current === 'VOICE_SETTINGS' ? (
          <VoiceSettings Models={voiceModels} back={voiceBack || (() => setView('GENERAL_SETTINGS'))} />
        ) : current === 'PROJECTS_SETTINGS' ? (
          <>
            <header className="settings-page-heading">
              <h1>{uiText('projects')}</h1>
            </header>
            <label className="settings-project-search">
              <Search size={16} />
              <input
                aria-label={uiText('searchProjects')}
                placeholder={uiText('searchProjectsPlaceholder')}
                value={query}
                onChange={(e) => setQuery(e.target.value)}
              />
            </label>
            <div className="settings-project-list">
              {projects
                .filter((p) => p.name.toLowerCase().includes(query.toLowerCase()))
                .map((p) =>
                  projectSummary ? (
                    projectSummary(p)
                  ) : (
                    <button key={p.id} className="settings-project-item" onClick={() => openProject(p.id)}>
                      <FolderOpen size={20} />
                      <span>
                        <strong>{p.name}</strong>
                        {p.workdir && <small>{p.workdir}</small>}
                      </span>
                      <ChevronRight size={16} />
                    </button>
                  ),
                )}
            </div>
            {!projects.some((p) => p.name.toLowerCase().includes(query.toLowerCase())) && (
              <p className="settings-empty">{uiText('noMatchingProjects')}</p>
            )}
          </>
        ) : current === 'GENERAL_SETTINGS' ? (
          <>
            <header className="settings-page-heading">
              <h1>{uiText('general')}</h1>
            </header>
            <div className="settings-form settings-preferences">
              {!advancedActions && (
                <>
                  <button className="settings-project-item" onClick={() => setView('VOICE_SETTINGS')}>
                    <Mic size={18} />
                    <span>{uiText('voiceInput')}</span>
                    <ChevronRight size={16} />
                  </button>
                  <button className="settings-project-item" onClick={() => setView('CARD_EXTENSIONS')}>
                    <Puzzle size={18} />
                    <span>{uiText('cardExtensions')}</span>
                    <ChevronRight size={16} />
                  </button>
                </>
              )}
              <section className="settings-theme" aria-label={uiText('theme')}>
                <div className="settings-theme-preview">
                  <div>
                    <h2>{uiText('theme')}</h2>
                    <span>{appearance.darkMode ? uiText('dark') : uiText('light')}</span>
                  </div>
                  <ThemeSwitch appearance={appearance} />
                </div>
                <label className="settings-theme-system">
                  <span>{uiText('followSystem')}</span>
                  <Switch.Root
                    className="topic-switch"
                    checked={appearance.themeMode === 'system'}
                    onCheckedChange={(checked) =>
                      appearance.setTheme(checked ? 'system' : appearance.darkMode ? 'dark' : 'light')
                    }
                  >
                    <Switch.Thumb />
                  </Switch.Root>
                </label>
              </section>
              <ChoicePicker
                label={uiText('chatFontSize')}
                value={appearance.chatFontSize}
                onChange={appearance.setChatFontSize}
                items={chatFontSizes.map((size) => ({
                  value: size,
                  label: size + ' px',
                  labelStyle: { fontSize: size + 'px' },
                }))}
              />
              {supportsTerminal && (
                <ChoicePicker
                  label={uiText('terminalTheme')}
                  value={appearance.terminalTheme}
                  onChange={appearance.setTerminalTheme}
                  items={(['auto', ...Object.keys(presets)] as TerminalTheme[]).map((value) => {
                    const colors = terminalColors(value, appearance.darkMode);
                    return {
                      value,
                      label: value === 'auto' ? uiText('followCala') : value,
                      icon: (
                        <span
                          aria-hidden="true"
                          className="terminal-swatch"
                          style={{ background: colors.background }}
                        >
                          {[colors.red, colors.green, colors.blue, colors.magenta].map((color) => (
                            <i key={color} style={{ background: color }} />
                          ))}
                        </span>
                      ),
                    };
                  })}
                />
              )}
              <ChoicePicker
                label={appearance.t('language')}
                value={appearance.selectedLocale}
                onChange={appearance.setLocale}
                items={languageOptions.map((l) => ({
                  value: l.value,
                  label: l.label,
                  icon: l.flag ? (
                    <img src={l.flag} alt="" width="20" height="15" />
                  ) : (
                    <span aria-hidden="true" style={{ width: 20, flex: 'none' }} />
                  ),
                }))}
              />
              <ChoicePicker
                label={uiText('sendWhileRunning')}
                value={sendMode}
                onChange={setSendMode}
                items={[
                  { value: 'steer', label: uiText('steerSendNow') },
                  { value: 'queue', label: uiText('queueAfterThisTurn') },
                ]}
              />
              {appOptions}
              {advancedActions}
            </div>
          </>
        ) : current === 'SPACE_SETTINGS' ? (
          <SpaceSettings
            key={space.id}
            {...{ space, appearance, api, applySpace }}
            openConnections={() => setView('CONNECTIONS')}
          />
        ) : (current === 'PROJECT_SETTINGS' || current === 'PROJECT_RADAR') && project ? (
          <ProjectSettings
            inspirationId={space.inspiration_id}
            back={() => setView('PROJECTS_SETTINGS')}
            initialTab={current === 'PROJECT_RADAR' ? 'radar' : view === 'PROJECT_AGENT' ? 'agent' : 'general'}
            radar={
              <RadarPage
                settingsOnly
                openFindings={() => setView('RADAR')}
                allowedFeishuIds={space.feishu_connections}
                {...{ api, hostId, project, openTopic }}
              />
            }
            key={hostId + project.id}
            {...{ project, appearance, api, hostId }}
            spaceId={space.id}
            allowedSlackIds={space.slack_connections ?? null}
            allowedFeishuIds={space.feishu_connections ?? null}
            onSaved={refresh}
          />
        ) : current === 'DEVICES' ? (
          <DevicesPage api={api} tools={deviceTools} spaceId={space.id} openProject={openRemoteProject} />
        ) : (
          <ConnectionsPage readOnly={readOnlyConnections} api={api} />
        )}
      </div>
    </div>
  );
}
