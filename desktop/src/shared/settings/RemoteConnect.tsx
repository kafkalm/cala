import type { WorkspaceApi } from '../../api/workspace';
import english from '../../i18n/locales/en.json';
import { uiText } from '../../i18n';
import { workspaceError } from '../../api/workspace';
import React, { useEffect, useId, useRef, useState } from 'react';
import {
  ArrowLeft,
  ArrowRight,
  ArrowRightLeft,
  ChevronRight,
  LoaderCircle,
  Network,
  Terminal,
  X,
} from 'lucide-react';
import { DeviceIcon } from './DeviceIcon';
import type { DeviceInfo } from './DeviceIsland';
import { MeshInfo } from './PairingMode';
import { Modal } from '../../ui/Modal';

export type RemoteProject = { id: string; name: string; workdir?: string; space_id: string };
type Peer = { host_id: string; name: string; reverse_connected?: boolean };
export function pairingError(error: unknown) {
  const detail = workspaceError(error);
  if (detail.includes('Cala Mesh access denied')) return uiText('meshInviteBusy');
  const message = detail.replace(/^HTTP \d+[: ·]*/, '') || detail;
  const errors = [
    'pairingExpired',
    'pairingDigits',
    'pairingSelf',
    'pairingInviteInvalid',
    'pairingComputerUnavailable',
    'pairingUnavailable',
    'pairingThrottled',
    'connectionFailed',
  ] as const;
  const key = errors.find((key) => english[key] === message);
  return key ? uiText(key) : message;
}

type Offer = {
  host_id: string;
  name: string;
  kind?: DeviceInfo['kind'];
  local_name: string;
  local_kind?: DeviceInfo['kind'];
  mesh: boolean;
};

export function RemoteConnect({
  api,
  close,
  connected,
  onPaired,
}: {
  api: WorkspaceApi;
  close: () => void;
  connected: () => void;
  onPaired: (peer: Peer) => void;
}) {
  const id = useId();
  const [ssh, setSsh] = useState(false);
  const [code, setCode] = useState('');
  const [target, setTarget] = useState('');
  const [aliases, setAliases] = useState<string[]>([]);
  const [offer, setOffer] = useState<Offer>();
  const [partial, setPartial] = useState<Peer>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const input = useRef<HTMLInputElement>(null);
  const confirm = useRef<HTMLButtonElement>(null);
  const pending = useRef(false);
  useEffect(() => {
    if (ssh)
      void api<string[]>('sshAliases')
        .then(setAliases)
        .catch(() => {});
  }, [ssh, api]);

  const stage = partial ? 'partial' : offer ? 'confirm' : ssh ? 'ssh' : 'code';
  const previousStage = useRef(stage);
  useEffect(() => {
    if (previousStage.current === stage) return;
    previousStage.current = stage;
    if (offer || partial) confirm.current?.focus();
    else {
      input.current?.focus();
      input.current?.select();
    }
  }, [stage, offer, partial]);

  function editCode() {
    setSsh(false);
    setOffer(undefined);
    setError('');
  }

  async function connect(value = code) {
    if (pending.current) return;
    pending.current = true;
    setBusy(true);
    setError('');
    try {
      if (!ssh && !offer) {
        setOffer(await api<Offer>('previewPairCode', { code: value }));
        return;
      }
      const peer = offer
        ? await api<Peer>('pairCode', { code, expected_host: offer.host_id, mesh: offer.mesh })
        : await api<Peer>('pairSshPeer', { target: target.trim() });
      connected();
      if (offer?.mesh && !peer.reverse_connected) setPartial(peer);
      else onPaired(peer);
    } catch (e) {
      setError(pairingError(e));
    } finally {
      pending.current = false;
      setBusy(false);
    }
  }
  function changeCode(value: string) {
    const next = value.replace(/[^0-9]/g, '').slice(0, 8);
    setCode(next);
    setError('');
    if (next.length === 8) void connect(next);
  }
  const status = busy && (
    <span className="remote-progress" role="status">
      <LoaderCircle className="progress-spin" size={16} />
      {uiText('connecting')}
    </span>
  );
  const title = partial
    ? uiText('oneWayControl')
    : offer
      ? uiText(offer.mesh ? 'joinMesh' : 'oneWayControl')
      : uiText(ssh ? 'connectViaSSH' : 'addDevice');

  return (
    <Modal
      className="remote-connect"
      aria-labelledby={id + '-title'}
      onClose={() => {
        if (!busy) close();
      }}
    >
      <header className="remote-heading remote-simple-heading">
        {!partial && (ssh || offer) && (
          <button
            type="button"
            className="remote-close"
            aria-label={uiText('useAPairingCode')}
            disabled={busy}
            onClick={editCode}
          >
            <ArrowLeft size={20} />
          </button>
        )}
        <h2 id={id + '-title'}>{title}</h2>
        {offer?.mesh && !partial && <MeshInfo />}
        <button
          type="button"
          className="remote-close"
          aria-label={uiText('dismissProject')}
          disabled={busy}
          onClick={close}
        >
          <X size={20} />
        </button>
      </header>
      {partial ? (
        <>
          <p role="status">{uiText('reverseConnectionFailed')}</p>
          <button
            ref={confirm}
            type="button"
            className="settings-button remote-submit"
            onClick={() => onPaired(partial)}
          >
            {uiText('continue')}
          </button>
        </>
      ) : offer ? (
        <>
          <div className="pair-direction">
            <div>
              <DeviceIcon kind={offer.local_kind} size={50} />
              <strong>{offer.local_name}</strong>
              <span>{uiText('thisDevice')}</span>
            </div>
            {offer.mesh ? (
              <ArrowRightLeft size={30} aria-hidden="true" />
            ) : (
              <ArrowRight size={30} aria-hidden="true" />
            )}
            <div>
              <DeviceIcon kind={offer.kind} size={50} />
              <strong>{offer.name}</strong>
            </div>
          </div>
          <div className="pair-scope">
            <Network size={17} aria-hidden="true" />
            <span>{uiText('sharingScope')}</span>
            <strong>{offer.mesh ? uiText('meshScope') : offer.name}</strong>
          </div>
          {error && (
            <p className="settings-error" role="alert">
              {error}
            </p>
          )}
          <div className="remote-actions pair-confirm">
            <button type="button" className="settings-button" disabled={busy} onClick={close}>
              {uiText('cancelEdit')}
            </button>
            <button
              type="button"
              className="settings-button settings-primary"
              ref={confirm}
              disabled={busy}
              onClick={() => void connect()}
            >
              {status || uiText(error ? 'retry' : offer.mesh ? 'pairMutual' : 'connect')}
            </button>
          </div>
        </>
      ) : (
        <form
          className="settings-form remote-form"
          onSubmit={(e) => {
            e.preventDefault();
            if (ssh ? target.trim() : code.length === 8) void connect();
          }}
          aria-busy={busy}
        >
          <label className="settings-field" htmlFor={id + '-input'}>
            {uiText(ssh ? 'sSHHost' : 'pairingCode')}
            {!ssh && status}
          </label>
          {ssh ? (
            <>
              <input
                ref={input}
                id={id + '-input'}
                required
                placeholder="user@host"
                value={target}
                onChange={(e) => {
                  setTarget(e.target.value);
                  setError('');
                }}
                list={aliases.length ? id + '-aliases' : undefined}
                autoCapitalize="none"
                autoCorrect="off"
                spellCheck={false}
                disabled={busy}
                aria-invalid={!!error}
                aria-describedby={error ? id + '-error' : undefined}
              />
              {aliases.length > 0 && (
                <datalist id={id + '-aliases'}>
                  {aliases.map((a) => (
                    <option key={a} value={a} />
                  ))}
                </datalist>
              )}
            </>
          ) : (
            <PairingCodeInput
              inputRef={input}
              id={id + '-input'}
              value={code}
              onChange={changeCode}
              disabled={busy}
              invalid={!!error}
              describedBy={error ? id + '-error' : undefined}
            />
          )}
          {error && (
            <div className="remote-failure">
              <p id={id + '-error'} className="settings-error" role="alert">
                {error}
              </p>
              {!ssh && (
                <button className="settings-button" type="submit">
                  {uiText('retry')}
                </button>
              )}
            </div>
          )}
          {ssh ? (
            <button
              className="settings-button settings-primary remote-submit"
              disabled={busy || !target.trim()}
            >
              {status || uiText(error ? 'retry' : 'connect')}
            </button>
          ) : (
            <button
              type="button"
              className="remote-alternative"
              disabled={busy}
              onClick={() => {
                setSsh(true);
                setError('');
              }}
            >
              <Terminal size={17} />
              {uiText('connectViaSSH')}
              <ChevronRight size={16} />
            </button>
          )}
        </form>
      )}
    </Modal>
  );
}

function PairingCodeInput({
  inputRef,
  id,
  value,
  onChange,
  disabled,
  invalid,
  describedBy,
}: {
  inputRef: React.RefObject<HTMLInputElement | null>;
  id: string;
  value: string;
  onChange: (value: string) => void;
  disabled: boolean;
  invalid: boolean;
  describedBy?: string;
}) {
  const [focused, setFocused] = useState(false),
    [selection, setSelection] = useState({ start: 0, end: 0 });
  function syncSelection() {
    const field = inputRef.current;
    if (field) setSelection({ start: field.selectionStart ?? 0, end: field.selectionEnd ?? 0 });
  }
  return (
    <div className="pairing-code-field" data-disabled={disabled} data-invalid={invalid}>
      <input
        ref={inputRef}
        id={id}
        className="remote-code-input"
        required
        inputMode="numeric"
        autoComplete="one-time-code"
        spellCheck={false}
        value={value}
        onChange={(e) => onChange(e.target.value)}
        onSelect={syncSelection}
        onFocus={() => {
          setFocused(true);
          syncSelection();
        }}
        onBlur={() => setFocused(false)}
        disabled={disabled}
        aria-invalid={invalid}
        aria-describedby={describedBy}
      />
      <PairingCodeCells
        value={value}
        selection={focused && !disabled ? selection : undefined}
        onPick={(index) => {
          const field = inputRef.current;
          if (disabled || !field) return;
          field.focus();
          const start = Math.min(index, value.length);
          field.setSelectionRange(start, Math.min(start + 1, value.length));
          syncSelection();
        }}
      />
    </div>
  );
}

export function PairingCodeCells({
  value,
  selection,
  onPick,
}: {
  value: string;
  selection?: { start: number; end: number };
  onPick?: (index: number) => void;
}) {
  return (
    <div className="pairing-code-cells" dir="ltr" aria-hidden={onPick ? true : undefined}>
      {Array.from({ length: 8 }, (_, index) => (
        <React.Fragment key={index}>
          {index === 4 && (
            <span className="pairing-code-separator" aria-hidden="true">
              –
            </span>
          )}
          <span
            className="pairing-code-cell"
            data-active={
              selection &&
              (selection.start === selection.end
                ? index === Math.min(selection.start, 7)
                : index >= selection.start && index < selection.end)
            }
            onPointerDown={
              onPick
                ? (e) => {
                    e.preventDefault();
                    onPick(index);
                  }
                : undefined
            }
          >
            {value[index] || ''}
          </span>
        </React.Fragment>
      ))}
    </div>
  );
}
