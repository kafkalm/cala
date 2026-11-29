import React from 'react';
import { Send } from 'lucide-react';
import type { Appearance } from '../../useAppearance';

interface Props {
  appearance: Appearance;
  sessionId: string;
  draft: string;
  onChange: (text: string) => void;
  onSubmit: React.FormEventHandler<HTMLFormElement>;
}

export function SessionComposer({ appearance, sessionId, draft, onChange, onSubmit }: Props) {
  const { darkMode, t } = appearance;
  return (
    <form
      onSubmit={onSubmit}
      className={`p-3.5 border-t flex items-center gap-2 ${
        darkMode ? 'border-white/[0.12]' : 'border-slate-900/10'
      }`}
    >
      <input
        type="text"
        value={draft}
        onChange={(e) => onChange(e.target.value)}
        placeholder={t('sessionPlaceholder', {session: sessionId})}
        className={`flex-1 px-3.5 py-2 rounded-xl border font-mono-tech text-xs outline-none ${
          darkMode
            ? 'bg-black/35 border-white/15 text-white placeholder-slate-500 focus:border-cyan-400'
            : 'bg-white/80 border-slate-300 text-slate-900 placeholder-slate-400 focus:border-indigo-500'
        }`}
      />
      <button
        type="submit"
        className="px-4 py-2 rounded-xl bg-cyan-400 hover:bg-cyan-300 text-slate-950 font-mono-tech text-xs font-bold flex items-center gap-1.5 transition-colors"
      >
        <Send className="w-3.5 h-3.5" />
        <span>{t('inject')}</span>
      </button>
    </form>
  );
}
