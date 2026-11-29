import React from 'react';
import { AlertTriangle, X } from 'lucide-react';
import type { Topic } from './topic';
import { SessionComposer } from '../session/SessionComposer';
import { SessionLog } from '../session/SessionLog';
import type { Appearance } from '../../useAppearance';
import type { Topics } from './useTopics';

interface Props {
  appearance: Appearance;
  topics: Topics;
  selectedCard: Topic;
}

export function TopicDetails({ appearance, topics, selectedCard }: Props) {
  const { darkMode, t, scopeName, glassDrawerStyle, textMuted, textDim, borderHairline } = appearance;
  const { setSelectedCardId, handleApproveHitl, handleRejectHitl, handleAdoptIdeaToTask, handleSelectIdeaBranch } = topics;
  return (
    <div
      onClick={() => setSelectedCardId(null)}
      className="fixed inset-0 z-40 flex justify-end bg-black/35 backdrop-blur-[2px]"
    >
      <div
        onClick={(e) => e.stopPropagation()}
        style={glassDrawerStyle}
        className={`w-full md:w-[62%] max-w-3xl h-full border-l flex flex-col ${borderHairline}`}
      >
        {/* Drawer Header */}
        <div
          className={`px-5 py-3.5 border-b flex items-center justify-between ${
            darkMode ? 'border-white/[0.12]' : 'border-slate-900/10'
          }`}
        >
          <div className="flex items-center gap-2.5">
            <span className="font-mono-tech text-xs font-bold px-2 py-0.5 rounded-md bg-cyan-500/20 text-cyan-300 border border-cyan-400/40">
              {selectedCard.id}
            </span>
            <span className={`font-mono-tech text-xs ${textDim}`}>
              {selectedCard.project} • {scopeName(selectedCard.column)}
            </span>
          </div>
          <button
            onClick={() => setSelectedCardId(null)}
            className={`p-1.5 rounded-xl border transition-colors ${
              darkMode
                ? 'bg-white/[0.06] border-white/15 hover:border-rose-400/50'
                : 'bg-white/80 border-slate-300 hover:border-rose-400'
            }`}
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {/* Drawer Body */}
        <div className="flex-1 overflow-y-auto p-5 space-y-5 scrollbar-thin">
          <div>
            <h2 className="font-mono-tech font-bold text-base mb-1.5">{selectedCard.titleKey ? t(selectedCard.titleKey) : selectedCard.title}</h2>
            <p className={`text-xs leading-relaxed ${textMuted}`}>{t(selectedCard.summaryKey, {project: selectedCard.project})}</p>
          </div>

          {/* TOP HITL DECISION & DIFF BLOCK */}
          {selectedCard.column === 'HITL' && (
            <div className="rounded-2xl border border-amber-400/60 bg-amber-500/15 p-4 space-y-3">
              <div className="flex items-center justify-between">
                <div className="flex items-center gap-2 font-mono-tech text-xs font-bold text-amber-300">
                  <AlertTriangle className="w-4 h-4 text-amber-400" />
                  <span>{t('risk')} {selectedCard.riskLevel === 'HIGH' || !selectedCard.riskLevel ? t('highRisk') : selectedCard.riskLevel}</span>
                </div>
                <span className="font-mono-tech text-[10px] text-amber-200/80">{t('shortcuts')}</span>
              </div>

              <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5 font-mono-tech text-xs">
                <div className="rounded-xl bg-black/50 border border-rose-500/35 p-3">
                  <div className="text-[10px] text-rose-400 mb-1">{t('before')}</div>
                  <code className="text-rose-300">{selectedCard.diffBefore}</code>
                </div>
                <div className="rounded-xl bg-black/50 border border-emerald-500/35 p-3">
                  <div className="text-[10px] text-emerald-400 mb-1">{t('after')}</div>
                  <code className="text-emerald-300">{selectedCard.diffAfter}</code>
                </div>
              </div>

              <div className="flex items-center gap-2.5 pt-1">
                <button
                  onClick={() => handleApproveHitl(selectedCard.id)}
                  className="flex-1 py-2 px-3 rounded-xl font-mono-tech text-xs font-bold bg-amber-400 hover:bg-amber-300 text-slate-950 transition-colors"
                >{t('approveAndMerge')}</button>
                <button
                  onClick={() => handleRejectHitl(selectedCard.id)}
                  className="py-2 px-4 rounded-xl font-mono-tech text-xs font-semibold border border-white/20 hover:bg-rose-500/25 hover:text-rose-200 transition-colors"
                >{t('reject')}</button>
              </div>
            </div>
          )}

          {/* IDEA BRANCH SELECTOR */}
          {selectedCard.column === 'EXPLORING' && selectedCard.branches && (
            <div className="rounded-2xl border border-purple-400/45 bg-purple-500/15 p-4 space-y-2.5">
              <div className="font-mono-tech text-xs font-bold text-purple-300">{t('chooseBranch')}</div>
              <div className="space-y-2">
                {selectedCard.branches.map((br) => (
                  <div
                    key={br.id}
                    onClick={() => handleSelectIdeaBranch(selectedCard.id, br.id)}
                    className={`p-2.5 rounded-xl border font-mono-tech text-xs flex items-center justify-between cursor-pointer ${
                      selectedCard.selectedBranch === br.id
                        ? 'bg-purple-500/30 border-purple-300 text-white'
                        : 'bg-black/25 border-white/10 text-slate-300'
                    }`}
                  >
                    <span>
                      {br.label} — {t(br.descKey)}
                    </span>
                  </div>
                ))}
              </div>
              <button
                onClick={() => handleAdoptIdeaToTask(selectedCard.id, selectedCard.selectedBranch)}
                className="w-full py-2 rounded-xl font-mono-tech text-xs font-bold bg-purple-500 hover:bg-purple-400 text-white transition-colors"
              >{t('executeBranch', {branch:selectedCard.selectedBranch ?? ''})}</button>
            </div>
          )}

          <SessionLog
            appearance={appearance}
            sessions={selectedCard.sessions}
            activeSessionIdx={topics.activeSessionIdx}
            onSelect={topics.setActiveSessionIdx}
          />
        </div>
        <SessionComposer
          appearance={appearance}
          sessionId={selectedCard.sessions[topics.activeSessionIdx]?.id ?? 'S1'}
          draft={topics.sessionInjectInput}
          onChange={topics.setSessionInjectInput}
          onSubmit={event => topics.handleInjectSessionInstruction(event, null, 'DESKTOP_INSPECTOR')}
        />
      </div>
    </div>
  );
}
