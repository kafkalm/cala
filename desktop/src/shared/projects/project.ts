export interface NamedProject { id: string; name: string; icon: string; workdir?: string | null; default_agent?:string;default_provider_id?:string|null; default_model?:string|null; default_worktree?:boolean }
export type NewProject = NamedProject & {clone_url?: string};
export type Project = NamedProject;
