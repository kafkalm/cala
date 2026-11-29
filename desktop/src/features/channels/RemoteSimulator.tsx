import React from 'react';
import { CheckCircle2, Mic } from 'lucide-react';
import type { useChannels } from './useChannels';
import type { Appearance } from '../../useAppearance';
import type { Topics } from '../topics/useTopics';

interface Props {
  appearance: Appearance;
  topics: Pick<Topics, 'hitlCards' | 'radarCards' | 'handleApproveHitl' | 'handleRejectHitl' | 'handleConvertRadarToTask' | 'handleInjectSessionInstruction'>;
  channels: ReturnType<typeof useChannels>;
  setActiveView: (view: string) => void;
}

export function RemoteSimulator({ appearance, topics, channels, setActiveView }: Props) {
  const { darkMode, t, glassChromeStyle, borderHairline } = appearance;
  const { hitlCards, radarCards, handleApproveHitl, handleRejectHitl, handleConvertRadarToTask, handleInjectSessionInstruction } = topics;
  const { wechatVoiceText, setWechatVoiceText } = channels;
  return (
    <main
      style={glassChromeStyle}
      className={`flex-1 rounded-2xl border overflow-y-auto p-6 scrollbar-thin ${borderHairline}`}
    >
      <div className="max-w-5xl mx-auto">
        <div className="flex flex-wrap items-center justify-between gap-4 mb-6">
          <div>
            <div className="font-mono-tech text-xs text-emerald-400 mb-1">{t('remoteCards')}</div>
            <h1 className="text-xl font-bold tracking-tight">{t('remoteHeading')}</h1>
          </div>
          <button
            onClick={() => setActiveView('KANBAN')}
            className={`px-3 py-2 rounded-xl border font-mono-tech text-xs ${
              darkMode
                ? 'bg-white/[0.06] border-white/[0.14] hover:border-cyan-400/50'
                : 'bg-white/75 border-slate-300 hover:border-indigo-400'
            }`}
          >{t('backBoard')}</button>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-2 gap-6">
          {/* MOBILE DEVICE 1: FEISHU / LARK */}
          <div
            style={{
              backgroundColor: 'rgba(10, 13, 22, 0.72)',
              backdropFilter: 'blur(32px) saturate(185%)',
              boxShadow:
                'inset 0 1px 0 0 rgba(255, 255, 255, 0.24), 0 24px 60px rgba(0, 0, 0, 0.6)'
            }}
            className="rounded-[34px] border border-white/20 p-4 text-slate-100 flex flex-col justify-between min-h-[480px]"
          >
            <div>
              {/* Dynamic Island Notch */}
              <div className="w-24 h-5 bg-black/80 rounded-full mx-auto mb-3 border border-white/10" />

              {/* Feishu App Top Bar */}
              <div className="flex items-center justify-between pb-3 mb-3 border-b border-white/10 font-mono-tech text-xs">
                <span className="font-bold text-sky-400 flex items-center gap-2">
                  <span className="w-2.5 h-2.5 rounded-full bg-sky-400 shadow-[0_0_8px_#38BDF8]" />{t('feishuBot')}</span>
                <span className="text-[10px] text-slate-400">{t('larkLatency')}</span>
              </div>

              {hitlCards.length > 0 ? (
                <div className="rounded-2xl border border-amber-400/60 bg-amber-500/10 p-4 space-y-3">
                  <div className="flex items-center justify-between font-mono-tech text-[11px]">
                    <span className="px-2 py-0.5 rounded bg-amber-500/20 text-amber-300 font-bold">{t('decisionRequired')}</span>
                    <span className="text-slate-400">{hitlCards[0].project}</span>
                  </div>

                  <div className="font-mono-tech font-bold text-sm text-white">
                    {hitlCards[0].titleKey ? t(hitlCards[0].titleKey) : hitlCards[0].title}
                  </div>
                  <p className="text-xs text-slate-300 leading-relaxed">
                    {t(hitlCards[0].summaryKey, {project: hitlCards[0].project})}
                  </p>

                  <div className="rounded-xl bg-black/55 border border-white/10 p-3 font-mono-tech text-xs space-y-1">
                    <div className="text-[10px] text-slate-500">{hitlCards[0].diffContext}</div>
                    <div className="text-rose-300">{hitlCards[0].diffBefore}</div>
                    <div className="text-emerald-300">{hitlCards[0].diffAfter}</div>
                  </div>

                  <div className="grid grid-cols-2 gap-2 pt-1">
                    <button
                      onClick={() => handleApproveHitl(hitlCards[0].id)}
                      className="py-2.5 rounded-xl bg-amber-400 hover:bg-amber-300 text-slate-950 font-mono-tech text-xs font-bold shadow-[0_0_20px_rgba(251,191,36,0.35)] transition-all"
                    >{t('approveMerge')}</button>
                    <button
                      onClick={() => handleRejectHitl(hitlCards[0].id)}
                      className="py-2.5 rounded-xl bg-white/10 hover:bg-rose-500/25 border border-white/15 text-slate-200 font-mono-tech text-xs font-semibold transition-all"
                    >{t('rejectMixed')}</button>
                  </div>
                </div>
              ) : (
                <div className="h-64 rounded-2xl border border-dashed border-white/15 flex flex-col items-center justify-center text-center p-4 font-mono-tech">
                  <CheckCircle2 className="w-8 h-8 text-emerald-400 mb-2" />
                  <div className="text-sm font-bold text-emerald-300">{t('allResolved')}</div>
                  <div className="text-xs text-slate-400 mt-1">{t('boardSync')}</div>
                </div>
              )}
            </div>

            <div className="mt-4 pt-2 border-t border-white/10 text-center font-mono-tech text-[10px] text-slate-400">{t('feishuSync')}</div>
          </div>

          {/* MOBILE DEVICE 2: WECHAT + VOICE-TO-AGENT STEERING */}
          <div
            style={{
              backgroundColor: 'rgba(10, 13, 22, 0.72)',
              backdropFilter: 'blur(32px) saturate(185%)',
              boxShadow:
                'inset 0 1px 0 0 rgba(255, 255, 255, 0.24), 0 24px 60px rgba(0, 0, 0, 0.6)'
            }}
            className="rounded-[34px] border border-white/20 p-4 text-slate-100 flex flex-col justify-between min-h-[480px]"
          >
            <div className="space-y-3">
              {/* Dynamic Island Notch */}
              <div className="w-24 h-5 bg-black/80 rounded-full mx-auto mb-3 border border-white/10" />

              {/* WeChat App Top Bar */}
              <div className="flex items-center justify-between pb-3 border-b border-white/10 font-mono-tech text-xs">
                <span className="font-bold text-emerald-400 flex items-center gap-2">
                  <span className="w-2.5 h-2.5 rounded-full bg-emerald-400 shadow-[0_0_8px_#34D399]" />{t('wechatBot')}</span>
                <span className="text-[10px] text-slate-400">{t('wechatLatency')}</span>
              </div>

              {/* Radar Alert Card inside WeChat */}
              {radarCards.length > 0 ? (
                <div className="rounded-2xl border border-cyan-400/45 bg-cyan-500/10 p-3.5 space-y-2.5">
                  <div className="flex items-center justify-between font-mono-tech text-[10px]">
                    <span className="text-cyan-300 font-bold">
                      [{radarCards[0].project}{t('proactiveRadar')}</span>
                    <span className="text-slate-400">{radarCards[0].id}</span>
                  </div>
                  <div className="font-semibold text-sm text-white">{radarCards[0].titleKey ? t(radarCards[0].titleKey) : radarCards[0].title}</div>
                  <p className="text-xs text-slate-300 leading-relaxed">{t(radarCards[0].summaryKey, {project: radarCards[0].project})}</p>
                  <button
                    onClick={() => handleConvertRadarToTask(radarCards[0].id)}
                    className="w-full py-2 rounded-xl bg-cyan-500/25 hover:bg-cyan-500/35 border border-cyan-400/50 text-cyan-200 font-mono-tech text-xs font-semibold transition-colors"
                  >{t('promoteDesktop')}</button>
                </div>
              ) : (
                <div className="rounded-2xl border border-white/10 bg-white/[0.04] p-4 font-mono-tech text-xs text-slate-300">{t('allTriaged')}</div>
              )}

              {/* Simulated Voice-to-Instruction Bar */}
              <div className="rounded-2xl border border-purple-400/45 bg-purple-500/15 p-3.5 space-y-2.5">
                <div className="flex items-center justify-between font-mono-tech text-[11px] text-purple-200">
                  <span className="flex items-center gap-1.5 font-semibold">
                    <Mic className="w-3.5 h-3.5 text-rose-400 motion-safe:animate-pulse motion-safe:[animation-iteration-count:2]" />{t('voiceSteering')}</span>
                  <span className="text-[10px] text-purple-300">Whisper-Live</span>
                </div>
                <p className="text-[11px] text-slate-300">{t('steeringHelp')}</p>
                <div className="flex items-center gap-2">
                  <input
                    type="text"
                    value={wechatVoiceText ?? t('defaultVoice')}
                    onChange={(e) => setWechatVoiceText(e.target.value)}
                    className="flex-1 px-2.5 py-1.5 rounded-xl bg-black/45 border border-white/15 font-mono-tech text-xs text-slate-100 outline-none"
                  />
                  <button
                    onClick={() =>
                      handleInjectSessionInstruction(null, wechatVoiceText ?? t('defaultVoice'), 'WECHAT_VOICE')
                    }
                    className="px-3.5 py-1.5 rounded-xl bg-emerald-400 hover:bg-emerald-300 text-slate-950 font-mono-tech text-xs font-bold transition-colors"
                  >{t('send')}</button>
                </div>
              </div>
            </div>

            <div className="mt-4 pt-2 border-t border-white/10 text-center font-mono-tech text-[10px] text-slate-400">{t('voiceHelp')}</div>
          </div>
        </div>
      </div>
    </main>
  );
}
