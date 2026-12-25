import { Keyboard, Search, X } from 'lucide-react';
import { Fragment, useCallback, useEffect, useRef, useState } from 'react';
import { uiText, type MessageKey } from '../../i18n';
import { actions, toolActions, paneActions, chord, defaults, mac, modifiers, primary, saveShortcuts, searchShortcut, shortcutLabel, useShortcuts, type Action } from '../../shared/shortcuts';
import { TooltipButton } from '../../ui/TooltipButton';
import { ChoicePicker } from '../../ui/ChoicePicker';

const groups: { titleKey: MessageKey; actions: Action[] }[] = [
  { titleKey: 'workspace', actions: ['newTopic', 'settings', 'search', 'bot', 'close'] },
  { titleKey: 'chatSession', actions: ['fullscreen', 'send', 'dictate', 'external'] },
  { titleKey: 'tools', actions: [...toolActions, 'find', 'save'] },
  { titleKey: 'terminal', actions: paneActions },
];

const labels: Record<Action, MessageKey> = {
  newTopic: 'newTopic',
  settings: 'openSettings',
  search: 'shortcutSearch',
  bot: 'shortcutBot',
  close: 'shortcutClose',
  tools: 'toolsWorkspace',
  newTerminal: 'newTerminal',
  newBrowserTab: 'newBrowserTab',
  terminal: 'shortcutTerminal',
  splitRight: 'splitRight',
  splitDown: 'splitDown',
  nextPane: 'nextPane',
  zoomPane: 'zoomPane',
  find: 'find',
  save: 'shortcutSave',
  dictate: 'voiceInput',
  send: 'shortcutSend',
  fullscreen: 'fullscreenSessionShortcut',
  external: 'shortcutExternal',
};

const clickModifiers = ['Shift', 'Alt'];
const alternatives: Record<Action, string[]> = {
  newTopic: [primary + '+Shift+N'],
  settings: [primary + '+Shift+I'],
  search: [primary + '+J', primary + '+Shift+P'],
  bot: [primary + '+Shift+J', primary + '+Alt+K'],
  close: [primary + '+Alt+W', 'Control+Shift+X'],
  tools: [primary + '+Shift+U'],
  newTerminal: [primary + '+Shift+T'],
  newBrowserTab: [primary + '+Alt+T'],
  terminal: ['Control+Shift+`', 'Control+Shift+Y'],
  splitRight: [primary + '+Alt+R'],
  splitDown: [primary + '+Alt+B'],
  nextPane: [primary + '+Alt+N'],
  zoomPane: [primary + '+Alt+M'],
  find: [primary + '+Alt+F', 'Control+Shift+G'],
  save: [primary + '+Alt+S', primary + '+Shift+S'],
  dictate: ['Alt+Shift+D'],
  send: [primary + '+Enter', ...(mac ? ['Control+Enter'] : [])],
  fullscreen: clickModifiers,
  external: clickModifiers,
};

export function ShortcutSettings() {
  const bindings = useShortcuts();
  const input = useRef<HTMLInputElement>(null);
  const section = useRef<HTMLElement>(null);
  const [byKeys, setByKeys] = useState(false);
  const placeholder = uiText(byKeys ? 'searchShortcut' : 'searchShortcuts');
  const [query, setQuery] = useState('');
  const search = useCallback((value: string) => {
    // Keep the search field in place when filtering removes rows below it.
    const list = section.current!;
    if (!value) list.style.minHeight = '';
    else if (!list.style.minHeight) list.style.minHeight = list.offsetHeight + 'px';
    setQuery(value);
  }, []);
  const name = query.trim().toLocaleLowerCase();
  const results = groups.map(group => ({
    ...group,
    actions: group.actions.filter(id => (id !== 'external' || 'calaBrowser' in window) &&
      (byKeys ? searchShortcut(id, query) : uiText(labels[id]).toLocaleLowerCase().includes(name))),
  })).filter(group => group.actions.length);
  const [global, setGlobal] = useState(true);
  useEffect(() => {
    void window.calaBotShortcutAvailable?.().then(setGlobal);
  }, [bindings.bot]);

  useEffect(() => {
    if (!byKeys) return;
    const field = input.current!;
    const capture = (event: Event) => search(bindings[(event as CustomEvent<'bot' | 'close'>).detail]);
    field.addEventListener('shortcut', capture);
    return () => field.removeEventListener('shortcut', capture);
  }, [bindings, byKeys, search]);

  function clickLabel(value: string) {
    const key = value === 'Shift' ? 'Shift' : value === 'Alt' && mac ? 'Option' : shortcutLabel(value);
    return key + ' + ' + uiText('leftClick');
  }

  function picker(id: Action) {
    const click = id === 'fullscreen' || id === 'external';
    const items = [defaults[id], ...alternatives[id], ''].map(value => ({
      value,
      label: !value ? uiText('none') : click ? clickLabel(value) : shortcutLabel(value),
    }));
    return <ChoicePicker key={id} label={uiText(labels[id])} value={bindings[id]} items={items}
      onChange={value => {
        saveShortcuts({ ...bindings, [id]: value });
        if (byKeys && query) search(click && value ? value + '+Click' : value);
      }} />;
  }

  return <section ref={section} className="settings-form settings-preferences shortcut-settings" aria-label={uiText('shortcuts')}>
    <header className="settings-page-heading">
      <h1>{uiText('shortcuts')}</h1>
      <button className="settings-button" disabled={actions.every(id => defaults[id] === bindings[id])}
        onClick={() => { saveShortcuts(defaults); search(''); }}>{uiText('restoreShortcuts')}</button>
    </header>
    <div className="settings-project-search shortcut-search">
      <Search size={16} />
      <input ref={input} id="shortcut-search" readOnly={byKeys} aria-label={placeholder}
        placeholder={placeholder}
        onChange={e => search(e.target.value)}
        value={!byKeys ? query : query.endsWith('+Click') ? clickLabel(query.slice(0, -6)) : shortcutLabel(query)}
        onKeyDown={e => {
          if (e.key === 'Tab' || e.nativeEvent.isComposing) return;
          if (!byKeys && e.key !== 'Escape') return;
          e.preventDefault();
          e.stopPropagation();
          if (e.repeat) return;
          if (['Escape', 'Backspace', 'Delete'].includes(e.key)) search('');
          else search(chord(e));
        }}
        onClick={e => {
          const modifier = modifiers(e);
          if (byKeys && modifier) search(modifier + '+Click');
        }} />
      {query && <button aria-label={uiText('clearSearch')} onClick={() => {
        search('');
        input.current?.focus({ preventScroll: true });
      }}><X size={15} /></button>}
      <TooltipButton label={uiText('searchByKeys')} side="top" aria-pressed={byKeys}
        onClick={() => {
          setByKeys(!byKeys);
          search('');
          input.current?.focus({ preventScroll: true });
        }}><Keyboard size={17} /></TooltipButton>
    </div>
    {results.map(group => <Fragment key={group.titleKey}>
      <h3 className="shortcut-group">{uiText(group.titleKey)}</h3>
      {group.actions.map(picker)}
      {group.actions.includes('bot') && bindings.bot && !global && <small>{uiText('botShortcutLocal')}</small>}
    </Fragment>)}
    {!results.length && <p role="status" className="settings-empty">{uiText('noMatches')}</p>}
  </section>;
}
