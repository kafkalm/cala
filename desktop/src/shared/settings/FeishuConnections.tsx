import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  AlertTriangle,
  Check,
  ChevronDown,
  Ellipsis,
  Folder,
  Link2,
  LoaderCircle,
  Plus,
  Search,
} from 'lucide-react';
import { Popover } from '@base-ui/react/popover';
import { uiText } from '../../i18n';
import { workspaceError, type WorkspaceApi } from '../../api/workspace';
import { Puffin } from '../bot/Puffin';
import { AccountLabel, ConnectionIcon } from './ConnectionIcon';
import { FeishuQrCode } from './ConnectDialog';
import { providerName, type Provider } from './ConnectorInstall';
import {
  formatCountdown,
  normalizeRoute,
  normalizeRouteDetail,
  readProjectGroupMap,
  type FeishuEligibleProject,
  type FeishuRouteDetail,
  type FeishuRouteSummary,
  type ProjectGroupInfo,
} from './feishuRoute';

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
  readOnly?: boolean;
  usable: boolean;
  disabled: boolean;
  busy: string;
  rowError?: { key: string; message: string };
  onToggle: (row: FeishuConnection) => void;
  onConnect: (row: FeishuConnection) => void;
  onAdd: (provider: Provider) => void;
  onChanged: () => void;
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

function ProjectMultiPicker({
  api,
  bot,
  route,
  detail,
  projectMap,
  disabled,
  onDetail,
  onSaved,
}: {
  api: WorkspaceApi;
  bot: FeishuConnection;
  route: FeishuRouteSummary;
  detail?: FeishuRouteDetail;
  projectMap: Record<string, ProjectMeta>;
  disabled: boolean;
  onDetail: (id: string, value: FeishuRouteDetail) => void;
  onSaved: (id: string, nextIds: string[]) => void;
}) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState('');
  const [onlySelected, setOnlySelected] = useState(false);
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');
  const [pendingConfirm, setPendingConfirm] = useState<{
    message: string;
    nextIds: string[];
  } | null>(null);
  const searchRef = useRef<HTMLInputElement>(null);

  const selectedIds = route.project_ids;
  const projects = detail?.projects ?? [];
  const groupNames = detail?.group_names;
  const projectGroupMap = useMemo(() => (open ? readProjectGroupMap() : {}), [open]);

  const loadDetail = useCallback(async () => {
    setLoading(true);
    setError('');
    try {
      const raw = await api<Record<string, unknown>>('feishuRoute', { id: bot.id });
      onDetail(bot.id, normalizeRouteDetail(raw));
    } catch (e) {
      setError(workspaceError(e));
    } finally {
      setLoading(false);
    }
  }, [api, bot.id, onDetail]);

  useEffect(() => {
    if (!open) return;
    setQuery('');
    setOnlySelected(false);
    setPendingConfirm(null);
    setError('');
    void loadDetail();
  }, [open, loadDetail]);

  const commit = useCallback(
    async (nextIds: string[]) => {
      setSaving(true);
      setError('');
      setPendingConfirm(null);
      const prevIds = route.project_ids;
      onSaved(bot.id, nextIds);
      try {
        await api('saveFeishuRoute', {
          id: bot.id,
          role: 'project',
          project_ids: nextIds,
          visibility: route.visibility,
        });
        // Refresh bound groups after cascading unbinds
        const raw = await api<Record<string, unknown>>('feishuRoute', { id: bot.id });
        onDetail(bot.id, normalizeRouteDetail(raw));
      } catch (e) {
        onSaved(bot.id, prevIds);
        setError(workspaceError(e));
      } finally {
        setSaving(false);
      }
    },
    [api, bot.id, onDetail, onSaved, route.project_ids, route.visibility],
  );

  function toggleProject(project: FeishuEligibleProject) {
    if (saving) return;
    const exists = selectedIds.includes(project.id);
    if (exists) {
      const nextIds = selectedIds.filter((id) => id !== project.id);
      const boundCount = project.groups?.length ?? 0;
      if (boundCount > 0) {
        setPendingConfirm({
          message: uiText('confirmUncheckBoundProject', { name: project.name, count: boundCount }),
          nextIds,
        });
        return;
      }
      void commit(nextIds);
    } else {
      void commit([...selectedIds, project.id]);
    }
  }

  function handleClear() {
    if (saving || selectedIds.length === 0) return;
    const boundCount = projects
      .filter((p) => selectedIds.includes(p.id))
      .reduce((sum, p) => sum + (p.groups?.length ?? 0), 0);
    if (boundCount > 0) {
      setPendingConfirm({
        message: uiText('confirmClearBoundProjects', { count: boundCount }),
        nextIds: [],
      });
      return;
    }
    void commit([]);
  }

  const multiSpace = useMemo(() => new Set(projects.map((p) => p.space)).size > 1, [projects]);

  const grouped = useMemo(() => {
    const q = query.trim().toLowerCase();
    const bySpace = new Map<string, FeishuEligibleProject[]>();
    for (const p of projects) {
      if (onlySelected && !selectedIds.includes(p.id)) continue;
      const pg = projectGroupMap[p.id];
      if (
        q &&
        !p.name.toLowerCase().includes(q) &&
        !p.space.toLowerCase().includes(q) &&
        !(pg?.name.toLowerCase().includes(q) ?? false)
      ) {
        continue;
      }
      const list = bySpace.get(p.space) ?? [];
      list.push(p);
      bySpace.set(p.space, list);
    }

    return [...bySpace.entries()].map(([space, items]) => {
      const subMap = new Map<string, { group: ProjectGroupInfo; items: FeishuEligibleProject[] }>();
      const ungrouped: FeishuEligibleProject[] = [];
      for (const p of items) {
        const pg = projectGroupMap[p.id];
        if (!pg) {
          ungrouped.push(p);
          continue;
        }
        const entry = subMap.get(pg.id) ?? { group: pg, items: [] };
        entry.items.push(p);
        subMap.set(pg.id, entry);
      }
      const subgroups = [...subMap.values()].sort((a, b) => a.group.order - b.group.order);
      return { space, subgroups, ungrouped };
    });
  }, [projects, query, onlySelected, selectedIds, projectGroupMap]);

  const resolvedSelected = selectedIds.map(
    (id) => detail?.projects.find((p) => p.id === id) ?? projectMap[id] ?? { id, name: id, icon: null, space: '' },
  );
  const first = resolvedSelected[0];
  const extraCount = Math.max(0, resolvedSelected.length - 1);
  const titleText = resolvedSelected.length
    ? resolvedSelected.map((p) => p.name).join('、')
    : uiText('selectProjects');

  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger
        type="button"
        disabled={disabled}
        className={`feishu-proj-trigger${selectedIds.length === 0 ? ' is-empty' : ''}`}
        title={titleText}
        aria-label={titleText}
      >
        {first ? (
          <>
            <ProjectIcon icon={first.icon} />
            <span className="feishu-proj-name">{first.name}</span>
            {extraCount > 0 && <span className="feishu-proj-plus">+{extraCount}</span>}
          </>
        ) : (
          <span className="feishu-proj-name">{uiText('selectProjects')}</span>
        )}
        {saving ? (
          <LoaderCircle size={13} className="status-spin feishu-proj-chev" />
        ) : (
          <ChevronDown size={13} className="feishu-proj-chev" aria-hidden="true" />
        )}
      </Popover.Trigger>
      <Popover.Portal container={document.querySelector('.workspace-app')}>
        <Popover.Positioner className="base-positioner" align="start" sideOffset={6} collisionPadding={10}>
          <Popover.Popup className="base-popup feishu-proj-popover" initialFocus={searchRef}>
            <div className="feishu-pop-search-wrap">
              <Search size={14} aria-hidden="true" />
              <input
                ref={searchRef}
                type="search"
                className="feishu-pop-search"
                placeholder={uiText('searchProjectsPlaceholder')}
                aria-label={uiText('searchProjects')}
                value={query}
                onChange={(e) => setQuery(e.target.value)}
              />
            </div>

            <div className="feishu-pop-meta">
              <button
                type="button"
                className={`feishu-pop-filter${onlySelected ? ' is-active' : ''}`}
                aria-pressed={onlySelected}
                onClick={() => setOnlySelected((v) => !v)}
              >
                {uiText('selectedCount', { count: selectedIds.length })}
                {onlySelected ? ` · ${uiText('onlySelected')}` : ''}
              </button>
              {selectedIds.length > 0 && (
                <button
                  type="button"
                  className="feishu-pop-clear"
                  disabled={saving}
                  onClick={handleClear}
                >
                  {uiText('clear')}
                </button>
              )}
            </div>

            {pendingConfirm && (
              <div className="feishu-pop-confirm" role="alert">
                <span>{pendingConfirm.message}</span>
                <div className="feishu-pop-confirm-actions">
                  <button
                    type="button"
                    className="settings-button settings-cancel"
                    disabled={saving}
                    onClick={() => setPendingConfirm(null)}
                  >
                    {uiText('cancelEdit')}
                  </button>
                  <button
                    type="button"
                    className="settings-button settings-destructive"
                    disabled={saving}
                    onClick={() => void commit(pendingConfirm.nextIds)}
                  >
                    {uiText('confirmUnbind')}
                  </button>
                </div>
              </div>
            )}

            {error && (
              <p className="settings-error feishu-pop-error" role="alert">
                {error}
              </p>
            )}

            <div className="feishu-pop-list" role="listbox" aria-multiselectable="true">
              {loading && projects.length === 0 ? (
                <div className="feishu-pop-empty">
                  <LoaderCircle size={14} className="status-spin" />
                  <span>{uiText('loading')}</span>
                </div>
              ) : grouped.length === 0 ? (
                <div className="feishu-pop-empty">
                  {onlySelected ? uiText('noSelectedProjects') : uiText('noMatchingProjects')}
                </div>
              ) : (
                grouped.map(({ space, subgroups, ungrouped }) => {
                  const renderOption = (p: FeishuEligibleProject, nested = false) => {
                    const checked = selectedIds.includes(p.id);
                    const boundGroups = p.groups ?? [];
                    const groupCount = boundGroups.length;
                    const groupTip = boundGroups
                      .map((gid) => {
                        const nm = groupNames?.[gid];
                        return nm ? `${nm} (${gid})` : gid;
                      })
                      .join('\n');
                    return (
                      <button
                        key={p.id}
                        type="button"
                        role="option"
                        aria-selected={checked}
                        className={`feishu-pop-item${checked ? ' is-checked' : ''}${nested ? ' is-nested' : ''}`}
                        disabled={saving}
                        onClick={() => toggleProject(p)}
                      >
                        <span className={`feishu-checkbox${checked ? ' is-checked' : ''}`} aria-hidden="true">
                          {checked && <Check size={11} strokeWidth={3} />}
                        </span>
                        <ProjectIcon icon={p.icon} />
                        <span className="feishu-pop-item-name">{p.name}</span>
                        {groupCount > 0 && (
                          <span className="feishu-bound-chip" title={groupTip}>
                            <Link2 size={10} aria-hidden="true" />
                            {uiText('boundGroupCount', { count: groupCount })}
                          </span>
                        )}
                      </button>
                    );
                  };
                  return (
                    <div key={space} className="feishu-pop-group">
                      {multiSpace && <div className="feishu-pop-space">{space}</div>}
                      {subgroups.map(({ group, items }) => (
                        <div key={group.id} className="feishu-pop-subgroup">
                          <div className={`feishu-pop-sublabel${multiSpace ? ' is-l2' : ''}`}>
                            <span className="feishu-proj-emoji" aria-hidden="true">
                              {group.icon}
                            </span>
                            <span>{group.name}</span>
                          </div>
                          {items.map((p) => renderOption(p, multiSpace))}
                        </div>
                      ))}
                      {ungrouped.length > 0 && (
                        <div className={subgroups.length > 0 ? 'feishu-pop-ungrouped' : undefined}>
                          {ungrouped.map((p) => renderOption(p, false))}
                        </div>
                      )}
                    </div>
                  );
                })
              )}
            </div>
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}

function BotRoleMenu({
  api,
  bot,
  route,
  calaBot,
  detail,
  disabled,
  onDetail,
  onChanged,
}: {
  api: WorkspaceApi;
  bot: FeishuConnection;
  route: FeishuRouteSummary;
  calaBot?: FeishuConnection;
  detail?: FeishuRouteDetail;
  disabled: boolean;
  onDetail: (id: string, value: FeishuRouteDetail) => void;
  onChanged: () => void;
}) {
  const [open, setOpen] = useState(false);
  const [confirmText, setConfirmText] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');

  useEffect(() => {
    if (!open) {
      setConfirmText('');
      setError('');
    }
  }, [open]);

  const isPersonal = route.role === 'personal';

  async function applySwitch(toPersonal: boolean) {
    setBusy(true);
    setError('');
    try {
      await api('saveFeishuRoute', {
        id: bot.id,
        role: toPersonal ? 'personal' : 'project',
        project_ids: [],
        visibility: 'private',
        authorize: toPersonal ? undefined : false,
        replace_personal: toPersonal ? true : undefined,
      });
      setOpen(false);
      onChanged();
    } catch (e) {
      setError(workspaceError(e));
    } finally {
      setBusy(false);
    }
  }

  async function handleAction() {
    if (isPersonal) {
      const hasAuth = !!route.grant && route.authorization?.phase !== 'idle';
      if (hasAuth) {
        setConfirmText(uiText('confirmSwitchToProjectBot', { name: bot.name }));
        return;
      }
      await applySwitch(false);
      return;
    }

    // Promoting project bot to Cala Bot: check existing Cala Bot or bound groups
    let boundCount = (detail?.projects ?? []).reduce((sum, p) => sum + (p.groups?.length ?? 0), 0);
    if (!detail && route.project_ids.length > 0) {
      setBusy(true);
      try {
        const raw = await api<Record<string, unknown>>('feishuRoute', { id: bot.id });
        const loaded = normalizeRouteDetail(raw);
        onDetail(bot.id, loaded);
        boundCount = loaded.projects.reduce((sum, p) => sum + (p.groups?.length ?? 0), 0);
      } catch {
        // Proceed with best-effort check
      } finally {
        setBusy(false);
      }
    }

    if (calaBot && calaBot.id !== bot.id) {
      const base = uiText('confirmReplaceCalaBot', { name: calaBot.name });
      setConfirmText(
        boundCount > 0 ? `${base} ${uiText('confirmPromoteBoundBot', { name: bot.name, count: boundCount })}` : base,
      );
      return;
    }
    if (boundCount > 0) {
      setConfirmText(uiText('confirmPromoteBoundBot', { name: bot.name, count: boundCount }));
      return;
    }
    await applySwitch(true);
  }

  return (
    <Popover.Root open={open} onOpenChange={(next) => !busy && setOpen(next)}>
      <Popover.Trigger
        type="button"
        className="settings-button feishu-more-btn"
        disabled={disabled}
        aria-label={uiText('moreOptionsFor') + bot.name}
      >
        <Ellipsis size={15} aria-hidden="true" />
      </Popover.Trigger>
      <Popover.Portal container={document.querySelector('.workspace-app')}>
        <Popover.Positioner className="base-positioner" align="end" sideOffset={6} collisionPadding={10}>
          <Popover.Popup className="base-popup feishu-role-menu">
            {confirmText ? (
              <div className="feishu-role-confirm">
                <p>{confirmText}</p>
                {error && (
                  <p className="settings-error" role="alert">
                    {error}
                  </p>
                )}
                <footer>
                  <button
                    type="button"
                    className="settings-button settings-cancel"
                    disabled={busy}
                    onClick={() => setOpen(false)}
                  >
                    {uiText('cancelEdit')}
                  </button>
                  <button
                    type="button"
                    className="settings-button settings-primary"
                    disabled={busy}
                    onClick={() => void applySwitch(!isPersonal)}
                  >
                    {busy && <LoaderCircle size={13} className="status-spin" />}
                    {!isPersonal && calaBot ? uiText('confirmReplace') : uiText('confirmAction')}
                  </button>
                </footer>
              </div>
            ) : (
              <>
                <button
                  type="button"
                  className="feishu-role-item"
                  disabled={busy}
                  onClick={() => void handleAction()}
                >
                  {busy && <LoaderCircle size={13} className="status-spin" />}
                  {isPersonal ? uiText('switchToProjectBot') : uiText('setAsCalaBot')}
                </button>
                {error && (
                  <p className="settings-error feishu-pop-error" role="alert">
                    {error}
                  </p>
                )}
              </>
            )}
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}

function LinkCalaBotMenu({
  api,
  projectBots,
  disabled,
  onAdd,
  onChanged,
}: {
  api: WorkspaceApi;
  projectBots: FeishuConnection[];
  disabled: boolean;
  onAdd: (provider: Provider) => void;
  onChanged: () => void;
}) {
  const [open, setOpen] = useState(false);
  const [pendingBot, setPendingBot] = useState<{ bot: FeishuConnection; boundCount: number } | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');

  useEffect(() => {
    if (!open) {
      setPendingBot(null);
      setError('');
    }
  }, [open]);

  async function promote(bot: FeishuConnection, skipCheck = false) {
    setBusy(true);
    setError('');
    try {
      if (!skipCheck) {
        const raw = await api<Record<string, unknown>>('feishuRoute', { id: bot.id });
        const detail = normalizeRouteDetail(raw);
        const boundCount = detail.projects.reduce((sum, p) => sum + (p.groups?.length ?? 0), 0);
        if (boundCount > 0) {
          setPendingBot({ bot, boundCount });
          setBusy(false);
          return;
        }
      }
      await api('saveFeishuRoute', {
        id: bot.id,
        role: 'personal',
        project_ids: [],
        visibility: 'private',
        replace_personal: true,
      });
      setOpen(false);
      onChanged();
    } catch (e) {
      setError(workspaceError(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Popover.Root open={open} onOpenChange={(next) => !busy && setOpen(next)}>
      <Popover.Trigger type="button" className="settings-button feishu-link-btn" disabled={disabled}>
        <Plus size={14} aria-hidden="true" />
        <span>{uiText('linkBot')}</span>
        <ChevronDown size={13} aria-hidden="true" />
      </Popover.Trigger>
      <Popover.Portal container={document.querySelector('.workspace-app')}>
        <Popover.Positioner className="base-positioner" align="end" sideOffset={6} collisionPadding={10}>
          <Popover.Popup className="base-popup feishu-role-menu">
            {pendingBot ? (
              <div className="feishu-role-confirm">
                <p>
                  {uiText('confirmPromoteBoundBot', {
                    name: pendingBot.bot.name,
                    count: pendingBot.boundCount,
                  })}
                </p>
                {error && (
                  <p className="settings-error" role="alert">
                    {error}
                  </p>
                )}
                <footer>
                  <button
                    type="button"
                    className="settings-button settings-cancel"
                    disabled={busy}
                    onClick={() => setPendingBot(null)}
                  >
                    {uiText('cancelEdit')}
                  </button>
                  <button
                    type="button"
                    className="settings-button settings-primary"
                    disabled={busy}
                    onClick={() => void promote(pendingBot.bot, true)}
                  >
                    {busy && <LoaderCircle size={13} className="status-spin" />}
                    {uiText('confirmAction')}
                  </button>
                </footer>
              </div>
            ) : (
              <>
                {projectBots.map((b) => (
                  <button
                    key={b.id}
                    type="button"
                    className="feishu-role-item"
                    disabled={busy}
                    onClick={() => void promote(b)}
                  >
                    <BotAvatar row={b} />
                    <AccountLabel account={{ brand: b.brand ?? 'feishu', name: b.name }} />
                  </button>
                ))}
                {projectBots.length > 0 && <div className="feishu-menu-sep" />}
                {(['feishu', 'lark'] as const).map((provider) => (
                  <button
                    key={provider}
                    type="button"
                    className="feishu-role-item"
                    disabled={busy}
                    onClick={() => {
                      setOpen(false);
                      onAdd(provider);
                    }}
                  >
                    <ConnectionIcon kind="feishu" />
                    <span>
                      {uiText('add')} {providerName(provider)}
                    </span>
                  </button>
                ))}
                {error && (
                  <p className="settings-error feishu-pop-error" role="alert">
                    {error}
                  </p>
                )}
              </>
            )}
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}

export function FeishuConnections({
  api,
  rows,
  readOnly,
  usable,
  disabled,
  busy,
  rowError,
  onToggle,
  onConnect,
  onAdd,
  onChanged,
}: Props) {
  const [routes, setRoutes] = useState<Record<string, FeishuRouteSummary>>({});
  const [details, setDetails] = useState<Record<string, FeishuRouteDetail>>({});
  const [projectMap, setProjectMap] = useState<Record<string, ProjectMeta>>({});
  const [botFilter, setBotFilter] = useState('');
  const [calaBusy, setCalaBusy] = useState(false);
  const [calaError, setCalaError] = useState('');
  const [now, setNow] = useState(() => Date.now());
  const [iosExpanded, setIosExpanded] = useState<string | null>(null);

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

  const handleSavedProjects = useCallback((id: string, nextIds: string[]) => {
    setRoutes((prev) => {
      const current = prev[id] ?? { role: 'project', project_ids: [], visibility: 'private' as const };
      return { ...prev, [id]: { ...current, role: 'project', project_ids: nextIds } };
    });
  }, []);

  // Hydrate routes from catalog summaries, and fetch route details for missing routes or project names
  useEffect(() => {
    const nextRoutes: Record<string, FeishuRouteSummary> = {};
    const needFetch: string[] = [];
    for (const row of rows) {
      if (row.route) {
        const normalized = normalizeRoute(row.route);
        nextRoutes[row.id] = normalized;
        if (normalized.role === 'project' && normalized.project_ids.some((pid) => !projectMap[pid])) {
          needFetch.push(row.id);
        }
      } else {
        needFetch.push(row.id);
      }
    }
    if (Object.keys(nextRoutes).length > 0) {
      setRoutes((prev) => {
        const merged = { ...prev };
        for (const [id, r] of Object.entries(nextRoutes)) {
          // Preserve active scan QR state if already polling the same grant
          const existing = prev[id];
          if (existing?.grant && existing.grant === r.grant && existing.authorization?.qr) {
            merged[id] = { ...r, authorization: { ...r.authorization, ...existing.authorization } };
          } else {
            merged[id] = r;
          }
        }
        return merged;
      });
    }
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
  const projectBots = useMemo(() => rows.filter((row) => row.id !== calaBot?.id), [rows, calaBot]);

  // Poll Cala Bot user authorization while starting or waiting for QR scan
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

  // Live 1s countdown while QR is displayed
  const qrExpires = calaRoute?.authorization?.phase === 'scan' ? calaRoute.authorization.expires : undefined;
  useEffect(() => {
    if (!qrExpires) return;
    setNow(Date.now());
    const id = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(id);
  }, [qrExpires]);

  async function updateCalaBot(patch: { visibility?: 'private' | 'original'; authorize?: boolean }) {
    if (!calaBot || !calaRoute || calaBusy) return;
    setCalaBusy(true);
    setCalaError('');
    try {
      const nextVis = patch.visibility ?? calaRoute.visibility;
      await api('saveFeishuRoute', {
        id: calaBot.id,
        role: 'personal',
        visibility: nextVis,
        ...(patch.authorize !== undefined ? { authorize: patch.authorize } : {}),
      });
      const raw = await api<Record<string, unknown>>('feishuRoute', { id: calaBot.id });
      handleDetail(calaBot.id, normalizeRouteDetail(raw));
      onChanged();
    } catch (e) {
      setCalaError(workspaceError(e));
    } finally {
      setCalaBusy(false);
    }
  }

  // iOS Read-Only layout
  if (readOnly) {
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
                ? uiText('needSendPermission')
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

        {projectBots.length > 0 && (
          <section className="feishu-ios-section">
            <h3 className="feishu-ios-heading">{uiText('projectBots')}</h3>
            {projectBots.map((bot) => {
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
              const expanded = iosExpanded === bot.id;
              return (
                <div key={bot.id} className="feishu-ios-bot">
                  <button
                    type="button"
                    className="feishu-ios-row feishu-ios-row-btn"
                    aria-expanded={resolved.length > 0 ? expanded : undefined}
                    onClick={() => resolved.length > 0 && setIosExpanded(expanded ? null : bot.id)}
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

  // Desktop Editable layout
  const filteredProjectBots = projectBots.filter(
    (b) => !botFilter.trim() || b.name.toLowerCase().includes(botFilter.trim().toLowerCase()),
  );

  const calaAuth = calaRoute?.authorization;
  const calaPending = calaBot ? busy === 'feishu/' + calaBot.id : false;
  const calaStatus = calaBot ? connectionStatus(calaBot) : undefined;
  const calaScanning = !!calaRoute?.grant && (calaAuth?.phase === 'starting' || calaAuth?.phase === 'scan' || !calaAuth?.phase);
  const calaNeedSend =
    !!calaRoute &&
    calaRoute.visibility === 'original' &&
    calaAuth?.phase === 'connected' &&
    calaAuth.canSend === false;
  const calaBrand = providerName(calaBot?.brand ?? 'feishu');
  const countdown = formatCountdown(calaAuth?.expires, now);

  return (
    <div className="feishu-body">
      {/* Top recessed panel: Cala Bot (Only you) */}
      {calaBot && calaRoute ? (
        <section className="feishu-cala-panel" aria-label={uiText('calaBot')}>
          <div className="feishu-cala-header">
            <div className="feishu-cala-title-group">
              <div className="feishu-cala-heading">
                <Puffin size={21} />
                <strong>{uiText('calaBot')}</strong>
                <span className="feishu-private-badge">{uiText('personalOnly')}</span>
              </div>
              <span className="feishu-cala-dot" aria-hidden="true">·</span>
              <div className="feishu-bot-identity">
                <BotAvatar row={calaBot} />
                <AccountLabel account={{ brand: calaBot.brand ?? 'feishu', name: calaBot.name }} />
              </div>
            </div>
            <div className="feishu-row-right">
              <span
                className="settings-status"
                aria-busy={calaPending}
                data-state={!calaPending && calaStatus?.connected ? 'connected' : 'idle'}
              >
                {calaPending ? <LoaderCircle size={14} className="status-spin" /> : uiText(calaStatus!.key)}
              </span>
              {usable && (
                <div className="settings-row-actions">
                  {calaBot.enabled && (
                    <button
                      className="settings-button connector-toggle"
                      type="button"
                      disabled={disabled || calaBusy}
                      onClick={() => onToggle(calaBot)}
                    >
                      {uiText('disconnect')}
                    </button>
                  )}
                  {(!calaBot.enabled || calaBot.phase === 'scan') && (
                    <button
                      className="settings-button connector-toggle"
                      type="button"
                      disabled={disabled || calaBusy}
                      onClick={() => onConnect(calaBot)}
                    >
                      {uiText('connect')}
                    </button>
                  )}
                  <BotRoleMenu
                    api={api}
                    bot={calaBot}
                    route={calaRoute}
                    calaBot={calaBot}
                    detail={details[calaBot.id]}
                    disabled={disabled || calaBusy}
                    onDetail={handleDetail}
                    onChanged={onChanged}
                  />
                </div>
              )}
            </div>
          </div>

          {usable && (
            <>
              <div className="feishu-cala-setting">
                <span className="feishu-setting-label">{uiText('replyVisibility')}</span>
                <div className="feishu-segmented" role="group" aria-label={uiText('replyVisibility')}>
                  <button
                    type="button"
                    aria-pressed={calaRoute.visibility === 'private'}
                    disabled={disabled || calaBusy}
                    onClick={() => calaRoute.visibility !== 'private' && void updateCalaBot({ visibility: 'private' })}
                  >
                    {uiText('replyPrivate')}
                  </button>
                  <button
                    type="button"
                    aria-pressed={calaRoute.visibility === 'original'}
                    disabled={disabled || calaBusy}
                    onClick={() => calaRoute.visibility !== 'original' && void updateCalaBot({ visibility: 'original' })}
                  >
                    {uiText('replyOriginal')}
                  </button>
                </div>
              </div>

              <div className="feishu-cala-setting">
                <span className="feishu-setting-label">
                  {uiText('personalCommand')} <code className="feishu-cmd-chip">/ai</code>
                </span>
                <div className="settings-row-actions">
                  {calaScanning ? (
                    <span className="settings-status">
                      <LoaderCircle size={13} className="status-spin" />
                      {uiText('waitingForScan')}
                    </span>
                  ) : calaNeedSend ? (
                    <>
                      <span className="feishu-warn-status">
                        <AlertTriangle size={13} aria-hidden="true" />
                        {uiText('needSendPermission')}
                      </span>
                      <button
                        type="button"
                        className="settings-button feishu-warn-btn"
                        disabled={disabled || calaBusy}
                        onClick={() => void updateCalaBot({ authorize: true })}
                      >
                        {uiText('rescan')}
                      </button>
                    </>
                  ) : calaAuth?.phase === 'connected' ? (
                    <>
                      <span className="settings-status" data-state="connected">
                        {calaAuth.canSend ? uiText('authorizedCanSend') : uiText('authorized')}
                      </span>
                      <button
                        type="button"
                        className="settings-button"
                        disabled={disabled || calaBusy}
                        onClick={() => void updateCalaBot({ authorize: false })}
                      >
                        {uiText('disableAuth')}
                      </button>
                    </>
                  ) : calaAuth?.phase === 'error' ? (
                    <>
                      <span className="feishu-error-inline" role="alert">
                        {calaAuth.message || uiText('connectionFailed')}
                      </span>
                      <button
                        type="button"
                        className="settings-button"
                        disabled={disabled || calaBusy}
                        onClick={() => void updateCalaBot({ authorize: true })}
                      >
                        {uiText('reauthorize')}
                      </button>
                    </>
                  ) : (
                    <button
                      type="button"
                      className="settings-button"
                      disabled={disabled || calaBusy}
                      onClick={() => void updateCalaBot({ authorize: true })}
                    >
                      {uiText('scanToAuthorize')}
                    </button>
                  )}
                </div>
              </div>

              {calaScanning && (
                <div className="feishu-inline-qr">
                  <div className="feishu-qr-frame">
                    {calaAuth?.phase === 'scan' && calaAuth.qr ? (
                      <FeishuQrCode
                        qr={calaAuth.qr}
                        size={calaAuth.size}
                        phase="scan"
                        brand={calaBrand}
                        targetWidth={112}
                      />
                    ) : (
                      <LoaderCircle size={22} className="status-spin" />
                    )}
                  </div>
                  <div className="feishu-qr-details">
                    <strong>{uiText('scanWithBrandToAuthorize', { brand: calaBrand })}</strong>
                    <span className="feishu-qr-status">
                      <LoaderCircle size={13} className="status-spin" />
                      {uiText('waitingForScan')}
                      {countdown ? ` · ${countdown}` : ''}
                    </span>
                    <div>
                      <button
                        type="button"
                        className="settings-button"
                        disabled={calaBusy}
                        onClick={() => void updateCalaBot({ authorize: false })}
                      >
                        {uiText('cancelEdit')}
                      </button>
                    </div>
                  </div>
                </div>
              )}
            </>
          )}

          {(calaError || rowError?.key === 'feishu/' + calaBot.id) && (
            <p className="settings-error feishu-cala-error" role="alert">
              {calaError || rowError?.message}
            </p>
          )}
        </section>
      ) : (
        usable && (
          <div className="feishu-cala-panel is-empty">
            <div className="feishu-cala-heading">
              <Puffin size={18} />
              <strong>{uiText('calaBot')}</strong>
              <span className="feishu-private-badge">{uiText('personalOnly')}</span>
            </div>
            <LinkCalaBotMenu
              api={api}
              projectBots={projectBots}
              disabled={disabled}
              onAdd={onAdd}
              onChanged={onChanged}
            />
          </div>
        )
      )}

      {/* Bottom section: Project Bots */}
      {projectBots.length > 0 && (
        <section className="feishu-project-bots" aria-label={uiText('projectBots')}>
          <div className="feishu-subhead">
            <span>{uiText('projectBots')}</span>
            <span className="item-count">{projectBots.length}</span>
            <i className="feishu-subhead-line" aria-hidden="true" />
            {projectBots.length >= 6 && (
              <label className="feishu-inline-filter">
                <Search size={13} aria-hidden="true" />
                <input
                  type="search"
                  placeholder={uiText('filterBotsPlaceholder')}
                  aria-label={uiText('filterBotsPlaceholder')}
                  value={botFilter}
                  onChange={(e) => setBotFilter(e.target.value)}
                />
              </label>
            )}
          </div>

          {filteredProjectBots.length === 0 ? (
            <div className="feishu-list-empty">{uiText('noMatchingBots')}</div>
          ) : (
            filteredProjectBots.map((row) => {
              const pending = busy === 'feishu/' + row.id;
              const st = connectionStatus(row);
              const route = routeFor(row);
              return (
                <div className="feishu-project-row" key={row.id}>
                  <div className="feishu-bot-identity">
                    <BotAvatar row={row} />
                    <AccountLabel account={{ brand: row.brand ?? 'feishu', name: row.name }} />
                  </div>

                  <div className="feishu-proj-col">
                    {usable && (
                      <ProjectMultiPicker
                        api={api}
                        bot={row}
                        route={route}
                        detail={details[row.id]}
                        projectMap={projectMap}
                        disabled={disabled}
                        onDetail={handleDetail}
                        onSaved={handleSavedProjects}
                      />
                    )}
                  </div>

                  <span
                    className="settings-status feishu-status-col"
                    aria-busy={pending}
                    data-state={!pending && st.connected ? 'connected' : 'idle'}
                  >
                    {pending ? <LoaderCircle size={14} className="status-spin" /> : uiText(st.key)}
                  </span>

                  {usable && (
                    <div className="settings-row-actions feishu-ops-col">
                      {row.enabled && (
                        <button
                          className="settings-button connector-toggle"
                          type="button"
                          disabled={disabled}
                          onClick={() => onToggle(row)}
                        >
                          {uiText('disconnect')}
                        </button>
                      )}
                      {(!row.enabled || row.phase === 'scan') && (
                        <button
                          className="settings-button connector-toggle"
                          type="button"
                          disabled={disabled}
                          onClick={() => onConnect(row)}
                        >
                          {uiText('connect')}
                        </button>
                      )}
                      <BotRoleMenu
                        api={api}
                        bot={row}
                        route={route}
                        calaBot={calaBot}
                        detail={details[row.id]}
                        disabled={disabled}
                        onDetail={handleDetail}
                        onChanged={onChanged}
                      />
                    </div>
                  )}

                  {rowError?.key === 'feishu/' + row.id && (
                    <span role="alert" className="settings-error feishu-row-error">
                      {rowError.message}
                    </span>
                  )}
                </div>
              );
            })
          )}
        </section>
      )}
    </div>
  );
}
