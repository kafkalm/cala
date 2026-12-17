import {presets,type TerminalTheme} from './features/session/terminalThemes';
import { useEffect, useLayoutEffect, useState } from 'react';

type Scheme = 'light' | 'dark';
const storageKey = 'cala.workspace.theme';
const terminalKey = 'cala.workspace.terminalTheme';
const fontSizeKey = 'cala.workspace.chatFontSize';
export const chatFontSizes = ['13', '14', '15', '16', '17', '18', '20'] as const;
type ChatFontSize = typeof chatFontSizes[number];

function savedChatFontSize() {
  try {
    const saved = localStorage.getItem(fontSizeKey);
    return chatFontSizes.find(size => size === saved);
  } catch { return undefined; }
}

function savedTerminalTheme(): TerminalTheme {
  try {
    const name = localStorage.getItem(terminalKey);
    if (name && Object.hasOwn(presets,name)) return name as TerminalTheme;
  } catch { /* Storage may be unavailable. */ }
  return 'auto';
}
const system = window.matchMedia('(prefers-color-scheme: dark)');

function savedScheme(): Scheme | null {
  try {
    const value = localStorage.getItem(storageKey);
    if (value === 'light' || value === 'dark') return value;
  } catch { /* Storage may be unavailable. */ }
  return null;
}

export function useTheme() {
  const [chatFontSize, setSize] = useState(savedChatFontSize);
  const [terminalTheme, setTerminal] = useState(savedTerminalTheme);
  const [override, setOverride] = useState(savedScheme);
  const [systemDark, setSystemDark] = useState(system.matches);
  const darkMode = override ? override === 'dark' : systemDark;

  useEffect(() => {
    const syncSystem = () => setSystemDark(system.matches);
    const syncStorage = (event: StorageEvent) => {
      if (!event.key || event.key === fontSizeKey) setSize(savedChatFontSize());
      if (!event.key || event.key === terminalKey) setTerminal(savedTerminalTheme());
      if (!event.key || event.key === storageKey) setOverride(savedScheme());
    };
    system.addEventListener('change', syncSystem);
    syncSystem();
    window.addEventListener('storage', syncStorage);
    return () => {
      system.removeEventListener('change', syncSystem);
      window.removeEventListener('storage', syncStorage);
    };
  }, []);
  useLayoutEffect(() => {
    document.querySelector<HTMLMetaElement>('meta[name="color-scheme"]')!.content = override ?? 'light dark';
  }, [override]);

  function setTheme(mode: Scheme | 'system') {
    const next = mode === 'system' ? null : mode;
    setOverride(next);
    try {
      if (next) localStorage.setItem(storageKey, next);
      else localStorage.removeItem(storageKey);
    } catch { /* The current tab can still switch themes. */ }
  }
  function setTerminalTheme(name: TerminalTheme) {
    setTerminal(name);
    try {
      if (name === 'auto') localStorage.removeItem(terminalKey);
      else localStorage.setItem(terminalKey, name);
    } catch { /* Keep the selection in this window. */ }
  }
  function setChatFontSize(size: ChatFontSize) {
    setSize(size);
    try { localStorage.setItem(fontSizeKey, size); } catch { /* Keep the selection in this window. */ }
  }
  const toggleTheme = () => setTheme(darkMode ? 'light' : 'dark');
  return {chatFontSize, setChatFontSize, terminalTheme, setTerminalTheme, darkMode, toggleTheme, themeMode: override ?? 'system' as const, setTheme};
}
