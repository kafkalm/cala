import { moveGlassHighlight } from './ui/glassHighlight';
import React, { useEffect, useRef, useState } from 'react';
import { useAppearance } from './useAppearance';
import { createCommandTopic, simulateSignal } from './features/topics/createTopic';
import {agents, type Agent} from './features/projects/ProjectSetup';
import { useProjects } from './features/projects/useProjects';
import { useChannels } from './features/channels/useChannels';
import { useTopics, type Notice } from './features/topics/useTopics';
import { TopicDetails } from './features/topics/TopicDetails';
import { TopicBoard } from './features/topics/TopicBoard';
import { ProjectNavigation } from './features/projects/ProjectNavigation';
import { ConnectorView } from './features/channels/ConnectorView';
import { RemoteSimulator } from './features/channels/RemoteSimulator';
import {WorkspaceMonitor} from './features/monitor/WorkspaceMonitor';
import { Sparkles, Search, PanelLeftOpen, Command } from 'lucide-react';

import {SpaceWorkspace} from './features/spaces/SpaceWorkspace';
export default function App() {
  return window.calaSpaces ? <SpaceWorkspace/> : <PreviewWorkspace/>;
}
function PreviewWorkspace() {
  const appearance = useAppearance();
  const { darkMode, t, scopeName, glassChromeStyle, glassDrawerStyle, textMain, textDim, textMuted, borderHairline } = appearance;
  const [compactNavigation, setCompactNavigation] = useState(() => window.matchMedia('(max-width: 62rem)').matches);
  const [desktopNavOpen, setDesktopNavOpen] = useState(true);
  const [compactNavOpen, setCompactNavOpen] = useState(false);
  const navigationOpen = compactNavigation ? compactNavOpen : desktopNavOpen;
  const expandButton = useRef<HTMLButtonElement>(null);
  const collapseButton = useRef<HTMLButtonElement>(null);
  function toggleNavigation() {
    const setOpen = compactNavigation ? setCompactNavOpen : setDesktopNavOpen;
    setOpen(!navigationOpen);
    const nextButton = navigationOpen ? expandButton : collapseButton;
    requestAnimationFrame(() => nextButton.current?.focus());
  }

  useEffect(() => {
    const media = window.matchMedia('(max-width: 62rem)');
    const sync = () => setCompactNavigation(media.matches);
    media.addEventListener('change', sync);
    sync();
    return () => media.removeEventListener('change', sync);
  }, []);
  const [activeScope, setActiveScope] = useState('ALL'); // 'ALL' | 'INSPIRATION' | 'PRJ_TITAN' | 'PRJ_HYDRA'
  const [activeView, setActiveView] = useState('KANBAN'); // 'KANBAN' | 'CONNECTORS' | 'REMOTE'
  const [commandModalOpen, setCommandModalOpen] = useState(false);
  const [commandInput, setCommandInput] = useState('');
  const [commandType, setCommandType] = useState('IDEA'); // 'IDEA' | 'TASK'
  const [toastMessage, setToastMessage] = useState<Notice | null>(null);

  const modalInputRef = useRef<HTMLInputElement>(null);
  const triggerToast = (msg: Notice) => {
    setToastMessage(msg);
    setTimeout(() => {
      setToastMessage((prev) => (prev === msg ? null : prev));
    }, 3000);
  };

  const topics = useTopics(activeScope, triggerToast);
  const { selectedCard, setSelectedCardId, setCards, setMobileLane, handleApproveHitl, handleRejectHitl } = topics;
  const { projects, addProject } = useProjects();
  const [defaults, setDefaults] = useState<Record<string, Agent>>(() => {
    try {return JSON.parse(localStorage.getItem('cala.projectAgents') || '{}') || {};} catch {return {};}
  });
  const [lastAgent, setLastAgent] = useState<Agent>(() => {
    try {return agents.find(a => a === localStorage.getItem('cala.lastAgent')) || 'Codex';} catch {return 'Codex';}
  });
  const [override, setOverride] = useState<Agent | ''>('');
  const taskAgent = override || defaults[activeScope === 'ALL' ? 'INSPIRATION' : activeScope] || lastAgent;
  function saveDefault(id:string, agent:Agent | '') {
    const next = {...defaults};
    if (agent) next[id] = agent; else delete next[id];
    setDefaults(next);
    try {localStorage.setItem('cala.projectAgents', JSON.stringify(next));} catch { /* Session only. */ }
  }
  const projectName = (id: string) => projects.find(project => project.id === id)?.name ?? scopeName(id);
  const channels = useChannels();
  const enabledCount = channels.connectors.filter(channel => channel.active).length;

  // Keyboard shortcuts: Cmd+K modal & Y/N approval when inspecting HITL card
  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        setCommandModalOpen((prev) => !prev);
        return;
      }
      if (e.key === 'Escape') {
        setCompactNavOpen(false);
        setCommandModalOpen(false);
        setSelectedCardId(null);
        return;
      }
      const tag = document.activeElement?.tagName;
      if (tag === 'INPUT' || tag === 'TEXTAREA') return;

      if (selectedCard && selectedCard.column === 'HITL') {
        if (e.key.toLowerCase() === 'y') {
          e.preventDefault();
          handleApproveHitl(selectedCard.id);
        } else if (e.key.toLowerCase() === 'n') {
          e.preventDefault();
          handleRejectHitl(selectedCard.id);
        }
      }
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [selectedCard]);

  useEffect(() => {
    if (!commandModalOpen) setOverride('');
    if (commandModalOpen) {
      const timer = setTimeout(() => modalInputRef.current?.focus(), 40);
      return () => clearTimeout(timer);
    }
  }, [commandModalOpen]);
  const handleCommandModalSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    const raw = commandInput.trim();
    if (!raw) return;

    const isTask = commandType === 'TASK' || raw.toLowerCase().startsWith('task:');
    const cleanTitle = raw.replace(/^(task:|idea:)/i, '').trim();
    const targetProject = activeScope === 'ALL' ? 'INSPIRATION' : activeScope;

    if (!cleanTitle) return;
    const newCard = createCommandTopic(isTask, cleanTitle, targetProject, taskAgent);
    if (isTask) {
      setLastAgent(taskAgent);
      try {localStorage.setItem('cala.lastAgent', taskAgent);} catch { /* Session only. */ }
    }

    setCards((prev) => [newCard, ...prev]);
    setCommandInput('');
    setCommandModalOpen(false);
    setActiveView('KANBAN');
    setMobileLane(newCard.column);
    triggerToast({key:'spawned', values:{id:newCard.id, column:newCard.column}});
  };

  const handleSimulateIncomingSignal = () => {
    const newRadar = simulateSignal();

    setCards((prev) => [newRadar, ...prev]);
    setActiveView('KANBAN');
    setMobileLane('RADAR');
    triggerToast({key:'incoming', values:{id:newRadar.id}});
  };
  return (
    <div
      data-theme={darkMode ? 'dark' : 'light'}
      className={`workspace-app relative overflow-hidden flex flex-col select-none transition-colors duration-500 ${
        darkMode ? 'bg-[#05070B]' : 'bg-[#EEF2F6]'
      } ${textMain}`}
    >
      {/* ==================================================================== */}
      <div onPointerMove={darkMode ? undefined : moveGlassHighlight} className="workspace-layout" data-expanded={navigationOpen}>
        <ProjectNavigation
          appearance={appearance}
          cards={topics.cards}
          activeScope={activeScope}
          setActiveScope={setActiveScope}
          activeView={activeView}
          setActiveView={setActiveView}
          navigationOpen={navigationOpen}
          iconRail={!compactNavigation && !navigationOpen}
          collapseButton={!compactNavigation && !navigationOpen ? expandButton : collapseButton}
          onCollapse={toggleNavigation}
          onNavigate={() => setCompactNavOpen(false)}
          defaults={defaults} saveDefault={saveDefault} projects={projects} addProject={addProject}
          enabledCount={enabledCount}
        />
      {/* ==================================================================== */}
      <div className="workspace-toolbar relative z-20">
        <header
          className="liquid-pane workspace-header h-12 px-4 flex items-center justify-between gap-3"
        >
          {/* Current workspace */}
          {compactNavigation && !navigationOpen && (
            <button ref={expandButton} className="project-toggle" type="button"
              aria-label={t('expandNavigation')} title={t('expandNavigation')}
              aria-expanded={false} aria-controls="project-nav" onClick={toggleNavigation}>
              <PanelLeftOpen size={18} />
            </button>
          )}
          <div className="scope-indicator flex items-center gap-3">
            <div className="flex items-center gap-1.5 font-mono-tech text-xs">
              <span className={textDim}>{t('scope')}</span>
              <span className="font-semibold tracking-wide text-cyan-400">
                {projectName(activeView === 'KANBAN' ? activeScope : activeView)}
              </span>
            </div>
          </div>

          {/* Center ⌘K Glass Command Palette Trigger */}
          <button
            aria-label={t('commandSearch')} onClick={() => setCommandModalOpen(true)}
            className={`command-trigger flex-1 max-w-md px-3.5 py-1.5 rounded-xl border flex items-center justify-between font-mono-tech text-xs transition-all ${
              darkMode
                ? 'bg-white/[0.04] hover:bg-white/[0.08] border-white/[0.12] text-slate-300'
                : 'bg-white/60 hover:bg-white/85 border-slate-900/10 text-slate-600'
            }`}
          >
            <span className="flex items-center gap-2 truncate">
              <Search className="w-3.5 h-3.5 text-cyan-400 shrink-0" />
              <span className="truncate">{t('commandSearch')}</span>
            </span>
            <span
              className={`ml-2 px-1.5 py-0.5 rounded text-[10px] border shrink-0 ${
                darkMode ? 'bg-white/[0.06] border-white/15 text-slate-300' : 'bg-slate-900/5 border-slate-300 text-slate-600'
              }`}
            >
              ⌘K
            </span>
          </button>

          <WorkspaceMonitor cards={topics.cards} appearance={appearance} />
        </header>
      </div>

      {/* ==================================================================== */}
      {/* MAIN FLOATING WORKSPACE SHELL: LEFT GLASS DOCK + PRIMARY CANVAS      */}
      {/* ==================================================================== */}

      <div className="workspace-body relative z-10 flex overflow-hidden">
        {activeView === 'KANBAN' && (
          <TopicBoard appearance={appearance} topics={topics} />
        )}
        {activeView === 'CONNECTORS' && (
          <ConnectorView
            appearance={appearance}
            topics={topics}
            channels={channels}
            setActiveView={setActiveView}
            handleSimulateIncomingSignal={handleSimulateIncomingSignal}
          />
        )}
        {activeView === 'REMOTE' && (
          <RemoteSimulator
            appearance={appearance}
            topics={topics}
            channels={channels}
            setActiveView={setActiveView}
          />
        )}
      </div>

      {/* ==================================================================== */}
      </div>
      {/* SLEEK FROSTED GLASS ⌘K COMMAND MODAL                                 */}
      {/* ==================================================================== */}
      {commandModalOpen && (
        <div
          onClick={() => setCommandModalOpen(false)}
          className="fixed inset-0 z-50 flex items-start justify-center pt-24 px-4 bg-black/45 backdrop-blur-sm"
        >
          <div
            onClick={(e) => e.stopPropagation()}
            style={glassDrawerStyle}
            className={`w-full max-w-xl rounded-2xl border overflow-hidden ${borderHairline}`}
          >
            <form onSubmit={handleCommandModalSubmit} className="p-4 space-y-3">
              <div className="flex items-center justify-between">
                <div className="flex items-center gap-2 font-mono-tech text-xs text-cyan-400">
                  <Command className="w-3.5 h-3.5" />
                  <span>{t('launcher')}</span>
                </div>
                <div className="flex items-center gap-1 font-mono-tech text-[10px]">
                  <button
                    type="button"
                    onClick={() => setCommandType('IDEA')}
                    className={`px-2 py-0.5 rounded-md border ${
                      commandType === 'IDEA'
                        ? 'bg-purple-500/25 border-purple-400 text-purple-200'
                        : 'border-white/10 text-slate-400'
                    }`}
                  >{t('exploreIdea')}</button>
                  <button
                    type="button"
                    onClick={() => setCommandType('TASK')}
                    className={`px-2 py-0.5 rounded-md border ${
                      commandType === 'TASK'
                        ? 'bg-emerald-500/25 border-emerald-400 text-emerald-200'
                        : 'border-white/10 text-slate-400'
                    }`}
                  >{t('executeTask')}</button>
                </div>
              </div>

              <input
                ref={modalInputRef}
                type="text"
                value={commandInput}
                onChange={(e) => setCommandInput(e.target.value)}
                placeholder={
                  commandType === 'IDEA'
                    ? t('ideaPlaceholder')
                    : t('taskPlaceholder')
                }
                className={`w-full px-3.5 py-2.5 rounded-xl border font-mono-tech text-xs outline-none ${
                  darkMode
                    ? 'bg-black/35 border-white/15 text-white placeholder-slate-500 focus:border-cyan-400'
                    : 'bg-white/80 border-slate-300 text-slate-900 placeholder-slate-400 focus:border-indigo-500'
                }`}
              />

              {(commandType === 'TASK' || commandInput.trimStart().toLowerCase().startsWith('task:')) &&
                <label className="agent-field">Agent<select value={taskAgent} onChange={e => setOverride(e.target.value as Agent)}>
                  {agents.map(agent => <option key={agent}>{agent}</option>)}
                </select></label>}
              <div className="flex items-center justify-between font-mono-tech text-[10px]">
                <span className={textDim}>{t('targetScope')} <strong className="text-cyan-400">{projectName(activeScope === 'ALL' ? 'INSPIRATION' : activeScope)}</strong>
                </span>
                <div className="flex items-center gap-2">
                  <span className={textDim}>{t('escClose')}</span>
                  <button
                    type="submit"
                    className="px-3 py-1 rounded-lg bg-cyan-400 text-slate-950 font-bold hover:bg-cyan-300 transition-colors"
                  >{t('spawn')}</button>
                </div>
              </div>
            </form>
          </div>
        </div>
      )}
      {selectedCard && (
        <TopicDetails
          appearance={appearance}
          topics={topics}
          selectedCard={selectedCard}
        />
      )}
      {/* ==================================================================== */}
      {/* FLOATING FROSTED GLASS TOAST FEEDBACK                                */}
      {/* ==================================================================== */}
      {toastMessage && (
        <div
          style={glassChromeStyle}
          className="fixed bottom-5 left-1/2 -translate-x-1/2 z-50 px-4 py-2 rounded-full border border-cyan-400/50 text-cyan-300 font-mono-tech text-xs flex items-center gap-2"
        >
          <Sparkles className="w-3.5 h-3.5 text-cyan-400" />
          <span>{t(toastMessage.key, toastMessage.key === 'spawned' ? {...toastMessage.values, column:scopeName(toastMessage.values.column)} : toastMessage.values)}</span>
        </div>
      )}
    </div>
  );
}
