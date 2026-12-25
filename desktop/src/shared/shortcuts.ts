import { useSyncExternalStore } from 'react';

declare global {
  interface Window {
    calaSetShortcuts?: (bot: string, close: string, tools: string[]) => Promise<boolean>;
  }
}

export const mac = /Mac|iPhone|iPad/.test(navigator.platform);
export const primary = mac ? 'Meta' : 'Control';
export const defaults = {
  newTopic: primary + '+N',
  settings: primary + '+,',
  search: primary + '+K',
  bot: primary + '+Shift+K',
  close: window.calaSetShortcuts ? primary + '+W' : 'Alt+Shift+W',
  tools: primary + '+Shift+B',
  newTerminal: primary + '+T',
  newBrowserTab: primary + '+B',
  terminal: 'Control+`',
  splitRight: mac ? 'Meta+D' : 'Control+Alt+D',
  splitDown: mac ? 'Meta+Shift+D' : 'Control+Alt+Shift+D',
  nextPane: primary + '+Alt+ArrowRight',
  zoomPane: primary + '+Shift+Enter',
  find: primary + '+F',
  save: primary + '+S',
  dictate: 'Alt+D',
  send: 'Enter',
  fullscreen: primary,
  external: primary,
};
export type Action = keyof typeof defaults;
export const toolActions = ['tools', 'newTerminal', 'newBrowserTab', 'terminal'] as const;
export type ToolAction = typeof toolActions[number];
export const paneActions: Action[] = ['splitRight', 'splitDown', 'nextPane', 'zoomPane'];
export const actions = Object.keys(defaults) as Action[];
const key = 'cala.shortcuts';

function read() {
  return { ...defaults, ...JSON.parse(localStorage.getItem(key) || '{}') } as typeof defaults;
}
let bindings = read();
const listeners = new Set<() => void>();
function subscribe(notify: () => void) {
  listeners.add(notify);
  return () => { listeners.delete(notify); };
}
export function useShortcuts() {
  return useSyncExternalStore(subscribe, () => bindings);
}
function syncNative() {
  void window.calaSetShortcuts?.(bindings.bot, bindings.close, toolActions.map(action => bindings[action]));
}
function update() {
  const previous = bindings;
  bindings = read();
  if (bindings.bot !== previous.bot || bindings.close !== previous.close ||
      toolActions.some(action => bindings[action] !== previous[action])) {
    syncNative();
  }
  listeners.forEach(notify => notify());
}
window.addEventListener('storage', event => { if (event.key === key) update(); });
syncNative();

export function saveShortcuts(next: typeof defaults) {
  localStorage.setItem(key, JSON.stringify(next));
  update();
}

type Modifiers = Pick<KeyboardEvent, 'metaKey' | 'ctrlKey' | 'shiftKey' | 'altKey'>;
export function modifiers(e: Modifiers) {
  return [e.metaKey && 'Meta', e.ctrlKey && 'Control', e.altKey && 'Alt', e.shiftKey && 'Shift']
    .filter(Boolean).join('+');
}

type KeyEvent = Modifiers & Pick<KeyboardEvent, 'key' | 'code'>;
export function chord(e: KeyEvent) {
  const prefix = modifiers(e);
  if (['Meta', 'Control', 'Alt', 'Shift'].includes(e.key)) return prefix;
  const key = e.code === 'Backquote' ? '`' :
    /^(Key[A-Z]|Digit[0-9])$/.test(e.code) ? e.code.slice(-1) :
    e.key.length === 1 ? e.key.toUpperCase() : e.key;
  return prefix ? prefix + '+' + key : key;
}

export function matches(action: Action, e: KeyEvent) {
  return boundTo(action, chord(e));
}

function boundTo(action: Action, pressed: string) {
  const binding = bindings[action];
  if (!binding) return false;
  if (binding === pressed) return true;
  // Keep control sequences such as Ctrl+D available to the shell.
  if (paneActions.includes(action) || toolActions.some(tool => tool === action)) return false;
  // Keep the Mac Ctrl aliases only while the default binding is in use.
  return mac && binding === defaults[action] && binding.startsWith('Meta+') &&
    pressed === binding.replace('Meta+', 'Control+') && !Object.values(bindings).includes(pressed);
}

export function searchShortcut(action: Action, query: string) {
  if (!query) return true;
  const binding = bindings[action];
  if (!binding) return false;
  const click = action === 'fullscreen' || action === 'external';
  if (query.endsWith('+Click')) return click && binding + '+Click' === query;
  if (!query.includes('+')) return binding.split('+').includes(query);
  return !click && boundTo(action, query);
}

export function clickMatches(action: 'fullscreen' | 'external', e: React.MouseEvent) {
  return !!bindings[action] && e.button === 0 && modifiers(e) === bindings[action];
}

export function shortcutLabel(binding: string) {
  if (!mac) return binding.replace('Control', 'Ctrl');
  const symbols: Record<string, string> = { Meta: '⌘', Control: '⌃', Alt: '⌥', Shift: '⇧' };
  return binding.replace('Meta+Shift', 'Shift+Meta').split('+').map(key => symbols[key] ?? key).join('');
}
