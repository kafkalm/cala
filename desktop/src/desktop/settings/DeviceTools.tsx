import { useEffect, useState } from 'react';
import { Layers } from 'lucide-react';
import { setupAction, type DriverStatus } from '../../api/setup';
import { uiText } from '../../i18n';
import { DeviceGit, type DeviceToolsProps } from '../../shared/settings/DeviceGit';
import { InstallProgress, InstallInfo, Latest } from '../../ui/InstallInfo';
import { WorktreeSettings } from './WorktreeSettings';

export function DeviceTools(props: DeviceToolsProps) {
  return (
    <>
      <DeviceGit {...props} extra={!props.hostId && window.calaSetup ? DesktopDriver : undefined} />
      <WorktreeSettings {...props} />
    </>
  );
}

export function DesktopDriver({
  revision,
  setup = false,
  onInstalled,
}: {
  revision: number;
  setup?: boolean;
  onInstalled?: () => void;
}) {
  const [driver, setDriver] = useState<DriverStatus>(),
    [error, setError] = useState(''),
    [stage, setStage] = useState('');
  const [retry, setRetry] = useState(0);
  useEffect(() => {
    let active = true;
    if (stage === 'installing' || stage === 'updating') return;
    setError('');
    setStage('checking');
    window.calaSetup!('driver-status')
      .then((result) => {
        if (active) setDriver(result);
      })
      .catch((e) => {
        if (active) {
          setDriver(undefined);
          setError(String(e));
        }
      })
      .finally(() => {
        if (active) setStage('');
      });
    return () => {
      active = false;
    };
  }, [revision, retry]);
  async function install() {
    setError('');
    setStage(driver?.installed ? 'updating' : 'installing');
    try {
      await setupAction('install-driver');
      const result = await window.calaSetup!('driver-status');
      if (!result?.installed || result.available) throw Error(uiText('targetVersionNotDetected'));
      setDriver(result);
      onInstalled?.();
    } catch (e) {
      setError(String(e));
    } finally {
      setStage('');
    }
  }
  if (!driver && !error) return null;
  const button = setup ? 'setup-button' : 'settings-button';
  return (
    <>
      <div className={setup ? 'setup-row setup-tool' : 'settings-row device-git-row'}>
        {setup && <span className="setup-check-slot" />}
        <span className="setup-tool-icon">
          <Layers size={22} aria-hidden="true" />
        </span>
        <div className={setup ? 'setup-name' : 'settings-identity'}>
          <strong>cua-driver</strong>
          <small>{uiText('desktopControl')}</small>
        </div>
        <span className="agent-version-changes">
          {driver?.current}
          {driver?.available && ' → ' + driver.target}
        </span>
        <div className="install-actions">
          {stage === 'checking' ? (
            <small>{uiText('checking')}</small>
          ) : stage ? (
            <InstallProgress stage={stage} />
          ) : !driver ? (
            <button className={button} onClick={() => setRetry((n) => n + 1)}>
              {uiText('retryCheck')}
            </button>
          ) : driver.installed && !driver.available ? (
            <Latest />
          ) : (
            <>
              <button className={button} onClick={install}>
                {driver.installed ? uiText('update') : uiText('install')}
              </button>
              <InstallInfo label={uiText('cuaDriverDetails')}>
                {uiText('runTheOfficialInstallerFor')}cua-driver {driver.target}
              </InstallInfo>
            </>
          )}
        </div>
      </div>
      {error && (
        <p className="settings-error" role="alert">
          {error}
        </p>
      )}
    </>
  );
}
