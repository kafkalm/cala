import { matches, shortcutLabel, useShortcuts } from '../../shared/shortcuts';
import { Tooltip } from '@base-ui/react/tooltip';
import PuffinOutline from '@assets/shared/bot/puffin.inline.svg';
import {
  Activity, CalendarClock, ChevronLeft, ChevronRight, Folder, Layers, Maximize2, PanelRight, Search, Settings, X,
} from 'lucide-react';
import { uiText as t } from '../../i18n';
import { TooltipButton } from '../../ui/TooltipButton';
import { BotBadge, Puffin } from '../../shared/bot/Puffin';
import { BotConversation, useBot, type Bot } from '../../shared/bot/BotSheet';
import { AgentIcon, agentNames } from '../../shared/topics/AgentPicker';
import type { BotProps, BotMode, Pane, Controls } from '../../shared/bot/model';
import { BotVoice } from './BotVoice';

const overviewIcons = {
  jobs: <Activity size={17} />,
  files: <Folder size={17} />,
  schedules: <CalendarClock size={17} />,
};

function BotHeader({
  pane,
  toggle,
  back,
  children,
}: {
  pane?: Pane;
  toggle: (p: Pane) => void;
  back?: () => void;
  children?: React.ReactNode;
}) {
  const actions = [
    ['search', Search, t('botSearch')],
    ['pulse', Layers, t('overview')],
    ['settings', Settings, t('settings')],
  ] as const;
  return (
    <header className="bot-heading">
      {back && (
        <button type="button" className="bot-icon bot-nav-back" aria-label={t('back')} onClick={back}>
          <ChevronLeft size={20} />
        </button>
      )}
      <h1 className="bot-title">Cala Bot</h1>
      <Tooltip.Provider delay={280}>
        <nav>
          {actions.map(([key, Icon, label]) => (
            <TooltipButton
              className="bot-icon"
              data-pane={key}
              key={key}
              label={label}
              aria-pressed={pane === key}
              onClick={() => toggle(key)}
            >
              <Icon size={17} />
            </TooltipButton>
          ))}

          {children}
        </nav>
      </Tooltip.Provider>
    </header>
  );
}

function BotSheet({ bot, header, children }: { bot: Bot; header: React.ReactNode; children: React.ReactNode }) {
  const { sheet, workspace, mode, single, tools, alert } = bot;
  return (
    <section
      ref={sheet}
      className="bot-sheet"
      style={{ '--chat-size': workspace.chatFontSize + 'px' } as React.CSSProperties}
      hidden={!mode}
      aria-label="Cala Bot"
      data-mode={mode}
      data-single={single}
    >
      {header}
      <div className="bot-body">
        {children}
        {tools}
      </div>
      {alert}
    </section>
  );
}

function BotIdentity({ controls: { agent, nav } }: { controls: Controls }) {
  const name = [agentNames[agent.agent] || agent.agent, agent.model].filter(Boolean).join(' · ');
  return (
    <div className="bot-hello">
      <Puffin size={72} />
      <strong>Cala Bot</strong>
      <button
        type="button"
        onClick={() => nav.open('settings')}
        title={name}
        aria-label={t('settings') + ' · ' + name}
      >
        <AgentIcon agent={agent.agent} size={15} />
        <span>{name}</span>
        <ChevronRight size={13} />
      </button>
    </div>
  );
}
type Display = { mode?: BotMode; change: (mode?: BotMode) => void };
export function BotTrigger({ unread, mode, change }: Display & { unread: number }) {
  const { bot } = useShortcuts();
  return (
    <span className="bot-entrypoint">
      <TooltipButton
        aria-label={unread ? 'Cala Bot · ' + t('botUnread', { count: unread }) : 'Cala Bot'}
        className="bot-trigger"
        aria-expanded={!!mode}
        aria-keyshortcuts={bot || undefined}
        label={bot ? 'Cala Bot  ' + shortcutLabel(bot) : 'Cala Bot'}
        onClick={() => change(mode === 'full' ? undefined : 'full')}
      >
        {mode ? <Puffin size={28} /> : <PuffinOutline width={19} height={19} aria-hidden="true" />}
        <BotBadge count={unread} />
      </TooltipButton>
      <span className="bot-voice-slot" />
    </span>
  );
}

export function CalaBot({ mode, change, voice, ...props }: BotProps & Display & { voice: number }) {
  const side = mode === 'side';
  const bot = useBot(
    { ...props, mode, overviewIcons },
    {
      layout: side ? 'stack' : 'split',
      close: () => change(undefined),
      autoFocus: true,
    },
  );
  const header = (
    <BotHeader pane={bot.activePane} toggle={bot.toggle} back={side && bot.shown ? bot.back : undefined}>
      <i />
      <TooltipButton
        className="bot-icon"
        label={side ? t('botExpand') : t('botSide')}
        onClick={() => change(side ? 'full' : 'side')}
      >
        {side ? <Maximize2 size={17} /> : <PanelRight size={17} />}
      </TooltipButton>
      <TooltipButton className="bot-icon" label={t('close')} onClick={bot.close}>
        <X size={17} />
      </TooltipButton>
    </BotHeader>
  );
  const dictation = (
    <BotVoice
      request={voice}
      report={bot.report}
      setup={props.voiceSettings}
      open={() => {
        change('full');
        bot.showChat();
      }}
      send={(text) => bot.send({ text }, true)}
    />
  );
  return (
    <BotSheet bot={bot} header={header}>
      <BotConversation
        bot={bot}
        empty={<BotIdentity controls={bot.controls} />}
        voice={dictation}
        sendOnEnter={event => matches('send', event)}
      />
    </BotSheet>
  );
}
