import { useCallback, useRef, useState, type KeyboardEvent } from 'react';
import { PictureDialog } from './SessionImageDialog';

// Isolate Mermaid's IDs and marker references from the inline diagram.
function diagramImage(trigger: HTMLButtonElement) {
  const svg = trigger.querySelector('svg')!.cloneNode(true) as SVGSVGElement;
  const { width, height } = svg.viewBox.baseVal;
  svg.style.removeProperty('max-width');
  svg.setAttribute('width', String(width));
  svg.setAttribute('height', String(height));
  const xml = new XMLSerializer().serializeToString(svg);
  return { width, height, src: 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(xml) };
}

const initialZoom = 100;
const maxZoom = 800;

export function DiagramDialog({ trigger, closed }: { trigger: HTMLButtonElement; closed: () => void }) {
  const [image] = useState(() => diagramImage(trigger));
  const viewport = useRef<HTMLDivElement>(null);
  const [zoom, setZoom] = useState(initialZoom);

  // Size the SVG itself so it stays sharp and native scrolling follows its bounds.
  function scale(next: number, anchor?: { x: number; y: number }) {
    const el = viewport.current!;
    const img = el.querySelector('img')!;
    const rect = img.getBoundingClientRect();
    const x = anchor?.x ?? el.clientWidth / 2;
    const y = anchor?.y ?? el.clientHeight / 2;
    const bounds = el.getBoundingClientRect();
    const left = (x + bounds.left - rect.left) / rect.width;
    const top = (y + bounds.top - rect.top) / rect.height;
    const value = Math.max(25, Math.min(maxZoom, next));
    el.style.setProperty('--diagram-scale', String(value / 100));
    const resized = el.getBoundingClientRect();
    el.scrollTo(left * img.offsetWidth - x + resized.left - bounds.left,
      top * img.offsetHeight - y + resized.top - bounds.top);
    setZoom(Math.round(value));
  }

  function reset() {
    scale(initialZoom);
  }

  const attach = useCallback((el: HTMLDivElement) => {
    viewport.current = el;
    const points = new Map<number, PointerEvent>();
    function gesture() {
      const [a, b = a] = points.values();
      const rect = el.getBoundingClientRect();
      return { x: (a.clientX + b.clientX) / 2 - rect.left, y: (a.clientY + b.clientY) / 2 - rect.top,
        distance: Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY) };
    }
    function currentZoom() {
      return Number(el.style.getPropertyValue('--diagram-scale') || 1) * 100;
    }
    function wheel(e: WheelEvent) {
      if (!e.ctrlKey && !e.metaKey) return;
      e.preventDefault();
      const rect = el.getBoundingClientRect();
      scale(currentZoom() * Math.exp(-e.deltaY / 100), { x: e.clientX - rect.left, y: e.clientY - rect.top });
    }
    function down(e: PointerEvent) {
      if (e.button !== 0) return;
      el.setPointerCapture(e.pointerId);
      points.set(e.pointerId, e);
    }
    function move(e: PointerEvent) {
      if (!points.has(e.pointerId)) return;
      const from = gesture();
      points.set(e.pointerId, e);
      const to = gesture();
      if (from.distance) scale(currentZoom() * to.distance / from.distance, from);
      el.scrollBy(from.x - to.x, from.y - to.y);
    }
    function end(e: PointerEvent) { points.delete(e.pointerId); }
    el.addEventListener('wheel', wheel, { passive: false });
    el.addEventListener('pointerdown', down);
    el.addEventListener('pointermove', move);
    el.addEventListener('lostpointercapture', end);
    return () => {
      el.removeEventListener('wheel', wheel);
      el.removeEventListener('pointerdown', down);
      el.removeEventListener('pointermove', move);
      el.removeEventListener('lostpointercapture', end);
    };
  }, []);

  function keyDown(e: KeyboardEvent) {
    const el = viewport.current!;
    switch (e.key) {
      case '+': case '=': scale(zoom + 25); break;
      case '-': scale(zoom - 25); break;
      case '0': reset(); break;
      case 'ArrowLeft': el.scrollBy(-64, 0); break;
      case 'ArrowRight': el.scrollBy(64, 0); break;
      case 'ArrowUp': el.scrollBy(0, -64); break;
      case 'ArrowDown': el.scrollBy(0, 64); break;
      case 'PageUp': el.scrollBy(0, -el.clientHeight * .9); break;
      case 'PageDown': el.scrollBy(0, el.clientHeight * .9); break;
      default: return;
    }
    e.preventDefault();
    e.stopPropagation();
  }

  return <PictureDialog image={{ name: 'Mermaid', trigger }} closed={closed} ready
    zoom={zoom} max={maxZoom} scale={scale} reset={reset} onKeyDown={keyDown}>
    <div ref={attach} className="diagram-viewport" style={{
      '--picture-width': image.width + 'px',
      '--picture-ratio': image.width / image.height,
    } as React.CSSProperties}>
      <img src={image.src} alt="Mermaid" draggable={false} />
    </div>
  </PictureDialog>;
}
