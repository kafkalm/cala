import { useMemo, useState } from 'react';
import type React from 'react';
import type { MessageKey } from '../../i18n';
import { INITIAL_CARDS } from './initialTopics';

export type Notice = { key: MessageKey; values: Record<string, string> };

export function useTopics(activeScope: string, triggerToast: (notice: Notice) => void) {
  const [mobileLane, setMobileLane] = useState('RADAR');
  const [cards, setCards] = useState(INITIAL_CARDS);
  const [selectedCardId, setSelectedCardId] = useState<string | null>(null);
  const [activeSessionIdx, setActiveSessionIdx] = useState(0);
  const [sessionInjectInput, setSessionInjectInput] = useState('');
  const selectedCard = useMemo(
    () => cards.find((c) => c.id === selectedCardId) || null,
    [cards, selectedCardId]
  );

  const filteredCards = useMemo(() => {
    if (activeScope === 'ALL') return cards;
    return cards.filter((c) => c.project === activeScope);
  }, [cards, activeScope]);

  const hitlCards = useMemo(() => cards.filter((c) => c.column === 'HITL'), [cards]);
  const radarCards = useMemo(() => cards.filter((c) => c.column === 'RADAR'), [cards]);
  const handleConvertRadarToTask = (cardId: string, e?: React.SyntheticEvent) => {
    if (e) e.stopPropagation();
    setCards((prev) =>
      prev.map((c) => {
        if (c.id !== cardId) return c;
        return {
          ...c,
          type: 'TASK',
          column: 'EXECUTING',
          titleKey: undefined,
          title: `TASK: FIX_${c.title.replace(/[^a-zA-Z0-9]+/g, '_').toUpperCase().slice(0, 22)}`,
          liveTerminalLine: 'INFO: Reproducing issue & synthesizing patch...',
          sessions: [
            {
              id: 'S1',
              name: 'REPRO_WORKER',
              status: 'DONE',
              progress: 100,
              logs: [
                ...c.sessions[0].logs,
                '[NOW] INFO: Promoted from Radar signal to Execution Task',
                '[NOW] DONE: Isolated failing test case in 4.2s'
              ]
            },
            {
              id: 'S2',
              name: 'PATCH_BUILDER',
              status: 'RUNNING',
              progress: 52,
              logs: ['[NOW] INFO: Synthesizing candidate fix across 3 files...']
            }
          ]
        };
      })
    );
    setMobileLane('EXECUTING');
    triggerToast({key:'promoted', values:{}});
  };

  const handleAdoptIdeaToTask = (cardId: string, branchId: string | undefined, e?: React.SyntheticEvent) => {
    if (e) e.stopPropagation();
    setCards((prev) =>
      prev.map((c) => {
        if (c.id !== cardId) return c;
        const chosen = branchId || c.selectedBranch || 'BRANCH_A';
        return {
          ...c,
          type: 'TASK',
          column: 'EXECUTING',
          project: c.project === 'INSPIRATION' ? 'PRJ_TITAN' : c.project,
          titleKey: undefined,
          title: c.title.replace(/^IDEA:/i, 'TASK:'),
          liveTerminalLine: `INFO: Executing adopted ${chosen} blueprint...`,
          sessions: [
            {
              id: 'S1',
              name: 'CORE_EXEC',
              status: 'RUNNING',
              progress: 34,
              logs: [
                ...(c.sessions[0]?.logs || []),
                `[NOW] HUMAN: Adopted ${chosen} -> Promoted to Executing Task`,
                '[NOW] INFO: Spawning parallel implementation workers...'
              ]
            },
            {
              id: 'S2',
              name: 'SPEC_VALIDATOR',
              status: 'RUNNING',
              progress: 19,
              logs: ['[NOW] INFO: Generating contract tests for adopted architecture...']
            }
          ]
        };
      })
    );
    setMobileLane('EXECUTING');
    triggerToast({key:'adopted', values:{branch:branchId || '—'}});
  };

  const handleSelectIdeaBranch = (cardId: string, branchId: string | undefined, e?: React.SyntheticEvent) => {
    if (e) e.stopPropagation();
    setCards((prev) =>
      prev.map((c) => (c.id === cardId ? { ...c, selectedBranch: branchId } : c))
    );
  };

  const handleApproveHitl = (cardId: string, e?: React.SyntheticEvent) => {
    if (e) e.stopPropagation();
    setCards((prev) =>
      prev.map((c) => {
        if (c.id !== cardId) return c;
        return {
          ...c,
          column: 'SHIPPED',
          shippedAt: Date.now(),
          diffStatKey: 'merged',
          sessions: c.sessions.map((s) => ({
            ...s,
            status: 'DONE',
            progress: 100,
            logs: [
              ...s.logs,
              '[NOW] HITL: Human approved & merged patch [Y]',
              '[NOW] SHIPPED: Deployment pipeline completed cleanly.'
            ]
          }))
        };
      })
    );
    setMobileLane('SHIPPED');
    triggerToast({key:'approved', values:{id:cardId}});
  };

  const handleRejectHitl = (cardId: string, e?: React.SyntheticEvent) => {
    if (e) e.stopPropagation();
    setCards((prev) =>
      prev.map((c) => {
        if (c.id !== cardId) return c;
        return {
          ...c,
          column: 'EXECUTING',
          liveTerminalLine: 'WARN: Human rejected patch [N] — re-planning...',
          sessions: c.sessions.map((s, idx) =>
            idx === 0
              ? {
                  ...s,
                  status: 'RUNNING',
                  progress: 55,
                  logs: [
                    ...s.logs,
                    '[NOW] HITL: Human rejected diff [N]. Rolling back staged changes...',
                    '[NOW] INFO: Agent re-evaluating alternative approach...'
                  ]
                }
              : s
          )
        };
      })
    );
    setMobileLane('EXECUTING');
    triggerToast({key:'rejected', values:{id:cardId}});
  };

  const handleInjectSessionInstruction = (e: React.FormEvent | null, customText: string | null = null, sourceLabel = 'DESKTOP') => {
    if (e) e.preventDefault();
    const text = (customText !== null ? customText : sessionInjectInput).trim();
    if (!text) return;

    const targetId =
      selectedCardId || cards.find((c) => c.column === 'EXECUTING' || c.column === 'HITL')?.id;
    if (!targetId) return;

    setCards((prev) =>
      prev.map((c) => {
        if (c.id !== targetId) return c;
        const targetSessIdx = selectedCardId ? activeSessionIdx : 0;
        const updatedSessions = c.sessions.map((s, i) => {
          if (i !== targetSessIdx) return s;
          return {
            ...s,
            status: 'RUNNING',
            progress: Math.min(96, s.progress + 8),
            logs: [
              ...s.logs,
              `[NOW] HUMAN (${sourceLabel}): "${text}"`,
              `[NOW] AGENT: Acknowledged. Adjusting execution constraint & re-running step...`
            ]
          };
        });
        return {
          ...c,
          liveTerminalLine: `AGENT: Adjusting -> "${text.slice(0, 30)}..."`,
          sessions: updatedSessions
        };
      })
    );

    if (customText === null) setSessionInjectInput('');
    triggerToast({key:'steered', values:{source:sourceLabel}});
  };

  function openTopic(id: string, sessionIndex = 0) {
    setSelectedCardId(id);
    setActiveSessionIdx(sessionIndex);
  }
  return {
    cards, setCards, mobileLane, setMobileLane,
    selectedCard, setSelectedCardId, openTopic, activeSessionIdx,
    setActiveSessionIdx, filteredCards, hitlCards, radarCards,
    handleApproveHitl, handleRejectHitl, handleAdoptIdeaToTask, handleSelectIdeaBranch,
    handleConvertRadarToTask, handleInjectSessionInstruction, sessionInjectInput, setSessionInjectInput,
  };
}
export type Topics = ReturnType<typeof useTopics>;
