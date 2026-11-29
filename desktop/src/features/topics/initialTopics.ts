import english from '../../i18n/locales/en.json';
import type { Topic } from './topic';

export const INITIAL_CARDS: Topic[] = [
  {
    id: 'RAD-101',
    type: 'RADAR',
    column: 'RADAR',
    project: 'PRJ_HYDRA',
    title: english.loginTitle,
    titleKey: 'loginTitle',
    summaryKey: 'loginSummary',
    sources: [
      { platform: 'X', handle: '@dev_kaito', snippet: 'WeChat login hangs on white screen after redirect on iOS 17.5', likes: '2.4k' },
      { platform: 'RED', handle: '小红书 · 科技薯', snippet: '更新完新版之后微信快捷登录直接白屏卡死，重启也没用', likes: '1.8k' },
      { platform: 'MAIL', handle: 'vip@enterprise.io', snippet: '3 iOS field devices blocked on WeChat OAuth callback', likes: 'P1' }
    ],
    waveform: [26, 52, 88, 95, 78, 96, 89, 66, 92, 99, 84, 76],
    timestampKey: 'timestamp1',
    sessions: [
      {
        id: 'S1',
        name: 'TRIAGE_AGENT',
        status: 'DONE',
        progress: 100,
        logs: [
          '[15:38:10] INFO: Ingested 15 raw signals from X, Xiaohongshu & Support Email',
          '[15:38:12] INFO: Deduplicated & clustered under signature #IOS_WX_OAUTH_HANG',
          '[15:38:14] INFO: Root cause hypothesis: Universal Link fallback race condition',
          '[15:38:15] READY: Awaiting promotion to multi-session execution task'
        ]
      }
    ]
  },
  {
    id: 'IDEA-204',
    type: 'IDEA',
    column: 'EXPLORING',
    project: 'PRJ_TITAN',
    title: english.routingTitle,
    titleKey: 'routingTitle',
    summaryKey: 'routingSummary',
    selectedBranch: 'BRANCH_B',
    branches: [
      { id: 'BRANCH_A', label: 'BRANCH_A', descKey: 'branch1' },
      { id: 'BRANCH_B', label: 'BRANCH_B', descKey: 'branch2' },
      { id: 'BRANCH_C', label: 'BRANCH_C', descKey: 'branch3' }
    ],
    timestampKey: 'timestamp2',
    sessions: [
      {
        id: 'S1',
        name: 'ARCHITECT_SIM',
        status: 'RUNNING',
        progress: 78,
        logs: [
          '[15:30:01] INFO: Spawning 3 divergent architectural hypothesis branches...',
          '[15:32:18] INFO: BRANCH_A benchmarked at 42ms p95 overhead',
          '[15:35:40] INFO: BRANCH_B benchmarked at 19ms p95 overhead (Recommended)',
          '[15:39:12] INFO: Synthesizing migration blueprint for human adoption...'
        ]
      },
      {
        id: 'S2',
        name: 'COST_MODELER',
        status: 'DONE',
        progress: 100,
        logs: [
          '[15:31:00] INFO: Simulated 10M daily routing requests',
          '[15:34:22] INFO: BRANCH_B reduces egress bandwidth spend by 41.2%'
        ]
      }
    ]
  },
  {
    id: 'IDEA-205',
    type: 'IDEA',
    column: 'EXPLORING',
    project: 'INSPIRATION',
    title: english.voiceTitle,
    titleKey: 'voiceTitle',
    summaryKey: 'voiceSummary',
    selectedBranch: 'BRANCH_A',
    branches: [
      { id: 'BRANCH_A', label: 'BRANCH_A', descKey: 'branch4' },
      { id: 'BRANCH_B', label: 'BRANCH_B', descKey: 'branch5' }
    ],
    timestampKey: 'timestamp3',
    sessions: [
      {
        id: 'S1',
        name: 'PROTO_AGENT',
        status: 'RUNNING',
        progress: 64,
        logs: [
          '[15:02:11] INFO: Captured quick drop from Inspiration sandbox',
          '[15:05:49] INFO: Scaffolding CoreAudio ring-buffer prototype...'
        ]
      }
    ]
  },
  {
    id: 'TASK-309',
    type: 'TASK',
    column: 'EXECUTING',
    project: 'PRJ_TITAN',
    title: english.pipelineTitle,
    titleKey: 'pipelineTitle',
    summaryKey: 'pipelineSummary',
    liveTerminalLine: 'WARN: Retrying chunk 04/12 worker pool...',
    timestampKey: 'timestamp5',
    sessions: [
      {
        id: 'S1',
        name: 'API_CORE',
        status: 'RUNNING',
        progress: 82,
        logs: [
          '[15:40:01] INFO: Compiling edge worker assets (rustwasm)...',
          '[15:40:19] INFO: Bundled 14 route handlers in 1.84s',
          '[15:41:02] WARN: Retrying chunk 04/12 worker pool handshake...',
          '[15:41:45] INFO: Handshake stabilized; streaming canary build 82%'
        ]
      },
      {
        id: 'S2',
        name: 'DB_MIGRATION',
        status: 'DONE',
        progress: 100,
        logs: [
          '[15:39:10] INFO: Checking lock contention on shards [0..7]',
          '[15:39:44] INFO: Applied non-blocking index idx_session_telemetry',
          '[15:40:05] DONE: Schema v48 verified across all replicas'
        ]
      },
      {
        id: 'S3',
        name: 'UNIT_TESTS',
        status: 'RUNNING',
        progress: 45,
        logs: [
          '[15:40:30] INFO: Executing 312 integration assertions in parallel...',
          '[15:41:18] INFO: 141/312 passed (0 failures)'
        ]
      }
    ]
  },
  {
    id: 'TASK-408',
    type: 'TASK',
    column: 'HITL',
    project: 'PRJ_HYDRA',
    title: english.budgetTitle,
    titleKey: 'budgetTitle',
    summaryKey: 'budgetSummary',
    riskLevel: 'HIGH',
    diffBefore: '- budget: 50k',
    diffAfter: '+ budget: 120k',
    diffContext: 'config/autoscale_policy.toml • Line 42',
    timestampKey: 'timestamp4',
    sessions: [
      {
        id: 'S1',
        name: 'INFRA_GUARD',
        status: 'BLOCKED',
        progress: 91,
        logs: [
          '[15:41:01] INFO: Detected 3.4x traffic surge from APAC gateway',
          '[15:41:22] INFO: Proposed raising burst budget from 50k -> 120k',
          '[15:41:23] HITL: Policy threshold exceeded (>100k). Halting execution.',
          '[15:41:24] REMOTE: Dispatched native approval card to Feishu & WeChat.'
        ]
      },
      {
        id: 'S2',
        name: 'LOAD_BALANCER',
        status: 'DONE',
        progress: 100,
        logs: [
          '[15:40:50] INFO: Warmed 16 standby inference containers',
          '[15:41:10] DONE: Ready to route traffic upon budget sign-off'
        ]
      }
    ]
  },
  {
    id: 'TASK-301',
    type: 'TASK',
    column: 'SHIPPED',
    project: 'PRJ_TITAN',
    title: english.diffTitle,
    titleKey: 'diffTitle',
    summaryKey: 'diffSummary',
    shippedAt: new Date(2000, 0, 1, 12, 44).getTime(),
    diffStatKey: 'diffLines',
    timestampKey: 'timestamp6',
    sessions: [
      {
        id: 'S1',
        name: 'CORE_BUILDER',
        status: 'DONE',
        progress: 100,
        logs: [
          '[12:43:50] INFO: All 84 benchmark assertions green',
          '[12:44:02] SHIPPED: Merged to main @ commit 8f94c2a'
        ]
      }
    ]
  }
];
