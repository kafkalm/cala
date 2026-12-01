import { useState, useEffect } from 'react';

const INITIAL_PROJECTS = [
  {
    id: 'PRJ_TITAN',
    name: 'PRJ_TITAN',
    status: 'active',
    sparkline: [32, 46, 41, 68, 62, 76, 71, 88, 84, 94, 90, 97],
    accent: '#10B981'
  },
  {
    id: 'PRJ_HYDRA',
    name: 'PRJ_HYDRA',
    status: 'hitl',
    sparkline: [48, 39, 55, 50, 38, 64, 78, 61, 44, 41, 47, 53],
    accent: '#F59E0B'
  }
];

export interface NamedProject { id: string; name: string; icon: string; workdir?: string | null; previewFolderName?: string; default_agent?:string;default_provider_id?:string|null; default_model?:string|null; default_worktree?:boolean }
export type Project = NamedProject | (typeof INITIAL_PROJECTS)[number];
const key = 'cala.workspace.customProjects';

export function useProjects() {
  const [projects, setProjects] = useState(INITIAL_PROJECTS);
  const [custom, setCustom] = useState<NamedProject[]>(() => {
    try { return JSON.parse(localStorage.getItem(key) ?? '[]'); } catch { return []; }
  });
  function addProject(project: NamedProject) {
    const next = [...custom, project];
    setCustom(next);
    try { localStorage.setItem(key, JSON.stringify(next)); } catch { /* Use session state. */ }
  }
  // Live telemetry pulse simulation
  useEffect(() => {
    const interval = setInterval(() => {
      setProjects((prev) =>
        prev.map((p) => {
          const nextVal = Math.max(
            22,
            Math.min(98, p.sparkline[p.sparkline.length - 1] + (Math.floor(Math.random() * 18) - 9))
          );
          return { ...p, sparkline: [...p.sparkline.slice(1), nextVal] };
        })
      );
    }, 2400);
    return () => clearInterval(interval);
  }, []);
  return { projects:[...projects,...custom], addProject };
}
