import { useState } from 'react';

type Selection = { scope?: string; topic?: string; activeTask?: string };
export function useWorkspaceRoute(initial: Selection = {}) {
  const [scope, setScope] = useState(initial.scope || 'ALL');
  const [topic, setTopic] = useState(initial.topic || '');
  const [activeTask, setActiveTask] = useState(initial.activeTask || '');
  return { scope, setScope, topic, setTopic, activeTask, setActiveTask };
}
