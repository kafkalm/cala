export interface ProjectSummary { id: string; name: string; icon?: string | null; workdir?: string | null; default_agent?:string;default_provider_id?:string|null; default_model?:string|null; default_reasoning_effort?:string|null; default_service_tier?:string|null; default_worktree?:boolean;
  agent_default?: {provider_id:string;model:string|null;reasoning_effort:string|null;service_tier:string|null};
}
export function projectAgentChoice(project?: ProjectSummary) {
  return {
    agent: project?.default_agent || 'codex',
    provider_id: project?.default_provider_id || undefined,
    model: project?.default_model || undefined,
    reasoning_effort: project?.default_reasoning_effort || undefined,
    service_tier: project?.default_service_tier || undefined,
  };
}
export function topicAgentChoice(project?: ProjectSummary) {
  const inherited=project?.agent_default;
  if(!inherited)return projectAgentChoice(project);
  return {
    agent: project?.default_agent || 'codex',
    provider_id: inherited.provider_id,
    model: inherited.model ?? undefined,
    reasoning_effort: inherited.reasoning_effort ?? undefined,
    service_tier: inherited.service_tier ?? undefined,
  };
}
export interface NamedProject extends ProjectSummary { icon: string }
export type NewProject = NamedProject & {clone_url?: string};
export type Project = NamedProject;
