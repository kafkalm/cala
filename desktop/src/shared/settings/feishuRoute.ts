export type FeishuAuthPhase = 'idle' | 'starting' | 'scan' | 'connected' | 'error';

export type FeishuUserAuth = {
  grant?: string;
  phase?: FeishuAuthPhase;
  qr?: string;
  size?: number;
  expires?: number;
  canSend?: boolean;
  message?: string;
};

export type FeishuRouteSummary = {
  role: 'personal' | 'project';
  project_ids: string[];
  visibility: 'private' | 'original';
  grant?: string | null;
  authorization?: FeishuUserAuth;
};

export type FeishuEligibleProject = {
  id: string;
  name: string;
  icon?: string | null;
  space: string;
  groups?: string[];
};

export type FeishuRouteDetail = FeishuRouteSummary & {
  projects: FeishuEligibleProject[];
  group_names?: Record<string, string>;
};

export type ProjectGroupInfo = {
  id: string;
  name: string;
  icon: string;
  order: number;
};

type RawRoute = {
  role?: string;
  project?: string | null;
  project_ids?: string[] | null;
  visibility?: string;
  grant?: string | null;
  authorization?: FeishuUserAuth;
  projects?: FeishuEligibleProject[];
  group_names?: Record<string, string>;
};

export function normalizeRoute(raw?: RawRoute | null): FeishuRouteSummary {
  const role = raw?.role === 'personal' ? 'personal' : 'project';
  const project_ids = Array.isArray(raw?.project_ids)
    ? raw.project_ids.filter((id): id is string => typeof id === 'string' && id.length > 0)
    : raw?.project
      ? [raw.project]
      : [];
  const visibility = raw?.visibility === 'original' ? 'original' : 'private';
  return {
    role,
    project_ids: role === 'personal' ? [] : project_ids,
    visibility,
    grant: raw?.grant ?? null,
    authorization: raw?.authorization,
  };
}

export function normalizeRouteDetail(raw?: RawRoute | null): FeishuRouteDetail {
  const base = normalizeRoute(raw);
  const projects = Array.isArray(raw?.projects)
    ? raw.projects.map((p) => ({
        id: p.id,
        name: p.name,
        icon: p.icon ?? null,
        space: p.space,
        groups: Array.isArray(p.groups) ? p.groups : [],
      }))
    : [];
  const group_names =
    raw?.group_names && typeof raw.group_names === 'object' ? raw.group_names : undefined;
  return { ...base, projects, group_names };
}

const ORG_PREFIX = 'cala.project-organization.v1';

// Read sidebar project groups across Spaces so the picker can display them as
// a secondary level under each Space.
export function readProjectGroupMap(): Record<string, ProjectGroupInfo> {
  const result: Record<string, ProjectGroupInfo> = {};
  try {
    if (typeof localStorage === 'undefined') return result;
    for (let i = 0; i < localStorage.length; i++) {
      const key = localStorage.key(i);
      if (!key || (key !== ORG_PREFIX && !key.startsWith(ORG_PREFIX + '.'))) continue;
      const stored = JSON.parse(localStorage.getItem(key) ?? 'null');
      if (!Array.isArray(stored?.groups) || !stored.styles || typeof stored.styles !== 'object') continue;
      const byId = new Map<string, ProjectGroupInfo>();
      stored.groups.forEach((g: { id?: string; name?: string; icon?: string }, idx: number) => {
        if (typeof g?.id === 'string' && typeof g?.name === 'string') {
          byId.set(g.id, { id: g.id, name: g.name, icon: g.icon || '📁', order: idx });
        }
      });
      for (const [projectId, style] of Object.entries(stored.styles as Record<string, { group?: string }>)) {
        const info = style?.group ? byId.get(style.group) : undefined;
        if (info) result[projectId] = info;
      }
    }
  } catch {
    // Storage may be unavailable in tests or restricted contexts.
  }
  return result;
}

export function formatCountdown(expires?: number, now = Date.now()): string {
  if (!expires) return '';
  const remaining = Math.max(0, Math.floor((expires - now) / 1000));
  const m = String(Math.floor(remaining / 60)).padStart(2, '0');
  const s = String(remaining % 60).padStart(2, '0');
  return `${m}:${s}`;
}
