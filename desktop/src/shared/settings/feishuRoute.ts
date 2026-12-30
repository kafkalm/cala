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
    project_ids,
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
