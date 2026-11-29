import React from 'react';
import type { Session } from './session';
import type { Appearance } from '../../useAppearance';

interface Props {
  appearance: Appearance;
  sessions: Session[];
  activeSessionIdx: number;
  onSelect: (index: number) => void;
}

export function SessionLog({ appearance, sessions, activeSessionIdx, onSelect }: Props) {
  const { darkMode, t, textDim } = appearance;
  return (
    <div className="space-y-2.5">
      <div className="flex items-center justify-between">
        <span className="font-mono-tech text-xs font-bold uppercase tracking-wider text-cyan-400">{t('sessions', {count:sessions.length})}
        </span>
        <span className={`font-mono-tech text-[10px] ${textDim}`}>{t('tty')}</span>
      </div>

      <div className="flex flex-wrap gap-1.5">
        {sessions.map((sess, idx) => {
          const active = idx === activeSessionIdx;
          return (
            <button
              key={sess.id}
              onClick={() => onSelect(idx)}
              className={`px-3 py-1.5 rounded-xl border font-mono-tech text-xs flex items-center gap-2 transition-all ${
                active
                  ? 'bg-cyan-500/25 border-cyan-400 text-cyan-200 shadow-[0_0_15px_rgba(34,211,238,0.2)]'
                  : darkMode
                  ? 'bg-white/[0.04] border-white/10 text-slate-300'
                  : 'bg-white/70 border-slate-300 text-slate-700'
              }`}
            >
              <span
                className={`w-1.5 h-1.5 rounded-full ${
                  sess.status === 'DONE'
                    ? 'bg-emerald-400'
                    : sess.status === 'BLOCKED'
                    ? 'bg-amber-400'
                    : 'bg-cyan-400 motion-safe:animate-pulse motion-safe:[animation-iteration-count:2]'
                }`}
              />
              <span>
                {sess.id}: {sess.name}
              </span>
              <span className="text-[10px] opacity-80">[{sess.progress}%]</span>
            </button>
          );
        })}
      </div>

      <div className="rounded-2xl bg-black/55 border border-white/15 p-4 font-mono-tech text-xs space-y-1.5 min-h-[210px] max-h-[290px] overflow-y-auto scrollbar-thin">
        {(sessions[activeSessionIdx]?.logs || []).map((line, i) => {
          const isWarn = line.includes('WARN') || line.includes('HITL');
          const isHuman = line.includes('HUMAN');
          const isDone = line.includes('DONE') || line.includes('SHIPPED');
          return (
            <div
              key={i}
              className={
                isHuman
                  ? 'text-cyan-300 font-semibold'
                  : isWarn
                  ? 'text-amber-300'
                  : isDone
                  ? 'text-emerald-400'
                  : 'text-slate-200'
              }
            >
              {line}
            </div>
          );
        })}
      </div>
    </div>
  );
}
