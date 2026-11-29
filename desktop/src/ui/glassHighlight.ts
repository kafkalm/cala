import type { PointerEvent } from 'react';

export function moveGlassHighlight(event: PointerEvent<HTMLElement>) {
  if (event.pointerType !== 'mouse' || !(event.target instanceof Element) || !event.target.closest('.liquid-pane')) return;
  const pane = event.currentTarget;
  const bounds = pane.getBoundingClientRect();
  pane.style.setProperty('--light-x', `${event.clientX - bounds.left}px`);
  pane.style.setProperty('--light-y', `${event.clientY - bounds.top}px`);
}
