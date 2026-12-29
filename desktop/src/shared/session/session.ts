import type {ExecutionMetrics} from '../topics/TopicExecutionCard';
export interface Session extends ExecutionMetrics {
  agent?:string;
  model?:string;
  reasoning_effort?:string|null;
  service_tier?:string|null;
  context_window?:number|null;
  attention?:{title:string;kind:string;since?:number};
  id: string;
  name: string;
  status: string;
  progress: number;
  logs: string[];
}
