import { useState } from 'react';
import type { MessageKey } from '../../i18n';

export interface Connector {
  id: string; nameKey: MessageKey; tagKey: MessageKey; active: boolean;
  color: string; metric: MessageKey; amount: number; yPos: number;
}

const INITIAL_CONNECTORS: Connector[] = [
  { id: 'feishu', nameKey: 'name1', tagKey: 'tag1', active: true, color: '#38BDF8', metric: 'latency', amount: 18, yPos: 45 },
  { id: 'wechat', nameKey: 'name2', tagKey: 'tag1', active: true, color: '#34D399', metric: 'latency', amount: 42, yPos: 115 },
  { id: 'x', nameKey: 'name3', tagKey: 'tag2', active: true, color: '#818CF8', metric: 'signalsPerHour', amount: 142, yPos: 185 },
  { id: 'xhs', nameKey: 'name4', tagKey: 'tag3', active: true, color: '#FB7185', metric: 'signalsPerHour', amount: 89, yPos: 255 },
  { id: 'email', nameKey: 'name5', tagKey: 'tag4', active: true, color: '#FBBF24', metric: 'signalsPerHour', amount: 24, yPos: 325 }
];

export function useChannels() {
  const [connectors, setConnectors] = useState(INITIAL_CONNECTORS);
  const [triageRule, setTriageRule] = useState<string | null>(null);
  const [wechatVoiceText, setWechatVoiceText] = useState<string | null>(null);
  return { connectors, setConnectors, triageRule, setTriageRule, wechatVoiceText, setWechatVoiceText };
}
