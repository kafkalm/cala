import { useLayoutEffect, useRef, useState } from 'react';

// Reserve one row per nonempty group on short screens. Prefer three activity
// rows for every two schedules, then give spare height to whichever can use it.
export function fitRows(height: number, jobs: number, plans: number, jobHeight: number, planHeight: number) {
  let activity = jobs ? 1 : 0;
  let schedules = plans ? 1 : 0;
  let free = height - activity * jobHeight - schedules * planHeight;
  while (true) {
    const addJob = activity < jobs && jobHeight > 0 && jobHeight <= free;
    const addPlan = schedules < plans && planHeight > 0 && planHeight <= free;
    if (addJob && (!addPlan || activity * 2 <= schedules * 3)) {
      activity++;
      free -= jobHeight;
    } else if (addPlan) {
      schedules++;
      free -= planHeight;
    } else {
      return { activity, schedules };
    }
  }
}

export function useOverviewRows(jobs: number, plans: number, shortcuts: boolean) {
  const overview = useRef<HTMLDivElement>(null);
  const [rows, setRows] = useState({ activity: 1, schedules: 1 });
  useLayoutEffect(() => {
    const panel = overview.current!;
    const activity = panel.querySelector('.bot-activity-rows')!;
    const schedules = panel.querySelector('.bot-plan-rows')!;
    const height = (el: Element | null) => el?.getBoundingClientRect().height ?? 0;
    function measure() {
      // The gap below the last section plus the rows already rendered excludes
      // all headings, spacing, file previews and optional first-use actions.
      const gap = panel.getBoundingClientRect().bottom - panel.lastElementChild!.getBoundingClientRect().bottom;
      const next = fitRows(
        gap + height(activity) + height(schedules),
        jobs,
        plans,
        height(activity.firstElementChild),
        height(schedules.firstElementChild),
      );
      setRows((old) => (old.activity === next.activity && old.schedules === next.schedules ? old : next));
    }
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(panel);
    for (const section of panel.children) observer.observe(section);
    return () => observer.disconnect();
  }, [jobs, plans, shortcuts]);
  return { overview, ...rows };
}
