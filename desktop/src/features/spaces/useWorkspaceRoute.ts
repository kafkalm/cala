import { useEffect, useState } from 'react';
import { nativeMobile } from '../../api/mobileHost';
import { scopedKey } from '../../api/mobileCache';
import type { MobileTab } from './MobileWorkspace';

type Route = {
  scope: string;
  topic: string;
  activeTask: string;
  mobileTab: MobileTab;
  mobileProject: string;
  lane: string;
};

export function useWorkspaceRoute(space: string) {
  const routeKey = scopedKey('route.' + space);
  const [route] = useState<Partial<Route>>(() =>
    nativeMobile?.scope ? JSON.parse(localStorage.getItem(routeKey) || '{}') : {},
  );
  const [scope, setScope] = useState(route.scope || 'ALL');
  const [mobileTab, setMobileTab] = useState<MobileTab>(route.mobileTab || 'attention');
  const [mobileProject, setMobileProject] = useState(route.mobileProject || '');
  const [activeTask, setActiveTask] = useState(route.activeTask || '');
  const [topic, setTopic] = useState(route.topic || ''),
    [lane, setLane] = useState(route.lane || 'HITL');
  useEffect(() => {
    if (nativeMobile?.scope)
      localStorage.setItem(
        routeKey,
        JSON.stringify({ mobileTab, mobileProject, scope, topic, activeTask, lane }),
      );
  }, [routeKey, mobileTab, mobileProject, scope, topic, activeTask, lane]);
  return {
    scope,
    setScope,
    topic,
    setTopic,
    activeTask,
    setActiveTask,
    mobileTab,
    setMobileTab,
    mobileProject,
    setMobileProject,
    lane,
    setLane,
  };
}
