import React, { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { flushSync } from 'react-dom';
import { workspaceApi as api, workspaceError } from '../../api/workspace';
import { dockIcon, supportsTerminal } from '../../api/host';
import { scopedKey } from '../../api/offline';
import { newId } from '../../ui/newId';
import { languageOptions } from '../../ui/LanguageMap';
import type { Appearance } from '../../useAppearance';
import { chatFontSizes } from '../../useTheme';
import { presets, type TerminalTheme } from '../session/terminalThemes';
import { useSendMode } from '../session/SessionMessaging';
import { ConnectDialog } from '../settings/ConnectDialog';
import { useConnectorInstallations } from '../settings/ConnectorInstall';
import type { BotTarget } from './Surface';

const views = [
  'kanban',
  'archived',
  'radar',
  'new_topic',
  'token_statistics',
  'general_settings',
  'voice_settings',
  'connections',
  'devices',
  'providers',
  'space_settings',
  'projects_settings',
  'project_settings',
  'project_agent',
  'project_radar',
  'card_extensions',
] as const;
type View = (typeof views)[number];
type Choice = string | boolean;
type Effect =
  | { action: 'bot_agent'; agent: string; provider_id?: string; model?: string; reasoning_effort?: string }
  | { action: 'set'; key: string; value: Choice }
  | { action: 'navigate'; view: View; project?: string }
  | { action: 'reveal'; project: string; topic?: string; task?: string; request?: string }
  | { action: 'connect'; service: 'feishu'; account?: string; draft?: string };
type Command = { origin?: string; order?: number; id: string; space?: string; effect: Effect };
type Receipt =
  { status: 'applied'; actual: unknown } | { status: 'failed'; error: string } | { status: 'cancelled' };
type Connection = {
  id: string;
  effect: Extract<Effect, { action: 'connect' }>;
  finish: (result: Receipt) => void;
};
type Workspace = {
  appearance: Appearance;
  space: string;
  topic?: string;
  task?: string;
  located?: string;
  request?: string;
  view: string;
  project?: string;
  ready: boolean;
  switchSpace: (id: string) => boolean;
  navigate: (view: View, project?: string) => void;
  reveal: (target: BotTarget) => boolean;
  hasProject: (id: string) => boolean;
  refresh: () => Promise<void>;
  delegate: (service: string) => Promise<void>;
};

function ConnectionDialog({ request, delegate }: { request: Connection; delegate: Workspace['delegate'] }) {
  const connectors = useConnectorInstallations(api);
  const { account, draft } = request.effect;
  const close = () => request.finish({ status: 'cancelled' });
  return (
    <ConnectDialog
      api={api}
      connectors={connectors}
      initial="feishu"
      account={account || undefined}
      first={false}
      draftId={draft}
      close={close}
      connected={() => request.finish({ status: 'applied', actual: 'connected' })}
      delegateConnection={delegate}
      connectSlack={async (id) => {
        await api('startSlack', { id });
        close();
      }}
    />
  );
}

// A tab owns its effects even when a panel closes or navigation replaces the Board.
const windowKey = 'cala.bot.window';
const reload =
  (performance.getEntriesByType('navigation')[0] as PerformanceNavigationTiming | undefined)?.type === 'reload';
const clientId = (reload && sessionStorage.getItem(windowKey)) || newId();
sessionStorage.setItem(windowKey, clientId);
// A user navigation supersedes a delayed request to move their window.
let origin = newId();
// Number requests before any async work. Two agents can reach the same
// window in the opposite order. Only competing actions need arbitration.
let order = 0;
const latest = new Map<string, number>();

export type Setting = { current: Choice; options: readonly Choice[]; set: (value: Choice) => void };
function setting<T extends Choice>(current: T, options: readonly T[], apply: (value: T) => void): Setting {
  return {
    current,
    options,
    set(value) {
      const selected = options.find((option) => option === value);
      if (selected === undefined) throw Error('Unavailable setting');
      apply(selected);
    },
  };
}

// Use the same previously authorized inputs as VoiceSettings. Device IDs stay local.
async function microphones() {
  const inputs = ((await navigator.mediaDevices?.enumerateDevices().catch(() => [])) ?? []).filter(
    (d) => d.kind === 'audioinput' && d.deviceId && d.deviceId !== 'default' && d.label,
  );
  return new Map([
    ['system', ''],
    ...inputs.map((d, i) => [String(i + 1) + ' · ' + d.label, d.deviceId] as const),
  ]);
}
export function useBotClient(workspace: Workspace, extraSettings?:Record<string,Setting>) {
  const { appearance: a } = workspace;
  const [sendMode, setSendMode] = useSendMode();
  const [connection, setConnection] = useState<Connection>();
  const [revision, wake] = React.useReducer((n) => n + 1, 0);
  const settings: Record<string, Setting> = {
    ...extraSettings,
    theme: setting(a.themeMode, ['light', 'dark', 'system'], a.setTheme),
    chat_font_size: setting(a.chatFontSize, chatFontSizes, a.setChatFontSize),
    locale: setting(
      a.locale,
      languageOptions.map((l) => l.value),
      a.setLocale,
    ),
    send_mode: setting(sendMode, ['steer', 'queue'], setSendMode),
  };
  if (supportsTerminal)
    settings.terminal_theme = setting(
      a.terminalTheme,
      ['auto', ...Object.keys(presets)] as TerminalTheme[],
      a.setTerminalTheme,
    );
  const current = useRef({ workspace, settings });
  useLayoutEffect(() => {
    current.current = { workspace, settings };
  });

  useEffect(() => {
    function moved(event: Event) {
      if (event.target instanceof Element && !event.target.closest('.bot-sheet,.bot-trigger,.bot-voice')) {
        origin = newId();
      }
    }
    document.addEventListener('pointerdown', moved, true);
    document.addEventListener('input', moved, true);
    return () => {
      document.removeEventListener('pointerdown', moved, true);
      document.removeEventListener('input', moved, true);
    };
  }, []);
  async function context() {
    const from = origin;
    const issued = ++order;
    const { workspace: w, settings } = current.current;
    const catalog: Record<string, { current: Choice; options: readonly Choice[] }> = {};
    for (const [key, { current, options }] of Object.entries(settings)) catalog[key] = { current, options };
    const [dock, inputs] = await Promise.all([dockIcon?.().catch(() => undefined), microphones()]);
    const selected = localStorage.getItem('cala.voice.microphone') || '';
    const name = Array.from(inputs).find(([, id]) => id === selected)?.[0];
    if (name) catalog.microphone = { current: name, options: Array.from(inputs.keys()) };
    if (dock) catalog.dock_icon = { current: dock, options: ['light', 'dark'] };
    return {
      id: clientId,
      origin: from,
      order: issued,
      view: w.view,
      topic: w.topic,
      task: w.task,
      views,
      settings: catalog,
      reveal: true,
      agent_selection: true,
      connections: ['feishu'],
    };
  }

  // Go To may refresh the board or open a Session in a view transition.
  // Confirm the destination after React commits, not when navigation starts.
  const verify = useRef<(() => void) | undefined>(undefined);
  useLayoutEffect(() => {
    verify.current?.();
  });
  function reveal(effect: Extract<Effect, { action: 'reveal' }>): Promise<Receipt> {
    const { project, topic, task, request } = effect;
    const opened = current.current.workspace.reveal({
      projectId: project,
      topicId: topic || undefined,
      taskId: task || undefined,
      requestId: request || undefined,
    });
    if (!opened) throw Error('Destination unavailable');
    return new Promise((resolve) => {
      const finish = (result: Receipt) => {
        clearTimeout(timeout);
        verify.current = undefined;
        resolve(result);
      };
      const timeout = setTimeout(() => finish({ status: 'failed', error: 'Destination unavailable' }), 5000);
      verify.current = () => {
        const w = current.current.workspace;
        if (w.project !== project || (w.view !== 'kanban' && w.view !== 'archived')) return;
        if (
          task
            ? w.task !== task || w.topic !== topic || (request && w.request !== request)
            : w.task || (topic && w.located !== topic)
        )
          return;
        finish({
          status: 'applied',
          actual: {
            project: w.project,
            topic: task ? w.topic : topic ? w.located : null,
            task: w.task || null,
            request: request ? w.request : null,
          },
        });
      };
      verify.current();
    });
  }

  async function execute(effect: Effect, from?: string, id = ''): Promise<Receipt> {
    const { workspace: w, settings } = current.current;
    if (effect.action === 'connect') {
      if (effect.service !== 'feishu') throw Error('Unsupported connection');
      return new Promise((resolve) =>
        setConnection({
          id,
          effect,
          finish: (result) => {
            setConnection(undefined);
            resolve(result);
          },
        }),
      );
    }
    if (effect.action === 'reveal') return reveal(effect);
    if (effect.action === 'navigate') {
      if (!views.includes(effect.view)) throw Error('Unknown view');
      if (effect.project && !w.hasProject(effect.project)) {
        await w.refresh();
        await new Promise<void>((done) => requestAnimationFrame(() => done()));
      }
      if (from && origin !== from) throw Error('The user moved on');
      flushSync(() => current.current.workspace.navigate(effect.view, effect.project || undefined));
      const { view, project } = current.current.workspace;
      if (view !== effect.view || (effect.project && project !== effect.project))
        throw Error('Destination unavailable');
      return { status: 'applied', actual: { view, project: effect.project || null } };
    }
    if (effect.action === 'bot_agent') {
      const { action, ...next } = effect;
      localStorage.setItem(scopedKey('bot.agent'), JSON.stringify(next));
      window.dispatchEvent(new Event('cala:bot-settings'));
      return { status: 'applied', actual: JSON.parse(localStorage.getItem(scopedKey('bot.agent'))!) };
    }
    const { key, value } = effect;
    if (key === 'microphone' && typeof value === 'string') {
      const device = (await microphones()).get(value);
      if (device === undefined) throw Error('Microphone unavailable');
      localStorage.setItem('cala.voice.microphone', device);
      window.dispatchEvent(new Event('cala:microphone'));
      if (localStorage.getItem('cala.voice.microphone') !== device) throw Error('Microphone was not changed');
      return { status: 'applied', actual: value };
    }
    if (key === 'dock_icon' && dockIcon && (value === 'light' || value === 'dark')) {
      const actual = await dockIcon(value);
      if (actual !== value) throw Error('Dock icon was not changed');
      return { status: 'applied', actual };
    }
    const setting = settings[key];
    if (!setting) throw Error('Unavailable setting');
    flushSync(() => setting.set(value));
    const actual=current.current.settings[key].current;
    if (actual !== value) throw Error('Setting did not take effect');
    return { status: 'applied', actual };
  }

  // A network retry resends the receipt, never the user's action.
  const applying = useRef(new Map<string, { receipt?: Receipt }>());
  useEffect(() => {
    if (!workspace.ready) return;
    let active = true,
      timer: ReturnType<typeof setTimeout>,
      busy = false;
    async function check() {
      if (!active || document.hidden || busy) return;
      busy = true;
      clearTimeout(timer);
      try {
        const page = await api<{ items: Command[]; active: boolean }>('botClientActions', {
          client_id: clientId,
        });
        if (!active || document.hidden) return;
        const w = current.current.workspace;
        // Serialize operations that compete for one window. An authorization
        // dialog or a delayed navigation cannot hold up unrelated settings.
        const occupied = new Set<string>();
        for (const next of page.items) {
          const effect = next.effect;
          const moving = ['navigate', 'reveal', 'connect'].includes(effect.action);
          const slot = moving ? 'window' : effect.action === 'set' ? effect.key : effect.action;
          if (occupied.has(slot)) continue;
          occupied.add(slot);
          let action = applying.current.get(next.id);
          if (!action) {
            let pending: Promise<Receipt>;
            const superseded = next.order && next.order < (latest.get(slot) ?? 0);
            if (
              superseded ||
              (moving && ((next.origin && origin !== next.origin) || document.querySelector('.base-dialog')))
            ) {
              pending = Promise.resolve({
                status: 'failed',
                error: moving
                  ? 'The user moved on. Leave a link to the destination in this reply.'
                  : 'A newer request changed this setting.',
              });
            } else if (next.space && next.space !== w.space) {
              if (w.switchSpace(next.space)) return;
              pending = Promise.resolve({ status: 'failed', error: 'Destination unavailable' });
            } else {
              if (next.order) latest.set(slot, next.order);
              pending = execute(effect, next.origin, next.id).catch((e) => ({
                status: 'failed',
                error: workspaceError(e),
              }));
            }
            const record: { receipt?: Receipt } = {};
            void pending.then((value) => {
              record.receipt = value;
            });
            action = record;
            applying.current.set(next.id, action);
          }
          if (action.receipt) {
            await api('botClientResult', { id: next.id, client_id: clientId, ...action.receipt });
            if (!active) return;
            applying.current.delete(next.id);
          }
        }
        for (const id of applying.current.keys()) {
          if (!page.items.some((item) => item.id === id)) {
            applying.current.delete(id);
            setConnection((c) => (c?.id === id ? undefined : c));
          }
        }
        if (active && (page.active || page.items.length))
          timer = setTimeout(check, page.items.length ? 60 : 100);
        else if (active && revision) void current.current.workspace.refresh();
      } catch {
        if (active) timer = setTimeout(check, 3000);
      } finally {
        busy = false;
      }
    }
    void check();
    document.addEventListener('visibilitychange', check);
    return () => {
      active = false;
      clearTimeout(timer);
      document.removeEventListener('visibilitychange', check);
    };
  }, [workspace.ready, revision]);
  return {
    context,
    wake,
    async navigate(view: string, project?: string) {
      const destination = views.find((item) => item === view);
      if (!destination) throw Error('Unknown view');
      await execute({ action: 'navigate', view: destination, project }, origin);
    },
    dialog: connection ? <ConnectionDialog request={connection} delegate={workspace.delegate} /> : null,
  };
}
export type BotClient = ReturnType<typeof useBotClient>;
