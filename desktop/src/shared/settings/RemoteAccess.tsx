import { readStatus } from '../../api/readStatus';
import { Globe, ChevronRight, LoaderCircle, Network, Plus, X } from 'lucide-react';
import { useEffect, useId, useState } from 'react';
import { workspaceError, type WorkspaceApi } from '../../api/workspace';
import { uiText as t } from '../../i18n';
import { Modal } from '../../ui/Modal';
import { SubmitButton } from '../../ui/SubmitButton';
import { useSelectionMotion } from '../../ui/useSelectionMotion';

const types = ['https', 'relay'] as const;
type Kind = (typeof types)[number];
type Route = { url: string; managed: boolean; connected?: boolean };
type Routes = Record<Kind, Route | null>;

function routeError(error: unknown) {
  const message = workspaceError(error).replace(/^HTTP \d+[: ·]*/, '');
  switch (message) {
    case 'Invalid route address':
      return t('invalidRouteAddress');
    case 'Relay key rejected':
      return t('invalidRelayKey');
    case 'Route is unreachable':
      return t('routeUnreachable');
    case 'Wrong Cala host':
      return t('wrongRouteHost');
    case 'Cannot save route':
      return t('routeSaveFailed');
    default:
      return message;
  }
}

export function RemoteAccess({ api, revision }: { api: WorkspaceApi; revision: number }) {
  const [routes, setRoutes] = useState<Routes>();
  const [error, setError] = useState('');
  const [editor, setEditor] = useState<Kind>();
  useEffect(() => {
    if (editor) return;
    let active = true;
    let timer: ReturnType<typeof setTimeout>;
    async function load() {
      try {
        const result = await readStatus(() => api<Routes>('remoteRoutes'), () => active);
        if (!active) return;
        setRoutes(result);
        setError('');
        if (result.relay) timer = setTimeout(load, 5000);
      } catch (e) {
        if (!active) return;
        setError(routeError(e));
        timer = setTimeout(load, 5000);
      }
    }
    void load();
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [api, revision, editor]);

  const available = types.filter((kind) => !routes?.[kind]);
  return (
    <section className="settings-section remote-access">
      <header className="settings-section-heading">
        <h2>{t('remoteAccess')}</h2>
        {available.length > 0 && (
          <button
            className="settings-button"
            type="button"
            aria-haspopup="dialog"
            disabled={!routes}
            onClick={() => setEditor(available[0])}
          >
            <Plus size={15} aria-hidden="true" />
            {t('addRoute')}
          </button>
        )}
      </header>
      <div className="settings-list">
        {error && (
          <p role="alert" className="settings-error">
            {error}
          </p>
        )}
        {!routes || available.length === 2 ? (
          !error && (
            <div className="settings-row route-empty">
              <Globe size={20} aria-hidden="true" />
              {t(routes ? 'routeNotSet' : 'loading')}
            </div>
          )
        ) : (
          types.map((kind) => {
            const route = routes[kind];
            if (!route) return null;
            const Icon = kind === 'https' ? Globe : Network;
            const row = (
              <>
                <Icon size={21} aria-hidden="true" />
                <span className="settings-identity">
                  <strong>{kind === 'relay' ? 'Relay' : 'HTTPS'}</strong>
                  <small title={route.url}>{new URL(route.url).host}</small>
                </span>
                <span className="route-state" data-connected={error ? undefined : route.connected} role="status">
                  {t(kind === 'https' ? 'routeConfigured' : error ? 'cached' : route.connected ? 'connected' : 'disconnected')}
                </span>
              </>
            );
            return route.managed ? (
              <div className="settings-row" key={kind}>
                {row}
              </div>
            ) : (
              <button
                key={kind}
                className="settings-row"
                type="button"
                aria-haspopup="dialog"
                onClick={() => setEditor(kind)}
              >
                {row}
                <ChevronRight size={16} aria-hidden="true" />
              </button>
            );
          })
        )}
      </div>
      {editor && routes && (
        <RouteEditor
          api={api}
          initial={editor}
          route={routes[editor]}
          choose={available.length === 2}
          close={(result) => {
            if (result) setRoutes(result);
            setEditor(undefined);
          }}
        />
      )}
    </section>
  );
}

function RouteEditor({
  api,
  initial,
  route,
  choose,
  close,
}: {
  api: WorkspaceApi;
  initial: Kind;
  route: Route | null;
  choose: boolean;
  close: (routes?: Routes) => void;
}) {
  const title = useId();
  const [kind, setKind] = useState(initial);
  const modes = useSelectionMotion<HTMLDivElement>(kind, '[aria-pressed=true]');
  const [removing, setRemoving] = useState(false);
  const [addresses, setAddresses] = useState({ https: '', relay: '', [initial]: route?.url ?? '' });
  const [key, setKey] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const url = addresses[kind].trim();
  const relay = kind === 'relay';
  const keepKey = relay && route && url === route.url;
  async function submit(remove = false) {
    setBusy(true);
    setError('');
    try {
      close(
        await api<Routes>(
          remove ? 'removeRemoteRoute' : 'saveRemoteRoute',
          remove ? { kind } : { kind, url, key: relay ? key.trim() || undefined : undefined },
        ),
      );
    } catch (e) {
      setBusy(false);
      setError(routeError(e));
    }
  }
  return (
    <Modal
      className="remote-connect route-editor"
      aria-labelledby={title}
      onClose={() => {
        if (!busy) removing ? setRemoving(false) : close();
      }}
    >
      <header className="remote-heading remote-simple-heading">
        <h2 id={title}>{t(route ? 'editRoute' : 'addRoute')}</h2>
        <button
          type="button"
          className="remote-close"
          disabled={busy}
          aria-label={t('dismissProject')}
          onClick={() => close()}
        >
          <X size={19} />
        </button>
      </header>
      <form
        className="settings-form"
        aria-busy={busy}
        onSubmit={(event) => {
          event.preventDefault();
          if (!busy && !removing) void submit();
        }}
      >
        {choose && (
          <div ref={modes} role="group" className="settings-segment" aria-labelledby={title}>
            {types.map((item) => (
              <button
                type="button"
                key={item}
                aria-pressed={kind === item}
                disabled={busy}
                onClick={() => {
                  setKind(item);
                  setError('');
                }}
              >
                {item === 'https' ? 'HTTPS' : 'Relay'}
              </button>
            ))}
          </div>
        )}
        <label className="settings-field">
          {t(relay ? 'relayAddress' : 'httpsAddress')}
          <input
            required
            inputMode="url"
            spellCheck={false}
            autoComplete="off"
            disabled={busy || removing}
            value={addresses[kind]}
            placeholder={relay ? 'https://relay.example.com' : 'https://mini.example.com'}
            onChange={(e) => {
              setAddresses({ ...addresses, [kind]: e.target.value });
              setError('');
            }}
          />
        </label>
        {relay && (
          <label className="settings-field">
            {t('relayKey')}
            <input
              type="password"
              autoComplete="new-password"
              required={!keepKey}
              disabled={busy || removing}
              value={key}
              placeholder={keepKey ? '••••••••' : undefined}
              onChange={(e) => {
                setKey(e.target.value);
                setError('');
              }}
            />
          </label>
        )}
        {error && (
          <p className="settings-error" role="alert">
            {error}
          </p>
        )}
        <footer>
          {removing ? (
            <>
              <button
                type="button"
                className="settings-button"
                autoFocus
                disabled={busy}
                onClick={() => {
                  setRemoving(false);
                  setError('');
                }}
              >
                {t('cancelEdit')}
              </button>
              <button
                type="button"
                className="settings-button settings-destructive"
                disabled={busy}
                onClick={() => void submit(true)}
              >
                {busy && <LoaderCircle className="progress-spin" size={15} />}
                {t('remove')} · {relay ? 'Relay' : 'HTTPS'}
              </button>
            </>
          ) : (
            <>
              {route && (
                <button
                  className="settings-button settings-destructive route-remove"
                  type="button"
                  disabled={busy}
                  onClick={() => {
                    setRemoving(true);
                    setError('');
                  }}
                >
                  {t('remove')}
                </button>
              )}
              <button className="settings-button" type="button" disabled={busy} onClick={() => close()}>
                {t('cancelEdit')}
              </button>
              <SubmitButton
                busy={busy}
                progress={t('checking')}
                disabled={!url || (relay && !keepKey && !key.trim())}
              >
                {t('testAndSave')}
              </SubmitButton>
            </>
          )}
        </footer>
      </form>
    </Modal>
  );
}
