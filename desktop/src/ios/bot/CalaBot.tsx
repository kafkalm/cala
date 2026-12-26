import { useEffect } from 'react';
import { Drawer } from '@base-ui/react/drawer';
import { ChevronLeft, Layers, Search, Settings, X } from 'lucide-react';
import PuffinOutline from '@assets/shared/bot/puffin.inline.svg';
import { uiText as t } from '../../i18n';
import { BotBadge, Puffin } from '../../shared/bot/Puffin';
import { BotConversation, useBot, type Bot } from '../../shared/bot/BotSheet';
import { paneTitle } from '../../shared/bot/BotTools';
import { NewSchedule } from '../../shared/bot/Schedules';
import type { BotProps } from '../../shared/bot/model';

type Container = React.RefObject<HTMLDivElement | null>;
type Display = { open: boolean; change: (open: boolean) => void };
export function BotTrigger({ unread, open, change }: Display & { unread: number }) {
  return (
    <span className="bot-entrypoint">
      <button
        type="button"
        aria-label={unread ? 'Cala Bot · ' + t('botUnread', { count: unread }) : 'Cala Bot'}
        title="Cala Bot"
        className="bot-trigger mobile-icon"
        aria-expanded={open}
        onClick={() => change(!open)}
      >
        <PuffinOutline width={22} height={22} aria-hidden="true" />
        <BotBadge count={unread} />
      </button>
    </span>
  );
}

function Navigation({ bot }: { bot: Bot }) {
  // Keep WKWebView from moving the tapped icon between mousedown and click.
  // The selected action dismisses the keyboard when it opens its drawer.
  const actions = [
    ['search', Search, t('botSearch')],
    ['pulse', Layers, t('overview')],
    ['settings', Settings, t('settings')],
  ] as const;
  return (
    <header className="ios-bot-nav">
      <button type="button" aria-label={t('back')} onClick={bot.close}>
        <ChevronLeft size={24} />
      </button>
      <h1>Cala Bot</h1>
      <nav>
        {actions.map(([pane, Icon, label]) => (
          <button
            key={pane}
            type="button"
            data-pane={pane}
            aria-label={label}
            aria-haspopup="dialog"
            aria-expanded={bot.activePane === pane}
            onMouseDown={(event) => event.preventDefault()}
            onClick={() => {
              bot.input.current?.blur();
              bot.toggle(pane);
            }}
          >
            <Icon size={21} strokeWidth={1.85} />
          </button>
        ))}
      </nav>
    </header>
  );
}

function ToolDrawer({ bot, container }: { bot: Bot; container: Container }) {
  const { panel, detail } = bot;
  if (!panel) return null;
  return (
    <Drawer.Root
      swipeDirection="down"
      open={!!bot.shown}
      onOpenChange={(open) => {
        if (!open) bot.dismiss();
      }}
    >
      <Drawer.Portal container={container}>
        <Drawer.Backdrop className="ios-bot-shade" />
        <Drawer.Viewport className="ios-bot-viewport">
          <Drawer.Popup className="bot-sheet ios-bot-panel" initialFocus={false} data-single="true">
            <div className="ios-bot-handle" aria-hidden />
            <header className="ios-bot-bar">
              {bot.canGoBack && (
                <button type="button" className="ios-bot-back" aria-label={t('back')} onClick={bot.back}>
                  <ChevronLeft size={22} />
                </button>
              )}
              <Drawer.Title>{paneTitle(panel)}</Drawer.Title>
              {panel === 'schedules' && !detail && <NewSchedule nav={bot.controls.nav} />}
              <Drawer.Close aria-label={t('chatClose')}>
                <X size={19} />
              </Drawer.Close>
            </header>
            {bot.tools}
            {bot.shown && bot.alert}
          </Drawer.Popup>
        </Drawer.Viewport>
      </Drawer.Portal>
    </Drawer.Root>
  );
}

export function CalaBot({ open, change, container, ...props }: BotProps & Display & { container: Container }) {
  const bot = useBot(
    { ...props, mode: open ? 'full' : undefined },
    { layout: 'overlay', close: () => change(false) },
  );
  const pending = props.client.connections.length;
  useEffect(() => {
    // Make room for the full code without interrupting a new message.
    if (open && pending && !bot.input.current?.value) bot.input.current?.blur();
  }, [open, pending, bot.input]);
  return (
    <section
      ref={bot.sheet}
      className="bot-sheet ios-bot"
      style={{ '--chat-size': props.chatFontSize + 'px' } as React.CSSProperties}
      hidden={!open}
      aria-label="Cala Bot"
      data-single="true"
    >
      <Navigation bot={bot} />
      <BotConversation
        bot={bot}
        empty={
          <div className="bot-hello">
            <Puffin size={132} />
          </div>
        }
        sendOnEnter={(event) => event.ctrlKey || event.metaKey}
      />
      {!bot.shown && bot.alert}
      {open && <ToolDrawer bot={bot} container={container} />}
    </section>
  );
}
