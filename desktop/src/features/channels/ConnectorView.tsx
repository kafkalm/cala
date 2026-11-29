import React from 'react';
import { Radio } from 'lucide-react';
import type { useChannels } from './useChannels';
import type { Appearance } from '../../useAppearance';
import type { Topics } from '../topics/useTopics';
import { ContentCard } from '../../ui/ContentCard';
import { Sparkline } from '../../ui/Sparkline';

declare global { interface Window { calaFeishu?: {connect():Promise<void>} } }

interface Props {
  appearance: Appearance;
  topics: Pick<Topics, 'radarCards'>;
  channels: ReturnType<typeof useChannels>;
  setActiveView: (view: string) => void;
  handleSimulateIncomingSignal: () => void;
}

export function ConnectorView({ appearance, topics, channels, setActiveView, handleSimulateIncomingSignal }: Props) {
  const { darkMode, t, glassChromeStyle, textMuted, textDim, borderHairline } = appearance;
  const { radarCards } = topics;
  const { connectors, setConnectors, triageRule, setTriageRule } = channels;
  return (
    <main
      style={glassChromeStyle}
      className={`flex-1 rounded-2xl border overflow-y-auto p-6 scrollbar-thin ${borderHairline}`}
    >
      <div className="max-w-6xl mx-auto">
        <div className="flex flex-wrap items-center justify-between gap-4 mb-6">
          <div>
            <div className="font-mono-tech text-xs text-cyan-400 mb-1">{t('topology')}</div>
            <h1 className="text-xl font-bold tracking-tight">{t('connectorGraph')}</h1>
          </div>
          <div className="flex items-center gap-2.5">
            {window.calaFeishu && <button type="button" className="px-3 py-2 rounded-xl border text-sm" onClick={()=>void window.calaFeishu?.connect()}>{t('connectFeishu')}</button>}
            <button
              onClick={handleSimulateIncomingSignal}
              className="px-4 py-2 rounded-xl font-mono-tech text-xs font-semibold bg-gradient-to-r from-cyan-500 to-indigo-500 text-white shadow-[0_0_24px_rgba(34,211,238,0.35)] hover:opacity-95 flex items-center gap-2 transition-transform active:scale-95"
            >
              <Radio className="w-3.5 h-3.5 motion-safe:animate-pulse motion-safe:[animation-iteration-count:2]" />{t('simulateSignal')}</button>
            <button
              onClick={() => setActiveView('KANBAN')}
              className={`px-3 py-2 rounded-xl border font-mono-tech text-xs ${
                darkMode
                  ? 'bg-white/[0.06] border-white/[0.14] hover:border-cyan-400/50'
                  : 'bg-white/75 border-slate-300 hover:border-indigo-400'
              }`}
            >{t('backBoard')}</button>
          </div>
        </div>

        {/* 3-Column Interactive Node Graph with Glowing SVG Bezier Wires */}
        <div className="relative grid grid-cols-1 lg:grid-cols-11 gap-4 items-center">
          {/* COLUMN 01: INPUT SOURCES (4 cols) */}
          <ContentCard className="lg:col-span-4 p-4">
            <div className="flex items-center justify-between mb-3 pb-2 border-b border-white/[0.1]">
              <span className="font-mono-tech text-xs font-bold text-cyan-400">{t('inputSources')}</span>
              <span className={`font-mono-tech text-[10px] ${textDim}`}>{t('fiveStreams')}</span>
            </div>

            <div className="space-y-2.5">
              {connectors.map((conn) => (
                <div
                  key={conn.id}
                  onClick={() =>
                    setConnectors((prev) =>
                      prev.map((item) =>
                        item.id === conn.id ? { ...item, active: !item.active } : item
                      )
                    )
                  }
                  className={`p-3 rounded-xl border cursor-pointer flex items-center justify-between transition-all ${
                    conn.active
                      ? darkMode
                        ? 'bg-white/[0.05] border-white/[0.15]'
                        : 'bg-white/80 border-white shadow-sm'
                      : 'opacity-45 border-white/[0.05]'
                  }`}
                >
                  <div className="flex items-center gap-2.5">
                    <span
                      style={{ backgroundColor: conn.color, boxShadow: `0 0 10px ${conn.color}` }}
                      className="w-2.5 h-2.5 rounded-full"
                    />
                    <div>
                      <div className="font-mono-tech font-semibold text-xs">{t(conn.nameKey)}</div>
                      <div className={`font-mono-tech text-[10px] ${textDim}`}>
                        {t(conn.tagKey)} • {t(conn.metric, {count:conn.amount})}
                      </div>
                    </div>
                  </div>
                  <div
                    className={`w-9 h-5 rounded-full p-0.5 transition-colors ${
                      conn.active ? 'bg-emerald-500' : 'bg-slate-600'
                    }`}
                  >
                    <div
                      className={`w-4 h-4 rounded-full bg-white transition-transform ${
                        conn.active ? 'translate-x-4' : 'translate-x-0'
                      }`}
                    />
                  </div>
                </div>
              ))}
            </div>
          </ContentCard>

          {/* GLOWING SVG BEZIER WIRES (LEFT -> CENTER) */}
          <div className="hidden lg:flex lg:col-span-1 h-[360px] items-center justify-center">
            <svg viewBox="0 0 80 360" className="w-full h-full overflow-visible">
              {connectors.map((conn) => (
                <g key={conn.id}>
                  <path
                    d={`M 0 ${conn.yPos} C 40 ${conn.yPos}, 40 180, 80 180`}
                    fill="none"
                    stroke={conn.active ? conn.color : 'rgba(148,163,184,0.2)'}
                    strokeWidth={conn.active ? '2.2' : '1'}
                    strokeDasharray={conn.active ? 'none' : '4 4'}
                    style={{
                      filter: conn.active ? `drop-shadow(0 0 6px ${conn.color})` : 'none'
                    }}
                  />
                  <circle
                    cx="0"
                    cy={conn.yPos}
                    r="3.5"
                    fill={conn.active ? conn.color : '#64748B'}
                  />
                </g>
              ))}
              <circle cx="80" cy="180" r="4.5" fill="#C084FC" />
            </svg>
          </div>

          {/* COLUMN 02: AGENT TRIAGE & FILTER MATRIX (3 cols) */}
          <ContentCard variant="idea" className="lg:col-span-3 p-4">
            <div className="flex items-center justify-between mb-3 pb-2 border-b border-purple-400/25">
              <span className="font-mono-tech text-xs font-bold text-purple-300">{t('triage')}</span>
              <span className="font-mono-tech text-[10px] px-1.5 py-0.5 rounded bg-purple-500/20 text-purple-200">{t('sentinel')}</span>
            </div>

            <label className={`block font-mono-tech text-[10px] uppercase mb-1.5 ${textDim}`}>{t('filterPolicy')}</label>
            <textarea
              rows={5}
              value={triageRule ?? t('defaultRule')}
              onChange={(e) => setTriageRule(e.target.value)}
              className={`w-full p-2.5 rounded-xl border font-mono-tech text-[11px] leading-relaxed outline-none mb-3 ${
                darkMode
                  ? 'bg-black/35 border-purple-400/30 text-slate-100 focus:border-purple-300'
                  : 'bg-white/80 border-purple-300 text-slate-900'
              }`}
            />

            <div
              className={`p-3 rounded-xl border ${
                darkMode ? 'bg-black/30 border-white/[0.08]' : 'bg-white/75 border-purple-200'
              }`}
            >
              <div className="flex items-center justify-between font-mono-tech text-[10px] mb-1.5">
                <span className={textMuted}>{t('noiseSuppressed')}</span>
                <span className="text-emerald-400 font-bold">94.2%</span>
              </div>
              <Sparkline
                data={[18, 34, 62, 48, 85, 76, 91, 68, 88, 95, 82, 90]}
                color="#C084FC"
                width={185}
                height={32}
              />
            </div>
          </ContentCard>

          {/* GLOWING SVG BEZIER WIRES (CENTER -> RIGHT) */}
          <div className="hidden lg:flex lg:col-span-1 h-[360px] items-center justify-center">
            <svg viewBox="0 0 80 360" className="w-full h-full overflow-visible">
              <path
                d="M 0 180 C 40 180, 40 110, 80 110"
                fill="none"
                stroke="#22D3EE"
                strokeWidth="2.4"
                style={{ filter: 'drop-shadow(0 0 6px #22D3EE)' }}
              />
              <path
                d="M 0 180 C 40 180, 40 250, 80 250"
                fill="none"
                stroke="#FBBF24"
                strokeWidth="2.4"
                style={{ filter: 'drop-shadow(0 0 6px #FBBF24)' }}
              />
              <circle cx="0" cy="180" r="4.5" fill="#C084FC" />
              <circle cx="80" cy="110" r="4" fill="#22D3EE" />
              <circle cx="80" cy="250" r="4" fill="#FBBF24" />
            </svg>
          </div>

          {/* COLUMN 03: AUTO-ROUTING TARGETS (2 cols -> use 2 cols) */}
          <div className="lg:col-span-2 space-y-3">
            <ContentCard className="p-3.5">
              <div className="font-mono-tech text-xs font-bold text-cyan-400 mb-1">{t('toRadar')}</div>
              <p className={`text-[11px] leading-relaxed mb-2 ${textMuted}`}>{t('clusterHelp')}</p>
              <span className="inline-block font-mono-tech text-[10px] px-2 py-0.5 rounded bg-cyan-500/20 text-cyan-300 border border-cyan-400/35">
                {radarCards.length} {t('activeClusters')}</span>
            </ContentCard>

            <ContentCard variant="hitl" className="p-3.5">
              <div className="font-mono-tech text-xs font-bold text-amber-400 mb-1">{t('toAlerts')}</div>
              <p className={`text-[11px] leading-relaxed mb-2 ${textMuted}`}>{t('alertHelp')}</p>
              <button
                onClick={() => setActiveView('REMOTE')}
                className="w-full py-1.5 rounded-lg font-mono-tech text-[10px] font-bold bg-amber-400 text-slate-950 hover:bg-amber-300 transition-colors"
              >{t('openRemote')}</button>
            </ContentCard>
          </div>
        </div>
      </div>
    </main>
  );
}
