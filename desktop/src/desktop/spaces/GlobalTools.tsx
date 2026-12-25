import { useRef, useState } from 'react';
import { Tabs } from '@base-ui/react/tabs';
import { Minimize2 } from 'lucide-react';
import { workspaceApi } from '../../api/workspace';
import { uiText } from '../../i18n';
import { ToolTabList, NewToolMenu } from '../../shared/session/SessionTools';
import { SessionBrowser } from '../../shared/session/SessionBrowser';
import type { Appearance } from '../../useAppearance';
import { terminalLayoutKey } from '../../shared/session/terminalLayout';
import { SessionTerminal } from '../session/SessionTerminal';
import { TerminalToggle } from '../session/TerminalToggle';
import { WebBrowser } from './WebBrowser';

export function useGlobalTools() {
  const count = useRef({ terminal: 0, browser: 0 });
  const [tabs, setTabs] = useState<Tab[]>([]);
  const [active, setActive] = useState('');
  function add(kind: Tab['kind']) {
    const number = ++count.current[kind];
    const id = kind + '-' + number;
    setTabs((list) => [...list, { id, kind, number }]);
    setActive(id);
  }
  const trigger = useRef<HTMLButtonElement>(null);
  const [open, setOpen] = useState(false);
  function hide() {
    setOpen(false);
  }
  function dismiss(empty = false) {
    if (empty) {
      setTabs([]);
      count.current = { terminal: 0, browser: 0 };
    }
    hide();
    trigger.current?.focus({ preventScroll: true });
  }
  return {
    tabs, setTabs, active, setActive, add,
    open,
    hide,
    dismiss,
    started: tabs.length > 0,
    trigger: (shortcut: boolean) => (
      <TerminalToggle
        ref={trigger}
        enabled={shortcut}
        pressed={open}
        toggle={(action) => {
          if (action === 'newBrowserTab') add('browser');
          else if (action === 'newTerminal' || !tabs.length) add('terminal');
          else if (action === 'terminal' && !tabs.some(tab => tab.id === active && tab.kind === 'terminal')) {
            const last = tabs.findLast(tab => tab.kind === 'terminal');
            if (last) setActive(last.id);
            else add('terminal');
          } else if (open) return dismiss();
          setOpen(true);
        }}
      />
    ),
  };
}

type Tab = { id: string; kind: 'terminal' | 'browser'; number: number; title?: string };

// A single mounted tab set lives alongside the keyed Space, even while collapsed.
export function GlobalTools({
  tools,
  appearance,
}: {
  tools: ReturnType<typeof useGlobalTools>;
  appearance: Appearance;
}) {
  const { tabs, setTabs, active, setActive, add } = tools;
  const label = appearance.t('toolsWorkspace');
  function close(id: string) {
    const tab = tabs.find(tab => tab.id === id);
    if (tab?.kind === 'terminal') localStorage.removeItem(terminalLayoutKey(undefined, tab.number));
    if (tabs.length === 1) return tools.dismiss(true);
    const next = tabs.filter((tab) => tab.id !== id);
    setTabs(next);
    if (active === id) {
      const index = tabs.findIndex((tab) => tab.id === id);
      setActive(next[Math.min(index, next.length - 1)].id);
    }
  }
  return (
    <section className="global-tools session-tool-layout" hidden={!tools.open} aria-label={label}>
      <Tabs.Root
        className="tool-tabs-root"
        value={active}
        onValueChange={(value) => setActive(value as string)}
      >
        <div className="session-tool-strip">
          <ToolTabList
            visible={tools.open}
            label={label}
            tabs={tabs.map(({ id, kind, number, title }) => {
              const name = uiText(kind === 'terminal' ? 'terminal' : 'toolsBrowser');
              return {
                id,
                terminal: kind === 'terminal' ? number : undefined,
                name: title || (number === 1 ? name : name + ' ' + number),
              };
            })}
            active={active}
            close={close}
          />
          <NewToolMenu terminal={() => add('terminal')} browser={() => add('browser')} />
          <button
            type="button"
            className="tool-add"
            title={uiText('hideTools')}
            aria-label={uiText('hideTools')}
            onClick={() => tools.dismiss()}
          >
            <Minimize2 size={16} />
          </button>
        </div>
        {tabs.map((tab) => {
          const selected = tools.open && active === tab.id;
          const onTitle = (title: string) =>
            setTabs((list) =>
              list.map((item) => (item.id === tab.id && item.title !== title ? { ...item, title } : item)),
            );
          return (
            <Tabs.Panel key={tab.id} value={tab.id} keepMounted className="tool-panel">
              {tab.kind === 'terminal' ? (
                <SessionTerminal
                  number={tab.number}
                  api={workspaceApi}
                  active={selected}
                  scheme={appearance.terminalTheme}
                  dark={appearance.darkMode}
                />
              ) : 'calaBrowser' in window ? (
                <SessionBrowser
                  api={workspaceApi}
                  appearance={appearance}
                  onTitle={onTitle}
                  active={selected}
                />
              ) : (
                <WebBrowser appearance={appearance} onTitle={onTitle} active={selected} />
              )}
            </Tabs.Panel>
          );
        })}
      </Tabs.Root>
    </section>
  );
}
