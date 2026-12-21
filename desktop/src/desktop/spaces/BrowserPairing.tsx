import CalaWordmark from '@assets/shared/brand/cala-wordmark.inline.svg';
import { useAppearance } from '../../useAppearance';
import { useState } from 'react';
import { Smartphone } from 'lucide-react';
import { uiText } from '../../i18n';
import { SubmitButton } from '../../ui/SubmitButton';
import { pairingError } from '../../shared/settings/RemoteConnect';
import { pairDevice } from '../../api/host';

let inviteCode = new URLSearchParams(location.hash.slice(1)).get('code') || '';
if (inviteCode) history.replaceState(null, '', location.pathname);

export function BrowserPairing({ connected }: { connected: () => void }) {
  const { darkMode } = useAppearance();
  const label = uiText('pairingCode');
  const [code, setCode] = useState(inviteCode),
    [busy, setBusy] = useState(false),
    [error, setError] = useState('');

  return (
    <main className="workspace-app desktop-app pairing-screen" data-theme={darkMode ? 'dark' : 'light'}>
      <form
        className="pairing-card settings-form"
        onSubmit={async (e) => {
          e.preventDefault();
          if (busy || !code.trim()) return;
          setBusy(true);
          setError('');
          try {
            await pairDevice(code.trim());
            inviteCode = '';
            connected();
          } catch (e) {
            setError(pairingError(e));
          } finally {
            setBusy(false);
          }
        }}
      >
        <CalaWordmark />
        <h1>
          <Smartphone size={19} />
          {uiText('pairDevice')}
        </h1>
        <label className="settings-field">
          {error ? (
            <span id="pairing-error" role="alert">
              {error}
            </span>
          ) : (
            label
          )}
          <input
            required
            readOnly={busy}
            aria-label={label}
            aria-describedby={error ? 'pairing-error' : undefined}
            enterKeyHint="go"
            autoCapitalize="none"
            autoCorrect="off"
            spellCheck={false}
            value={code}
            onChange={(e) => {
              setCode(e.target.value);
              setError('');
            }}
          />
        </label>
        <SubmitButton busy={busy} progress={uiText('pairing')} disabled={!code.trim()}>
          {uiText('pair')}
        </SubmitButton>
      </form>
    </main>
  );
}
