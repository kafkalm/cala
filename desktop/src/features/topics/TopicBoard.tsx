import React from 'react';
import { Terminal, Radar, GitBranch, CheckCircle2, Play, ShieldAlert, ArrowUpRight } from 'lucide-react';
import type { Appearance } from '../../useAppearance';
import type { Topics } from './useTopics';
import { ContentCard } from '../../ui/ContentCard';

interface Props {
  appearance: Appearance;
  topics: Pick<Topics, 'mobileLane' | 'setMobileLane' | 'openTopic' | 'filteredCards' | 'handleApproveHitl' | 'handleRejectHitl' | 'handleAdoptIdeaToTask' | 'handleSelectIdeaBranch' | 'handleConvertRadarToTask'>;
}

export function TopicBoard({ appearance, topics }: Props) {
  const { darkMode, locale, t, textMuted, textDim } = appearance;
  const { mobileLane, setMobileLane, openTopic, filteredCards, handleApproveHitl, handleRejectHitl, handleAdoptIdeaToTask, handleSelectIdeaBranch, handleConvertRadarToTask } = topics;
  const COLUMNS = [
    { id: 'RADAR', num: '01', label: t('radar'), accent: 'text-cyan-400', badgeBg: 'bg-cyan-500/15 text-cyan-300 border-cyan-400/35' },
    { id: 'EXPLORING', num: '02', label: t('exploring'), accent: 'text-purple-400', badgeBg: 'bg-purple-500/15 text-purple-300 border-purple-400/35' },
    { id: 'EXECUTING', num: '03', label: t('executing'), accent: 'text-emerald-400', badgeBg: 'bg-emerald-500/15 text-emerald-300 border-emerald-400/35' },
    { id: 'HITL', num: '04', label: t('needsApproval'), accent: 'text-amber-400', badgeBg: 'bg-amber-500/15 text-amber-300 border-amber-400/35' },
    { id: 'SHIPPED', num: '05', label: t('shipped'), accent: 'text-slate-400', badgeBg: 'bg-slate-500/15 text-slate-300 border-slate-400/30' }
  ];
  return (
    <main className="board-viewport scrollbar-thin">
      <label className="stage-picker">
        <span>{t('boardStage')}</span>
        <select value={mobileLane} onChange={e => setMobileLane(e.target.value)}>
          {COLUMNS.map(col => <option key={col.id} value={col.id}>{col.label} ({filteredCards.filter(c => c.column === col.id).length})</option>)}
        </select>
      </label>
      <div className="stage-grid">
      {COLUMNS.map((col) => {
        const colCards = filteredCards.filter((c) => c.column === col.id);
        return (
          <section
            key={col.id}
            data-current={mobileLane === col.id}
            className="stage-column min-w-0 flex flex-col overflow-hidden"
          >
            {/* Column Glass Header */}
            <div
              className={`px-3.5 py-2.5 border-b flex items-center justify-between ${
                darkMode ? 'border-white/[0.09]' : 'border-slate-900/[0.07]'
              }`}
            >
              <div className="flex items-center gap-2 font-mono-tech text-xs font-semibold tracking-wide">
                <span className={col.accent}>{col.num}</span>
                <span>{col.label}</span>
              </div>
              <span className={`font-mono-tech text-[11px] px-2 py-0.5 rounded-full border ${col.badgeBg}`}>
                {colCards.length}
              </span>
            </div>

            {/* Column Cards Stack */}
            <div className="stage-cards flex-1 overflow-y-auto px-1 py-3 space-y-3 scrollbar-thin">
              {colCards.length === 0 && (
                <div
                  className={`h-28 rounded-xl border border-dashed flex flex-col items-center justify-center text-center p-3 font-mono-tech text-[11px] ${
                    darkMode ? 'border-white/15 text-slate-400' : 'border-slate-400/40 text-slate-500'
                  }`}
                >
                  <span>{t('noSignals')}</span>
                  <span className="text-[10px] mt-1 opacity-70">{t('pipelineClear')}</span>
                </div>
              )}

              {colCards.map((card) => {
                // 01 RADAR CARD
                if (card.column === 'RADAR') {
                  return (
                    <ContentCard
                      key={card.id}

                      variant="default"
                      onClick={() => {
                        openTopic(card.id);
                      }}
                      className="p-3 cursor-pointer"
                    >
                      <div className="flex items-center justify-between mb-1.5">
                        <span className="inline-flex items-center gap-1 font-mono-tech text-[10px] px-1.5 py-0.5 rounded-md bg-cyan-500/15 text-cyan-400 border border-cyan-400/35">
                          <Radar className="w-3 h-3" />
                          {card.id}
                        </span>
                        <span className={`font-mono-tech text-[10px] ${textDim}`}>
                          {card.project} • {t(card.timestampKey)}
                        </span>
                      </div>

                      <h3 className="font-semibold text-xs leading-snug mb-1.5">{card.titleKey ? t(card.titleKey) : card.title}</h3>
                      <p className={`text-[11px] leading-relaxed mb-2.5 ${textMuted}`}>
                        {t(card.summaryKey, {project: card.project})}
                      </p>

                      {/* Aggregated X + Xiaohongshu + Email Pills */}
                      <div className="space-y-1.5 mb-2.5">
                        {card.sources?.map((src, idx) => (
                          <div
                            key={idx}
                            className={`p-2 rounded-xl border text-[10px] ${
                              darkMode
                                ? 'bg-black/25 border-white/[0.08]'
                                : 'bg-white/65 border-slate-900/[0.08]'
                            }`}
                          >
                            <div className="flex items-center justify-between font-mono-tech mb-0.5">
                              <span
                                className={`font-bold ${
                                  src.platform === 'RED'
                                    ? 'text-rose-400'
                                    : src.platform === 'X'
                                    ? 'text-sky-400'
                                    : 'text-amber-400'
                                }`}
                              >
                                [{src.platform}] {src.handle}
                              </span>
                              <span className={textDim}>{src.likes}</span>
                            </div>
                            <div className={`truncate ${textMuted}`}>{src.snippet}</div>
                          </div>
                        ))}
                      </div>

                      {/* Signal Waveform Bars */}
                      <div className="flex items-end gap-0.5 h-4 mb-2.5 px-1">
                        {card.waveform?.map((v, i) => (
                          <div
                            key={i}
                            style={{ height: `${Math.max(22, v)}%` }}
                            className="flex-1 rounded-sm bg-cyan-400/60"
                          />
                        ))}
                      </div>

                      <button
                        onClick={(e) => handleConvertRadarToTask(card.id, e)}
                        className="w-full py-1.5 px-2.5 rounded-xl font-mono-tech text-[11px] font-semibold bg-cyan-500/20 hover:bg-cyan-500/30 text-cyan-300 border border-cyan-400/45 flex items-center justify-center gap-1.5 transition-colors"
                      >
                        <span>{t('promoteTask')}</span>
                        <ArrowUpRight className="w-3.5 h-3.5" />
                      </button>
                    </ContentCard>
                  );
                }

                // 02 EXPLORING (IDEA) VIOLET PLASMA GLASS CARD + SVG BRANCHING NODE TREE
                if (card.column === 'EXPLORING') {
                  return (
                    <ContentCard
                      key={card.id}

                      variant="idea"
                      onClick={() => {
                        openTopic(card.id);
                      }}
                      className="p-3 cursor-pointer"
                    >
                      <div className="flex items-center justify-between mb-1.5">
                        <span className="inline-flex items-center gap-1 font-mono-tech text-[10px] px-1.5 py-0.5 rounded-md bg-purple-500/20 text-purple-300 border border-purple-400/45">
                          <GitBranch className="w-3 h-3" />{t('idea')}</span>
                        <span className={`font-mono-tech text-[10px] ${textDim}`}>{card.project}</span>
                      </div>

                      <h3 className="font-mono-tech font-bold text-xs tracking-tight mb-1 text-purple-300">
                        {card.titleKey ? t(card.titleKey) : card.title}
                      </h3>
                      <p className={`text-[11px] leading-relaxed mb-2.5 ${textMuted}`}>
                        {t(card.summaryKey, {project: card.project})}
                      </p>

                      {/* Interactive SVG Branching Node Tree */}
                      <div
                        className={`p-2.5 rounded-xl border mb-2.5 ${
                          darkMode
                            ? 'bg-black/30 border-purple-400/25'
                            : 'bg-white/70 border-purple-300/60'
                        }`}
                      >
                        <div className="text-[9px] font-mono-tech uppercase tracking-wider text-purple-400 flex items-center justify-between mb-1.5">
                          <span>{t('branchTree')}</span>
                          <span>{t('selectNode')}</span>
                        </div>

                        <div className="relative flex items-center gap-2">
                          {/* Left Root Node + Curved SVG Branching Wires */}
                          <svg width="54" height="84" className="shrink-0 overflow-visible">
                            <circle
                              cx="10"
                              cy="42"
                              r="5"
                              fill="#C084FC"
                              className="drop-shadow-[0_0_6px_rgba(192,132,252,0.8)]"
                            />
                            {card.branches?.map((br, idx) => {
                              const targetY =
                                (card.branches?.length ?? 0) === 2
                                  ? idx === 0
                                    ? 22
                                    : 62
                                  : 14 + idx * 28;
                              const isSel = card.selectedBranch === br.id;
                              return (
                                <g key={br.id}>
                                  <path
                                    d={`M 15 42 C 30 42, 32 ${targetY}, 48 ${targetY}`}
                                    fill="none"
                                    stroke={isSel ? '#C084FC' : 'rgba(168,85,247,0.32)'}
                                    strokeWidth={isSel ? '2' : '1.2'}
                                  />
                                  <circle
                                    cx="50"
                                    cy={targetY}
                                    r={isSel ? '3.5' : '2.5'}
                                    fill={isSel ? '#E9D5FF' : '#7E22CE'}
                                  />
                                </g>
                              );
                            })}
                          </svg>

                          {/* Right Selectable Branch Chips */}
                          <div className="flex-1 space-y-1.5 min-w-0">
                            {card.branches?.map((br) => {
                              const active = card.selectedBranch === br.id;
                              return (
                                <div
                                  key={br.id}
                                  onClick={(e) => handleSelectIdeaBranch(card.id, br.id, e)}
                                  className={`px-2 py-1 rounded-lg border font-mono-tech text-[10px] transition-all ${
                                    active
                                      ? (darkMode ? 'bg-purple-500/30 border-purple-300 text-white' : 'bg-purple-100 border-purple-300 text-purple-950')
                                      : darkMode
                                      ? 'bg-white/[0.03] border-white/[0.08] text-slate-400 hover:border-purple-400/40'
                                      : 'bg-white/80 border-purple-200 text-slate-600 hover:border-purple-400'
                                  }`}
                                >
                                  <div className="font-bold truncate">{br.label}</div>
                                  <div className="text-[9px] opacity-80 truncate">{t(br.descKey)}</div>
                                </div>
                              );
                            })}
                          </div>
                        </div>
                      </div>

                      <button
                        onClick={(e) => handleAdoptIdeaToTask(card.id, card.selectedBranch, e)}
                        className="w-full py-1.5 px-2.5 rounded-xl font-mono-tech text-[11px] font-semibold bg-purple-500/25 hover:bg-purple-500/35 text-purple-200 border border-purple-400/55 flex items-center justify-center gap-1.5 transition-colors"
                      >
                        <Play className="w-3 h-3" />
                        <span>{t('adoptBranch')}</span>
                      </button>
                    </ContentCard>
                  );
                }

                // 03 EXECUTING (TASK) FROSTED GLASS CARD + PARALLEL SESSION PILLS
                if (card.column === 'EXECUTING') {
                  return (
                    <ContentCard
                      key={card.id}

                      variant="default"
                      onClick={() => {
                        openTopic(card.id);
                      }}
                      className="p-3 cursor-pointer"
                    >
                      <div className="flex items-center justify-between mb-1.5">
                        <span className="inline-flex items-center gap-1 font-mono-tech text-[10px] px-1.5 py-0.5 rounded-md bg-emerald-500/15 text-emerald-300 border border-emerald-400/35">
                          <Terminal className="w-3 h-3" />
                          {card.id}
                        </span>
                        <span className={`font-mono-tech text-[10px] ${textDim}`}>{card.project}</span>
                      </div>

                      <h3 className="font-mono-tech font-bold text-xs mb-2">{card.titleKey ? t(card.titleKey) : card.title}</h3>

                      {/* Embedded Translucent Terminal Stream */}
                      <div
                        className={`rounded-xl border p-2 mb-2.5 font-mono-tech text-[10px] leading-relaxed ${
                          darkMode
                            ? 'bg-black/40 border-white/[0.09] text-emerald-300'
                            : 'bg-slate-900/90 border-slate-800 text-emerald-300'
                        }`}
                      >
                        <div className="text-slate-400 text-[9px] mb-0.5">$ stream --live-tty</div>
                        <div className="truncate">{card.liveTerminalLine}</div>
                      </div>

                      {/* Parallel Sub-Session Progress Pills */}
                      <div className="space-y-1.5">
                        {card.sessions.map((sess, sIdx) => (
                          <div
                            key={sess.id}
                            onClick={(e) => {
                              e.stopPropagation();
                              openTopic(card.id, sIdx);
                            }}
                            className={`p-1.5 rounded-xl border font-mono-tech text-[10px] transition-colors ${
                              darkMode
                                ? 'bg-white/[0.04] border-white/[0.09] hover:border-emerald-400/45'
                                : 'bg-white/75 border-slate-900/[0.08] hover:border-emerald-500'
                            }`}
                          >
                            <div className="flex items-center justify-between mb-1">
                              <span className="font-semibold">
                                {sess.id}: {sess.name}
                              </span>
                              <span
                                className={
                                  sess.status === 'DONE' ? 'text-emerald-400 font-bold' : 'text-cyan-400'
                                }
                              >
                                {sess.status === 'DONE' ? t('doneCheck') : `${sess.progress}%`}
                              </span>
                            </div>
                            <div className="w-full h-1.5 rounded-full bg-slate-500/25 overflow-hidden">
                              <div
                                style={{ width: `${sess.progress}%` }}
                                className={`h-full rounded-full transition-all duration-500 ${
                                  sess.status === 'DONE' ? 'bg-emerald-400' : 'bg-cyan-400'
                                }`}
                              />
                            </div>
                          </div>
                        ))}
                      </div>
                    </ContentCard>
                  );
                }

                // 04 HITL BLOCK LUMINOUS AMBER GLASS CARD + [Y] / [N]
                if (card.column === 'HITL') {
                  return (
                    <ContentCard
                      key={card.id}

                      variant="hitl"
                      onClick={() => {
                        openTopic(card.id);
                      }}
                      className="p-3 cursor-pointer"
                    >
                      <div className="flex items-center justify-between mb-1.5">
                        <span className="inline-flex items-center gap-1 font-mono-tech text-[10px] font-bold px-1.5 py-0.5 rounded-md bg-amber-500/25 text-amber-300 border border-amber-400/55">
                          <ShieldAlert className="w-3 h-3" />{t('needsApproval')}</span>
                        <span className="font-mono-tech text-[10px] text-amber-400">{card.project}</span>
                      </div>

                      <h3 className="font-mono-tech font-bold text-xs mb-1 text-amber-300">
                        {card.titleKey ? t(card.titleKey) : card.title}
                      </h3>
                      <p className={`text-[11px] mb-2 ${textMuted}`}>{t(card.summaryKey, {project: card.project})}</p>

                      {/* Inline Code Diff Snippet */}
                      <div
                        className={`rounded-xl border p-2 mb-2.5 font-mono-tech text-[10px] space-y-1 ${
                          darkMode
                            ? 'bg-black/45 border-amber-400/35'
                            : 'bg-slate-900/95 border-amber-500/40'
                        }`}
                      >
                        <div className="text-[9px] text-slate-400">{card.diffContext}</div>
                        <div className="px-1.5 py-0.5 rounded bg-rose-500/20 text-rose-300 border-l-2 border-rose-500">
                          {card.diffBefore}
                        </div>
                        <div className="px-1.5 py-0.5 rounded bg-emerald-500/20 text-emerald-300 border-l-2 border-emerald-500">
                          {card.diffAfter}
                        </div>
                      </div>

                      {/* Tactile Y / APPROVE & N / REJECT Buttons */}
                      <div className="grid grid-cols-2 gap-1.5">
                        <button
                          onClick={(e) => handleApproveHitl(card.id, e)}
                          className="py-1.5 px-2 rounded-xl font-mono-tech text-[10px] font-bold bg-amber-400 hover:bg-amber-300 text-slate-950 shadow-[0_0_16px_rgba(251,191,36,0.4)] transition-all"
                        >{t('approve')}</button>
                        <button
                          onClick={(e) => handleRejectHitl(card.id, e)}
                          className={`py-1.5 px-2 rounded-xl font-mono-tech text-[10px] font-semibold border transition-colors ${
                            darkMode
                              ? 'bg-white/[0.06] hover:bg-rose-500/25 border-white/15 text-slate-200 hover:text-rose-300'
                              : 'bg-white/80 hover:bg-rose-50 border-slate-300 text-slate-800'
                          }`}
                        >{t('reject')}</button>
                      </div>
                    </ContentCard>
                  );
                }

                // 05 SHIPPED CARD
                return (
                  <ContentCard
                    key={card.id}

                    variant="default"
                    onClick={() => {
                      openTopic(card.id);
                    }}
                    className="p-3 cursor-pointer opacity-85 hover:opacity-100"
                  >
                    <div className="flex items-center justify-between mb-1">
                      <span className="inline-flex items-center gap-1 font-mono-tech text-[10px] text-emerald-400">
                        <CheckCircle2 className="w-3.5 h-3.5" />{t('shipped')}</span>
                      <span className={`font-mono-tech text-[10px] ${textDim}`}>
                        {card.shippedAt ? new Date(card.shippedAt).toLocaleTimeString(locale, {hour:'numeric', minute:'2-digit'}) : t('shipped')}
                      </span>
                    </div>
                    <h3 className="font-mono-tech font-semibold text-xs mb-1">{card.titleKey ? t(card.titleKey) : card.title}</h3>
                    <div className={`font-mono-tech text-[10px] flex items-center justify-between ${textDim}`}>
                      <span>{card.project}</span>
                      <span className="text-emerald-400/90">{t(card.diffStatKey ?? 'shipped')}</span>
                    </div>
                  </ContentCard>
                );
              })}
            </div>
          </section>
        );
      })}
      </div>
    </main>
  );
}
