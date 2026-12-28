import React, { useCallback, useEffect, useMemo, useState } from 'react';
import { ChevronDown, Link2, LoaderCircle, Plus } from 'lucide-react';
import { Menu } from '@base-ui/react/menu';
import { uiText } from '../../i18n';
import { accountApi, type Account } from '../../api/accounts';
import { workspaceError } from '../../api/workspace';
import { AccountLabel, ConnectionIcon } from '../settings/ConnectionIcon';
import { normalizeRoute, type FeishuRouteSummary } from '../settings/feishuRoute';

export type FeishuChatBinding = {
  project_id: string;
  account: string;
  kind: string;
  target: string;
  name?: string | null;
};

type Props = {
  projectId: string;
  spaceId: string;
  hostId: string;
  accounts: Account[];
  bindings: FeishuChatBinding[];
  disabled?: boolean;
  onRefresh: () => void;
};

function splitAccount(accountKey: string): { ownerHostId: string; accountId: string } {
  const slash = accountKey.indexOf('/');
  if (slash > 0) return { ownerHostId: accountKey.slice(0, slash), accountId: accountKey.slice(slash + 1) };
  return { ownerHostId: '', accountId: accountKey };
}

export function FeishuProjectChannels({
  projectId,
  spaceId,
  hostId,
  accounts,
  bindings,
  disabled = false,
  onRefresh,
}: Props) {
  const [routes, setRoutes] = useState<Record<string, FeishuRouteSummary>>({});
  const [localBindings, setLocalBindings] = useState<FeishuChatBinding[]>(bindings);
  const [addingGroupFor, setAddingGroupFor] = useState<string | null>(null);
  const [chatInput, setChatInput] = useState('');
  const [confirmRemoveFor, setConfirmRemoveFor] = useState<string | null>(null);
  const [expandedGroups, setExpandedGroups] = useState<Record<string, boolean>>({});
  const [busyKey, setBusyKey] = useState('');
  const [error, setError] = useState('');

  useEffect(() => {
    setLocalBindings(bindings);
  }, [bindings]);

  useEffect(() => {
    const seeded: Record<string, FeishuRouteSummary> = {};
    const missing: Account[] = [];
    for (const acc of accounts) {
      if (acc.route) seeded[acc.id] = normalizeRoute(acc.route);
      else missing.push(acc);
    }
    if (Object.keys(seeded).length > 0) {
      setRoutes((prev) => ({ ...prev, ...seeded }));
    }
    if (missing.length === 0) return;
    let active = true;
    void Promise.all(
      missing.map(async (acc) => {
        try {
          const { ownerHostId, accountId } = splitAccount(acc.id);
          const raw = await accountApi<Record<string, unknown>>('feishuRoute', {
            id: accountId,
            ...(ownerHostId ? { hostId: ownerHostId } : {}),
          });
          if (active) {
            setRoutes((prev) => ({ ...prev, [acc.id]: normalizeRoute(raw) }));
          }
        } catch {
          // Keep default project route if unreachable
        }
      }),
    );
    return () => {
      active = false;
    };
  }, [accounts]);

  const routeFor = useCallback(
    (acc: Account): FeishuRouteSummary =>
      routes[acc.id] ?? (acc.route ? normalizeRoute(acc.route) : { role: 'project', project_ids: [], visibility: 'private' }),
    [routes],
  );

  const groupsByBot = useMemo(() => {
    const map: Record<string, { target: string; name?: string | null }[]> = {};
    for (const b of localBindings) {
      if (b.kind !== 'chat' || !b.target) continue;
      const list = map[b.account] ?? [];
      if (!list.some((item) => item.target === b.target)) {
        list.push({ target: b.target, name: b.name });
      }
      map[b.account] = list;
    }
    return map;
  }, [localBindings]);

  const projectBots = useMemo(
    () => accounts.filter((acc) => routeFor(acc).role !== 'personal'),
    [accounts, routeFor],
  );

  const enabledBots = useMemo(
    () =>
      projectBots.filter(
        (acc) => routeFor(acc).project_ids.includes(projectId) || (groupsByBot[acc.id]?.length ?? 0) > 0,
      ),
    [projectBots, routeFor, projectId, groupsByBot],
  );

  const availableBots = useMemo(
    () => projectBots.filter((acc) => !enabledBots.some((e) => e.id === acc.id)),
    [projectBots, enabledBots],
  );

  async function saveBotProjects(acc: Account, nextIds: string[]) {
    const { ownerHostId, accountId } = splitAccount(acc.id);
    const current = routeFor(acc);
    await accountApi('saveFeishuRoute', {
      id: accountId,
      ...(ownerHostId ? { hostId: ownerHostId } : {}),
      role: 'project',
      project_ids: nextIds,
      visibility: current.visibility,
    });
  }

  async function handleAddBot(acc: Account) {
    if (busyKey || disabled) return;
    setBusyKey('add:' + acc.id);
    setError('');
    const current = routeFor(acc);
    const nextIds = current.project_ids.includes(projectId) ? current.project_ids : [...current.project_ids, projectId];
    setRoutes((prev) => ({ ...prev, [acc.id]: { ...current, role: 'project', project_ids: nextIds } }));
    try {
      await saveBotProjects(acc, nextIds);
      onRefresh();
    } catch (e) {
      setRoutes((prev) => ({ ...prev, [acc.id]: current }));
      setError(workspaceError(e));
    } finally {
      setBusyKey('');
    }
  }

  async function handleRemoveBot(acc: Account) {
    if (busyKey || disabled) return;
    setBusyKey('rm:' + acc.id);
    setError('');
    setConfirmRemoveFor(null);
    const current = routeFor(acc);
    const prevGroups = groupsByBot[acc.id] ?? [];
    const prevBindings = localBindings;
    const nextIds = current.project_ids.filter((id) => id !== projectId);

    setRoutes((prev) => ({ ...prev, [acc.id]: { ...current, role: 'project', project_ids: nextIds } }));
    setLocalBindings((prev) => prev.filter((b) => !(b.account === acc.id && b.kind === 'chat')));

    try {
      await saveBotProjects(acc, nextIds);
      // Also clean up remote / external channel bindings if this project or bot lives across hosts
      if (prevGroups.length > 0 && (hostId || acc.id.includes('/'))) {
        await Promise.all(
          prevGroups.map(({ target }) =>
            accountApi('channelDestination', {
              host: hostId,
              project: projectId,
              space: spaceId,
              platform: 'feishu',
              account: acc.id,
              target,
              action: 'remove',
            }),
          ),
        );
      }
      onRefresh();
    } catch (e) {
      setRoutes((prev) => ({ ...prev, [acc.id]: current }));
      setLocalBindings(prevBindings);
      setError(workspaceError(e));
    } finally {
      setBusyKey('');
    }
  }

  async function handleBindGroup(acc: Account) {
    const target = chatInput.trim();
    if (!target || busyKey || disabled) return;
    if ((groupsByBot[acc.id] ?? []).some((item) => item.target === target)) {
      setAddingGroupFor(null);
      setChatInput('');
      return;
    }
    setBusyKey('bind:' + acc.id);
    setError('');
    const prevBindings = localBindings;
    const current = routeFor(acc);
    setLocalBindings((prev) => [...prev, { project_id: projectId, account: acc.id, kind: 'chat', target }]);
    if (!current.project_ids.includes(projectId)) {
      setRoutes((prev) => ({
        ...prev,
        [acc.id]: { ...current, role: 'project', project_ids: [...current.project_ids, projectId] },
      }));
    }
    try {
      await accountApi('channelDestination', {
        host: hostId,
        project: projectId,
        space: spaceId,
        platform: 'feishu',
        account: acc.id,
        target,
        action: 'add',
      });
      setAddingGroupFor(null);
      setChatInput('');
      onRefresh();
    } catch (e) {
      setLocalBindings(prevBindings);
      setRoutes((prev) => ({ ...prev, [acc.id]: current }));
      setError(workspaceError(e));
    } finally {
      setBusyKey('');
    }
  }

  async function handleUnbindGroup(acc: Account, target: string) {
    if (busyKey || disabled) return;
    setBusyKey(`unbind:${acc.id}:${target}`);
    setError('');
    const prevBindings = localBindings;
    setLocalBindings((prev) => prev.filter((b) => !(b.account === acc.id && b.kind === 'chat' && b.target === target)));
    try {
      await accountApi('channelDestination', {
        host: hostId,
        project: projectId,
        space: spaceId,
        platform: 'feishu',
        account: acc.id,
        target,
        action: 'remove',
      });
      onRefresh();
    } catch (e) {
      setLocalBindings(prevBindings);
      setError(workspaceError(e));
    } finally {
      setBusyKey('');
    }
  }

  const busy = !!busyKey || disabled;

  return (
    <div className="project-settings-glass project-message-fields feishu-project-channels">
      <div className="feishu-channels-header">
        <div className="project-message-brand">
          <ConnectionIcon kind="feishu" />
          <span>{uiText('feishuAndLark')}</span>
        </div>
        {availableBots.length > 0 && (
          <Menu.Root>
            <Menu.Trigger type="button" className="settings-button feishu-add-bot-trigger" disabled={busy}>
              <Plus size={14} aria-hidden="true" />
              <span>{uiText('addProjectBot')}</span>
              <ChevronDown size={13} aria-hidden="true" />
            </Menu.Trigger>
            <Menu.Portal container={document.querySelector('.workspace-app')}>
              <Menu.Positioner className="base-positioner" align="end" sideOffset={6} collisionPadding={8}>
                <Menu.Popup className="agent-picker-menu choice-menu base-popup feishu-add-bot-menu">
                  {availableBots.map((acc) => (
                    <Menu.Item
                      key={acc.id}
                      nativeButton
                      render={<button type="button" />}
                      onClick={() => void handleAddBot(acc)}
                    >
                      {acc.avatar_url && (
                        <img
                          className="feishu-menu-avatar"
                          alt=""
                          src={acc.avatar_url}
                          loading="lazy"
                          referrerPolicy="no-referrer"
                          onError={(e) => {
                            e.currentTarget.hidden = true;
                          }}
                        />
                      )}
                      <AccountLabel account={acc} />
                    </Menu.Item>
                  ))}
                </Menu.Popup>
              </Menu.Positioner>
            </Menu.Portal>
          </Menu.Root>
        )}
      </div>

      {error && (
        <p className="project-settings-error feishu-channels-error" role="alert">
          {error}
        </p>
      )}

      {accounts.length === 0 ? (
        <span className="project-settings-loading">{uiText('noConnectionEnabledInThisSpace')}</span>
      ) : enabledBots.length === 0 ? (
        <div className="feishu-channels-empty">{uiText('noProjectBotsAdded')}</div>
      ) : (
        <div className="feishu-channels-list">
          {enabledBots.map((acc) => {
            const groups = groupsByBot[acc.id] ?? [];
            const showAll = !!expandedGroups[acc.id];
            const visibleGroups = showAll ? groups : groups.slice(0, 4);
            const hiddenCount = groups.length - visibleGroups.length;
            const askingRemove = confirmRemoveFor === acc.id;
            const addingHere = addingGroupFor === acc.id;
            const rowBusy = busyKey.includes(acc.id);

            return (
              <div className="feishu-channel-bot-card" key={acc.id}>
                <div className="feishu-channel-bot-row">
                  <div className="feishu-bot-identity">
                    {acc.avatar_url && (
                      <img
                        className="connector-avatar"
                        alt=""
                        src={acc.avatar_url}
                        loading="lazy"
                        referrerPolicy="no-referrer"
                        onError={(e) => {
                          e.currentTarget.hidden = true;
                        }}
                      />
                    )}
                    <AccountLabel account={acc} />
                  </div>
                  <div className="settings-row-actions">
                    <button
                      type="button"
                      className="settings-button"
                      disabled={busy}
                      onClick={() => {
                        setConfirmRemoveFor(null);
                        setError('');
                        if (addingHere) {
                          setAddingGroupFor(null);
                          setChatInput('');
                        } else {
                          setAddingGroupFor(acc.id);
                          setChatInput('');
                        }
                      }}
                    >
                      <Plus size={13} aria-hidden="true" />
                      {uiText('bindGroup')}
                    </button>
                    <button
                      type="button"
                      className="settings-button settings-cancel"
                      disabled={busy}
                      onClick={() => {
                        setAddingGroupFor(null);
                        setError('');
                        if (groups.length > 0) {
                          setConfirmRemoveFor(askingRemove ? null : acc.id);
                        } else {
                          void handleRemoveBot(acc);
                        }
                      }}
                    >
                      {rowBusy && busyKey.startsWith('rm:') && <LoaderCircle size={13} className="status-spin" />}
                      {uiText('remove')}
                    </button>
                  </div>
                </div>

                {askingRemove && (
                  <div className="feishu-channel-confirm" role="alert">
                    <span>{uiText('confirmRemoveBoundBot', { name: acc.name, count: groups.length })}</span>
                    <div className="settings-row-actions">
                      <button
                        type="button"
                        className="settings-button settings-cancel"
                        disabled={busy}
                        onClick={() => setConfirmRemoveFor(null)}
                      >
                        {uiText('cancelEdit')}
                      </button>
                      <button
                        type="button"
                        className="settings-button settings-destructive"
                        disabled={busy}
                        onClick={() => void handleRemoveBot(acc)}
                      >
                        {uiText('remove')}
                      </button>
                    </div>
                  </div>
                )}

                {groups.length > 0 && (
                  <div className="feishu-channel-groups">
                    {visibleGroups.map(({ target, name }) => {
                      const unbinding = busyKey === `unbind:${acc.id}:${target}`;
                      return (
                        <div className="feishu-channel-group-row" key={target}>
                          <span className="feishu-channel-group-id">
                            <Link2 size={14} aria-hidden="true" />
                            {name ? (
                              <>
                                <span className="feishu-channel-group-name" title={name}>
                                  {name}
                                </span>
                                <code className="feishu-channel-group-code" title={target}>
                                  {target}
                                </code>
                              </>
                            ) : (
                              <code title={target}>{target}</code>
                            )}
                          </span>
                          <button
                            type="button"
                            className="settings-button settings-cancel feishu-unbind-btn"
                            disabled={busy}
                            onClick={() => void handleUnbindGroup(acc, target)}
                          >
                            {unbinding && <LoaderCircle size={12} className="status-spin" />}
                            {uiText('unbind')}
                          </button>
                        </div>
                      );
                    })}
                    {hiddenCount > 0 && (
                      <button
                        type="button"
                        className="feishu-expand-groups"
                        onClick={() => setExpandedGroups((prev) => ({ ...prev, [acc.id]: true }))}
                      >
                        {uiText('showMoreGroups', { count: hiddenCount })}
                      </button>
                    )}
                  </div>
                )}

                {addingHere && (
                  <div
                    className="feishu-bind-form"
                    onKeyDown={(e) => {
                      if (e.key === 'Escape') {
                        e.stopPropagation();
                        setAddingGroupFor(null);
                        setChatInput('');
                      } else if (e.key === 'Enter') {
                        e.preventDefault();
                        e.stopPropagation();
                        void handleBindGroup(acc);
                      }
                    }}
                  >
                    <input
                      autoFocus
                      type="text"
                      className="feishu-bind-input"
                      placeholder="oc_…"
                      aria-label={uiText('chatID')}
                      maxLength={128}
                      autoCapitalize="none"
                      autoCorrect="off"
                      spellCheck={false}
                      disabled={busy}
                      value={chatInput}
                      onChange={(e) => setChatInput(e.target.value)}
                    />
                    <button
                      type="button"
                      className="settings-button settings-primary"
                      disabled={busy || !chatInput.trim()}
                      onClick={() => void handleBindGroup(acc)}
                    >
                      {busyKey === 'bind:' + acc.id && <LoaderCircle size={13} className="status-spin" />}
                      {uiText('add')}
                    </button>
                    <button
                      type="button"
                      className="settings-button settings-cancel"
                      disabled={busy}
                      onClick={() => {
                        setAddingGroupFor(null);
                        setChatInput('');
                      }}
                    >
                      {uiText('cancelEdit')}
                    </button>
                  </div>
                )}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
