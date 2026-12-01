import type {ExecutionMetrics} from '../topics/TopicExecutionCard';
export interface Session extends ExecutionMetrics {
  provider?:string;
  model?:string;
  reasoning_effort?:string|null;
  attention?:{title:string;kind:string;since?:number};
  id: string;
  name: string;
  status: string;
  progress: number;
  logs: string[];
}
