import type { WorkspaceApi } from '../../api/workspace';
import { uiText } from '../../i18n';
import React, { useEffect, useState } from 'react';
import { Check, CircleX, Copy, LoaderCircle, Plus, RefreshCw, X } from 'lucide-react';

import { copyText } from '../session/SessionFiles';
import { MeshInfo, PairingMode } from './PairingMode';
import { DeviceIcon } from './DeviceIcon';
import type { DeviceInfo } from './DeviceIsland';
import { Modal } from '../../ui/Modal';
import { PairingCodeCells, pairingError } from './RemoteConnect';
const codeLifetime = 300;
type Code = {
  can_mesh?: boolean;
  kind?: DeviceInfo['kind'];
  mesh?: boolean;
  code?: string;
  link?: string;
  expires_at?: number;
  state: string;
  host_name?: string;
  paired_name?: string;
};
type Props = {
  api: WorkspaceApi;
  close: () => void;
  hostId?: string;
};
export function DeviceInvite({ api, close, hostId = '' }: Props) {
  const title = uiText('inviteNewDevice');
  const [code, setCode] = useState<Code>(),
    [now, setNow] = useState(Date.now()),
    [busy, setBusy] = useState(true),
    [error, setError] = useState(''),
    [copied, setCopied] = useState(false);
  async function copyInvitation() {
    const value = code?.code || code?.link;
    if (!value) return;
    setError('');
    try {
      await copyText(value);
      setCopied(true);
    } catch {
      setError(uiText(code?.code ? 'selectCodeToCopy' : 'copyFailed'));
    }
  }
  const [canMesh, setCanMesh] = useState(false);
  const [personal, setPersonal] = useState(false);
  async function generate(mesh = personal) {
    setPersonal(mesh);
    setBusy(true);
    setError('');
    setCopied(false);
    try {
      const row = await api<Code>('createPairingCode', { hostId, mesh });
      setPersonal(!!row.mesh);
      setCode(row);
      setNow(Date.now());
    } catch (e) {
      // A mode change invalidates the old code before the replacement is registered.
      setCode(undefined);
      const message = pairingError(e);
      setError(/Manage devices on the host|Unsupported peer route/.test(message) ? uiText('updateRemoteCala') : message);
    } finally {
      setBusy(false);
    }
  }
  useEffect(() => {
    void api<Code>('pairingCode', { hostId }).then(
      (row) => {
        const enabled = row.can_mesh ?? false;
        setCanMesh(enabled);
        if (row.state !== 'active') return generate(enabled);
        setPersonal(!!row.mesh);
        setCode(row);
        setBusy(false);
      },
      (e) => {
        setError(pairingError(e));
        setBusy(false);
      },
    );
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, [api, hostId]);
  useEffect(() => {
    if (code?.state !== 'active' || busy) return;
    let stopped = false,
      timer: ReturnType<typeof setTimeout>;
    async function poll() {
      try {
        const row = await api<Code>('pairingCode', { hostId });
        if (stopped) return;
        setCanMesh(row.can_mesh ?? false);
        if (row.state !== 'active' || row.code !== code?.code || row.link !== code?.link) {
          setCode(row);
          if (row.state !== 'expired') {
            setPersonal(row.state === 'active' ? !!row.mesh : (row.can_mesh ?? false));
          }
          setCopied(false);
          return;
        }
      } catch (e) {
        if (!stopped && pairingError(e) === uiText('meshInviteBusy')) {
          setCode(undefined);
          setError(uiText('meshInviteBusy'));
          return;
        }
      }
      if (!stopped) timer = setTimeout(poll, 2000);
    }
    timer = setTimeout(poll, 2000);
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  }, [api, hostId, code, busy]);
  const remaining = Math.min(codeLifetime, Math.max(0, Math.ceil((code?.expires_at || 0) - now / 1000)));
  const active = code?.state === 'active' && remaining > 0;
  const time = [Math.floor(remaining / 60), remaining % 60].map((n) => String(n).padStart(2, '0')).join(':');
  const paired = code?.state === 'paired';
  const linkInvite = !!code?.expires_at && !code.code;
  const hostName = code?.host_name || title;
  return (
    <Modal className="remote-connect" aria-label={title} onClose={close}>
      <div className="remote-allow">
        <header className="remote-heading">
          <div className="remote-symbol">
            <DeviceIcon kind={code?.kind} size={20} />
          </div>
          <h2>{hostName}</h2>
          <button
            className="remote-close"
            aria-label={uiText('dismissProject')}
            disabled={busy}
            onClick={close}
          >
            <X size={20} />
          </button>
        </header>
        {!paired &&
          (canMesh ? (
            <PairingMode mesh={personal} busy={busy} change={generate} />
          ) : (
            <div className="pair-mode-summary">
              {!busy && uiText('oneWayControl')}
              <MeshInfo />
            </div>
          ))}
        <div
          className="remote-code-display"
          role="status"
          aria-label={uiText(linkInvite ? 'pairingInvitation' : 'pairingCode')}
        >
          {busy ? (
            <LoaderCircle className="progress-spin" />
          ) : active ? (
            code.code ? (
              <PairingCodeCells value={code.code} />
            ) : (
              <span className="remote-invite-link" dir="ltr">{code.link}</span>
            )
          ) : (
            <span className="remote-code-state">
              {paired ? (
                <>
                  <Check size={20} />
                  {[code.paired_name, uiText('connected')].filter(Boolean).join(' ')}
                </>
              ) : code?.expires_at ? (
                uiText(linkInvite ? 'inviteLinkExpired' : 'codeExpired')
              ) : (
                uiText('noActiveCode')
              )}
            </span>
          )}
        </div>
        <div className="remote-expiry">
          {active && !busy && (
            <>
              <div
                className="remote-expiry-track"
                role="progressbar"
                aria-label={uiText('timeRemaining')}
                aria-valuemin={0}
                aria-valuemax={codeLifetime}
                aria-valuenow={remaining}
                aria-valuetext={time}
              >
                <span style={{ '--remaining': remaining / codeLifetime } as React.CSSProperties} />
              </div>
              <span aria-hidden="true">{time}</span>
            </>
          )}
        </div>
        <div className="remote-actions">
          <button
            className="settings-button"
            disabled={busy}
            onClick={active ? copyInvitation : paired ? close : () => generate()}
          >
            {active ? (
              <>
                {copied ? <Check size={16} /> : <Copy size={16} />}
                {copied ? uiText('copied') : uiText(code.code ? 'copyCode' : 'copyInviteLink')}
              </>
            ) : paired ? (
              <>
                <Check size={16} />
                {uiText('boardDone')}
              </>
            ) : (
              <>
                <RefreshCw size={16} />
                {uiText(linkInvite ? 'regenerateInvite' : 'generateCode')}
              </>
            )}
          </button>
          {paired && (
            <button className="settings-button" disabled={busy} onClick={() => generate()}>
              <Plus size={16} />
              {uiText('inviteAgain')}
            </button>
          )}
          {active && (
            <button
              className="settings-button"
              disabled={busy}
              onClick={async () => {
                setBusy(true);
                try {
                  await api('cancelPairingCode', { hostId });
                  close();
                } catch (e) {
                  setError(pairingError(e));
                } finally {
                  setBusy(false);
                }
              }}
            >
              <CircleX size={16} />
              {uiText('cancelPairing')}
            </button>
          )}
        </div>
        {error && (
          <p role="alert" className="settings-error">
            {error}
          </p>
        )}
      </div>
    </Modal>
  );
}
