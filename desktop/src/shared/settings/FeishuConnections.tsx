import { useCallback, useEffect, useMemo, useState } from 'react';
import { Folder } from 'lucide-react';
import { uiText } from '../../i18n';
import type { WorkspaceApi } from '../../api/workspace';
import { AccountLabel } from './ConnectionIcon';
import { normalizeRoute, normalizeRouteDetail, type FeishuRouteDetail, type FeishuRouteSummary } from './feishuRoute';

export type FeishuConnection = {
  brand?: 'feishu' | 'lark';
  id: string;
  name: string;
  avatar_url?: string;
  profile_pending?: boolean;
  phase?: string;
  enabled?: boolean;
  route?: FeishuRouteSummary;
};

type Props = {
  api: WorkspaceApi;
  rows: FeishuConnection[];
};

type ProjectMeta = { id: string; name: string; icon?: string | null; space: string };

function BotAvatar({ row }: { row: FeishuConnection }) {
  if (!row.avatar_url) return null;
  return (
    <img
      key={row.avatar_url}
      className="connector-avatar"
      alt=""
      src={row.avatar_url}
      loading="lazy"
      referrerPolicy="no-referrer"
      onError={(e) => {
        e.currentTarget.hidden = true;
      }}
    />
  );
}

function ProjectIcon({ icon }: { icon?: string | null }) {
  if (icon) return <span className="feishu-proj-emoji" aria-hidden="true">{icon}</span>;
  return <Folder size={13} className="feishu-proj-folder" aria-hidden="true" />;
}

function connectionStatus(row: FeishuConnection) {
  const connected = row.phase === 'connected';
  const connecting = ['starting', 'connecting', 'configure', 'scan'].includes(row.phase || '');
  const unknown = !row.phase || row.phase === 'unknown';
  const key = connected
    ? 'connected'
    : unknown
      ? 'unknown'
      : connecting
        ? 'connectingLabel'
        : row.phase === 'error' || row.enabled
          ? 'connectionFailed'
          : 'notConnectedLabel';
  return { connected, key } as const;
}

export function FeishuConnections({ api, rows }: Props) {
  const [routes, setRoutes] = useState<Record<string, FeishuRouteSummary>>({});
  const [details, setDetails] = useState<Record<string, FeishuRouteDetail>>({});
  const [projectMap, setProjectMap] = useState<Record<string, ProjectMeta>>({});
  const [expandedId, setExpandedId] = useState<string | null>(null);

  const handleDetail = useCallback((id: string, value: FeishuRouteDetail) => {
    setDetails((prev) => ({ ...prev, [id]: value }));
    setRoutes((prev) => ({ ...prev, [id]: value }));
    if (value.projects.length > 0) {
      setProjectMap((prev) => {
        const next = { ...prev };
        for (const p of value.projects) next[p.id] = { id: p.id, name: p.name, icon: p.icon, space: p.space };
        return next;
      });
    }
  }, []);

  // Hydrate routes from catalog summaries, and fetch route details for missing routes or project names
  useEffect(() => {
    const nextRoutes: Record<string, FeishuRouteSummary> = {};
    const needFetch: string[] = [];
    for (const row of rows) {
      if (row.route) {
        const normalized = normalizeRoute(row.route);
        nextRoutes[row.id] = normalized;
        if (normalized.project_ids.some((pid) => !projectMap[pid])) {
          needFetch.push(row.id);
        }
      } else {
        needFetch.push(row.id);
      }
    }
    if (Object.keys(nextRoutes).length) setRoutes(prev => ({ ...prev, ...nextRoutes }));
    if (needFetch.length === 0) return;
    let active = true;
    void Promise.all(
      needFetch.map(async (id) => {
        try {
          const raw = await api<Record<string, unknown>>('feishuRoute', { id });
          if (active) handleDetail(id, normalizeRouteDetail(raw));
        } catch {
          // Keep fallback summary if Core is temporarily unavailable
        }
      }),
    );
    return () => {
      active = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [api, rows, handleDetail]);

  const routeFor = useCallback(
    (row: FeishuConnection): FeishuRouteSummary =>
      routes[row.id] ?? (row.route ? normalizeRoute(row.route) : { role: 'project', project_ids: [], visibility: 'private' }),
    [routes],
  );

  const calaBot = useMemo(() => rows.find((row) => routeFor(row).role === 'personal'), [rows, routeFor]);
  const calaRoute = calaBot ? routeFor(calaBot) : undefined;

  // Reflect grants completed on another device.
  const calaAuthPhase = calaRoute?.authorization?.phase;
  const pollingCala = !!calaBot && !!calaRoute?.grant && (calaAuthPhase === 'starting' || calaAuthPhase === 'scan' || !calaAuthPhase);

  useEffect(() => {
    if (!pollingCala || !calaBot) return;
    let active = true;
    let timer: ReturnType<typeof setTimeout>;
    async function poll() {
      try {
        const raw = await api<Record<string, unknown>>('feishuRoute', { id: calaBot!.id });
        if (!active) return;
        const detail = normalizeRouteDetail(raw);
        handleDetail(calaBot!.id, detail);
        const phase = detail.authorization?.phase;
        if (detail.grant && (phase === 'starting' || phase === 'scan' || !phase)) {
          timer = setTimeout(() => void poll(), 900);
        }
      } catch {
        if (active) timer = setTimeout(() => void poll(), 2000);
      }
    }
    void poll();
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [api, calaBot, pollingCala, handleDetail]);

  return (
    <div className="feishu-ios-list">
      {calaBot && calaRoute && (
        <section className="feishu-ios-section">
          <h3 className="feishu-ios-heading">
            {uiText('calaBot')} · {uiText('personalOnly')}
          </h3>
          {(() => {
            const st = connectionStatus(calaBot);
            const auth = calaRoute.authorization;
            const needSend =
              calaRoute.visibility === 'original' && auth?.phase === 'connected' && auth.canSend === false;
            const authSummary = needSend
              ? auth.message || uiText('needSendPermission')
              : auth?.phase === 'connected'
                ? `/ai ${uiText('authorized')}`
                : auth?.phase === 'error'
                  ? auth.message || uiText('reauthorize')
                  : '';
            const visText = calaRoute.visibility === 'original' ? uiText('replyOriginal') : uiText('replyPrivate');
            return (
              <div className="feishu-ios-row">
                <div className="feishu-ios-identity">
                  <BotAvatar row={calaBot} />
                  <div className="feishu-ios-meta">
                    <strong>
                      <AccountLabel account={{ brand: calaBot.brand ?? 'feishu', name: calaBot.name }} />
                    </strong>
                    <small className={needSend ? 'is-warn' : undefined}>
                      {authSummary ? `${visText} · ${authSummary}` : visText}
                    </small>
                  </div>
                </div>
                <span className="settings-status" data-state={st.connected ? 'connected' : 'idle'}>
                  {uiText(st.key)}
                </span>
              </div>
            );
          })()}
        </section>
      )}

      {rows.length > 0 && (
        <section className="feishu-ios-section">
          <h3 className="feishu-ios-heading">{uiText('projectBots')}</h3>
          {rows.map((bot) => {
            const st = connectionStatus(bot);
            const r = routeFor(bot);
            const resolved = r.project_ids.map(
              (id) => details[bot.id]?.projects.find((p) => p.id === id) ?? projectMap[id] ?? { id, name: id, icon: null, space: '' },
            );
            const summary =
              resolved.length === 0
                ? uiText('noSelectedProjects')
                : resolved.length === 1
                  ? `${resolved[0].icon ? resolved[0].icon + ' ' : ''}${resolved[0].name}`
                  : uiText('projectCountSummary', {
                      name: `${resolved[0].icon ? resolved[0].icon + ' ' : ''}${resolved[0].name}`,
                      count: resolved.length,
                    });
            const expanded = expandedId === bot.id;
            return (
              <div key={bot.id} className="feishu-ios-bot">
                <button
                  type="button"
                  className="feishu-ios-row feishu-ios-row-btn"
                  aria-expanded={resolved.length > 0 ? expanded : undefined}
                  onClick={() => resolved.length > 0 && setExpandedId(expanded ? null : bot.id)}
                >
                  <div className="feishu-ios-identity">
                    <BotAvatar row={bot} />
                    <div className="feishu-ios-meta">
                      <strong>
                        <AccountLabel account={{ brand: bot.brand ?? 'feishu', name: bot.name }} />
                      </strong>
                      <small>{summary}</small>
                    </div>
                  </div>
                  <span className="settings-status" data-state={st.connected ? 'connected' : 'idle'}>
                    {uiText(st.key)}
                  </span>
                </button>
                {expanded && resolved.length > 0 && (
                  <div className="feishu-ios-pills">
                    {resolved.map((p) => (
                      <span key={p.id} className="feishu-ios-pill">
                        <ProjectIcon icon={p.icon} />
                        <span>{p.name}</span>
                      </span>
                    ))}
                  </div>
                )}
              </div>
            );
          })}
        </section>
      )}
    </div>
  );
}
