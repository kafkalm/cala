import english from '../../i18n/locales/en.json';
import type { Topic } from './topic';

export function createCommandTopic(isTask: boolean, cleanTitle: string, targetProject: string, agent: string): Topic {
  return {
    id: `${isTask ? 'TASK' : 'IDEA'}-${Math.floor(500 + Math.random() * 400)}`,
    type: isTask ? 'TASK' : 'IDEA',
    column: isTask ? 'EXECUTING' : 'EXPLORING',
    project: targetProject,
    title: `${isTask ? 'TASK' : 'IDEA'}: ${cleanTitle.toUpperCase()}`,
    summaryKey: isTask ? 'spawnTask' : 'spawnIdea',
    selectedBranch: 'BRANCH_A',
    branches: [
      { id: 'BRANCH_A', label: 'BRANCH_A', descKey: 'branch6' },
      { id: 'BRANCH_B', label: 'BRANCH_B', descKey: 'branch7' },
      { id: 'BRANCH_C', label: 'BRANCH_C', descKey: 'branch8' }
    ],
    liveTerminalLine: 'INFO: Initializing parallel sub-agent contexts...',
    timestampKey: 'timestamp5',
    sessions: [
      {
        id: 'S1',
        name: isTask ? agent : 'EXPLORE_AGENT',
        status: 'RUNNING',
        progress: 28,
        logs: [
          `[NOW] INFO: Spawned from ⌘K Glass Palette -> "${cleanTitle}"`,
          `[NOW] INFO: Mounting repository context for ${targetProject}...`
        ]
      },
      ...(!isTask ? [{
        id: 'S2',
        name: 'VERIFY_AGENT',
        status: 'RUNNING',
        progress: 14,
        logs: ['[NOW] INFO: Preparing isolated verification sandbox...']
      }] : [])
    ]
  };
}

export function createInspiration(text: string): Topic {
  return {
    id: `IDEA-${Math.floor(600 + Math.random() * 300)}`,
    type: 'IDEA',
    column: 'EXPLORING',
    project: 'INSPIRATION',
    title: `IDEA: ${text.toUpperCase()}`,
    summaryKey: 'dropSummary',
    selectedBranch: 'BRANCH_A',
    branches: [
      { id: 'BRANCH_A', label: 'BRANCH_A', descKey: 'branch9' },
      { id: 'BRANCH_B', label: 'BRANCH_B', descKey: 'branch10' },
      { id: 'BRANCH_C', label: 'BRANCH_C', descKey: 'branch11' }
    ],
    timestampKey: 'timestamp5',
    sessions: [
      {
        id: 'S1',
        name: 'IDEA_SYNTH',
        status: 'RUNNING',
        progress: 35,
        logs: [
          `[NOW] INFO: Inspiration captured: "${text}"`,
          '[NOW] INFO: Diverging into 3 technical feasibility branches...'
        ]
      }
    ]
  };
}

export function simulateSignal(): Topic {
  return {
    id: `RAD-${Math.floor(110 + Math.random() * 890)}`,
    type: 'RADAR',
    column: 'RADAR',
    project: 'PRJ_TITAN',
    title: english.safariTitle,
    titleKey: 'safariTitle',
    summaryKey: 'safariSummary',
    sources: [
      { platform: 'RED', handle: '小红书 · 极客玩家', snippet: 'Safari 打开看板切深色模式的时候背景光晕会闪一下', likes: '642' },
      { platform: 'X', handle: '@ui_craftsman', snippet: 'Noticed GPU layer repaint on Safari 18 when toggling theme', likes: '418' }
    ],
    waveform: [30, 55, 78, 94, 88, 70, 82, 96, 91, 85, 79, 92],
    timestampKey: 'timestamp5',
    sessions: [
      {
        id: 'S1',
        name: 'RADAR_SENTINEL',
        status: 'DONE',
        progress: 100,
        logs: [
          '[NOW] INFO: Detected anomaly spike across Xiaohongshu & X streams',
          '[NOW] INFO: Auto-clustered 9 matching bug reports & attached DOM trace'
        ]
      }
    ]
  };
}
