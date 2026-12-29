import type { MessageKey } from '../../i18n';

import type { Session } from '../session/session';

export interface Topic {
  id: string;
  type: string;
  column: string;
  unmerged?: boolean;
  project: string;
  title: string;
  titleKey?: MessageKey;
  summaryKey: MessageKey;
  timestampKey: MessageKey;
  selectedBranch?: string;
  branches?: { id: string; label: string; descKey: MessageKey }[];
  sources?: { platform: string; handle: string; snippet: string; likes: string }[];
  waveform?: number[];
  liveTerminalLine?: string;
  riskLevel?: string;
  diffBefore?: string;
  diffAfter?: string;
  diffContext?: string;
  shippedAt?: number;
  diffStatKey?: MessageKey;
  sessions: Session[];
}

// Board grouping is independent from the existing card presentation.
export function boardStage(column: string) {
  if (column === 'HITL') return 'HITL';
  if (column === 'SHIPPED') return 'SHIPPED';
  return 'EXECUTING';
}
