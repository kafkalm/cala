import { useLayoutEffect, useRef } from 'react';
import { ChevronRight, Smartphone } from 'lucide-react';
import { uiText } from '../../../i18n';
import { displayPaused } from '../../../shared/spaces/workspacePolling';
import { createRenderer } from './render';

export function PairingWave({ code }: { code: string }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useLayoutEffect(() => {
    const paint = createRenderer(canvas.current!, code);
    const reduced = matchMedia('(prefers-reduced-motion: reduce)');
    let frame = 0,
      last = 0,
      elapsed = 0;
    function tick(now: number) {
      if (now - last >= 1000 / 30 - 1) {
        elapsed += Math.min(now - last, 100) / 1000;
        last = now;
        paint(elapsed);
      }
      frame = requestAnimationFrame(tick);
    }
    function sync() {
      cancelAnimationFrame(frame);
      if (displayPaused()) return;
      paint(elapsed);
      last = performance.now();
      if (!reduced.matches) frame = requestAnimationFrame(tick);
    }
    sync();
    reduced.addEventListener('change', sync);
    document.addEventListener('visibilitychange', sync);
    return () => {
      cancelAnimationFrame(frame);
      reduced.removeEventListener('change', sync);
      document.removeEventListener('visibilitychange', sync);
    };
  }, [code]);
  return (
    <>
      <canvas ref={canvas} className="pairing-wave" width={768} height={768} aria-hidden="true" />
      <div className="pairing-scan-hint">
        <span>
          <Smartphone size={16} aria-hidden="true" />
          {uiText('pairingScanHint')}
        </span>
        <span>
          <ChevronRight size={14} aria-hidden="true" />
          {uiText('connectComputer')}
        </span>
        <span>
          <ChevronRight size={14} aria-hidden="true" />
          {uiText('scanToPair')}
        </span>
      </div>
    </>
  );
}
