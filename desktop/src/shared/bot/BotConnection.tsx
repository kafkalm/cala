import { readStatus } from '../../api/readStatus';
import { useCallback, useEffect, useState } from 'react';
import { LoaderCircle } from 'lucide-react';
import { workspaceApi, workspaceError, type WorkspaceApi } from '../../api/workspace';
import { uiText as t } from '../../i18n';
import { FeishuScan, SlackFields } from '../settings/ConnectDialog';
import { extensionFor, providerName, useConnectorInstallations } from '../settings/ConnectorInstall';
import type { Connection } from './useBotClient';

type SlackStatus = { running: boolean; ready?: boolean };

function SlackConnection({ api, request }: { api: WorkspaceApi; request: Connection }) {
  const { account, draft } = request.effect;
  const id = account || draft;
  const [attempt, setAttempt] = useState(account ? 1 : 0);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');
  useEffect(() => {
    if (!attempt) return;
    let active = true, connected = false;
    let timer: ReturnType<typeof setTimeout>;
    const start = api<SlackStatus>('startSlack', { id });
    async function check(result: Promise<SlackStatus>) {
      try {
        const status = await result;
        if (!active) return;
        if (status.ready) {
          connected = true;
          request.finish({ status: 'applied', actual: 'connected' });
        } else if (!status.running) throw Error(t('connectionFailed'));
        else timer = setTimeout(() => void check(readStatus(() => api<SlackStatus>('slackStatus', { id }), () => active)), 900);
      } catch (e) {
        if (active) {
          setAttempt(0);
          setError(workspaceError(e));
        }
      }
    }
    void check(start);
    return () => {
      active = false;
      clearTimeout(timer);
      // A cancelled new installation must not keep reconnecting in the background.
      if (draft && !connected) void start.then(() => api('stopSlack', { id })).catch(() => {});
    };
  }, [api, attempt, draft, id, request]);

  const busy = saving || (!!attempt && !error);
  return (
    <form
      onSubmit={async (event) => {
        event.preventDefault();
        if (busy) return;
        const fields = new FormData(event.currentTarget);
        setSaving(true);
        try {
          if (draft) {
            await api('configureSlack', { id, ...Object.fromEntries(fields) });
          }
          setError('');
          setAttempt((n) => n + 1);
        } catch (e) {
          setError(workspaceError(e));
        } finally {
          setSaving(false);
        }
      }}
    >
      {draft && (
        <fieldset disabled={busy}>
          <SlackFields />
        </fieldset>
      )}
      {error && <span role="alert">{error}</span>}
      <button className="bot-primary" disabled={busy} type="submit">
        {busy && <LoaderCircle className="spin" size={15} />}
        {t(busy ? 'connecting' : error ? 'retry' : 'connect')}
      </button>
    </form>
  );
}

// Only the originating window receives this live request. History contains
// the account reference and receipt, never the QR matrix or Slack fields.
export function BotConnection({ request }: { request: Connection }) {
  const { service, account, draft } = request.effect;
  const api = useCallback<WorkspaceApi>(
    (op, args) => workspaceApi(op, { ...(args as object), hostId: request.hostId }),
    [request.hostId],
  );
  const { extensions, failed, operations, change, recheck } = useConnectorInstallations(api);
  const worker = extensionFor(service);
  const extension = extensions?.[worker];
  const ready = extension?.ready;
  const operation = operations[worker];
  useEffect(() => {
    if (extension?.external) request.finish({ status: 'failed', error: t('feishuExternal') });
    else if (ready === false && !operation) void change(worker, 'install');
  }, [extension, operation, worker, request]);
  if (extension?.external) return null;
  return (
    <div className="bot-connection">
      {failed || operation?.error ? (
        <>
          <span role="alert">{operation?.error || t('checkFailed')}</span>
          <button className="bot-link" onClick={failed ? recheck : () => void change(worker, 'install')}>
            {t('retry')}
          </button>
        </>
      ) : !ready ? (
        <span role="status">
          <LoaderCircle className="spin" size={16} />
          {t(operation ? 'installing' : 'checking')} · {providerName(service)}
        </span>
      ) : service !== 'slack' ? (
        <FeishuScan
          service={service}
          api={api}
          account={account}
          draftId={draft}
          close={() => request.finish({ status: 'applied', actual: 'connected' })}
        />
      ) : (
        <SlackConnection api={api} request={request} />
      )}
      <button className="bot-cancel" type="button" onClick={() => request.finish({ status: 'cancelled' })}>
        {t('cancelEdit')}
      </button>
    </div>
  );
}
