import { useEffect, useRef, useState } from 'react';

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
  const transitionTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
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
  useEffect(() => {
    document.querySelector<HTMLMetaElement>('meta[name="color-scheme"]')!.content = override ?? 'light dark';
  }, [override]);

  useEffect(() => () => {
    if (transitionTimer.current) clearTimeout(transitionTimer.current);
    document.documentElement.classList.remove('theme-shifting');
  }, []);

  function toggleTheme() {
    if (!window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
      if (transitionTimer.current) clearTimeout(transitionTimer.current);
      document.documentElement.classList.add('theme-shifting');
      transitionTimer.current = setTimeout(() => {
        document.documentElement.classList.remove('theme-shifting');
        transitionTimer.current = null;
      }, 1200);
    }
    const target = darkMode ? 'light' : 'dark';
    const next = (target === 'dark') === system.matches ? null : target;
    setOverride(next);
    try {
      if (next) localStorage.setItem(storageKey, next);
      else localStorage.removeItem(storageKey);
    } catch { /* The current tab can still switch themes. */ }
  }
  return {darkMode, toggleTheme};
}
