import { useEffect, useLayoutEffect, useState } from 'react';

type Scheme = 'light' | 'dark';
const storageKey = 'cala.workspace.theme';
const system = window.matchMedia('(prefers-color-scheme: dark)');

function savedScheme(): Scheme | null {
  try {
    const value = localStorage.getItem(storageKey);
    if (value === 'light' || value === 'dark') return value;
  } catch { /* Storage is optional for local previews. */ }
  return null;
}

export function useTheme() {
  const [override, setOverride] = useState(savedScheme);
  const [systemDark, setSystemDark] = useState(system.matches);
  const darkMode = override ? override === 'dark' : systemDark;

  useEffect(() => {
    const syncSystem = () => setSystemDark(system.matches);
    const syncStorage = (event: StorageEvent) => {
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
  const toggleTheme = () => setTheme(darkMode ? 'light' : 'dark');
  return {darkMode, toggleTheme, themeMode: override ?? 'system' as const, setTheme};
}
