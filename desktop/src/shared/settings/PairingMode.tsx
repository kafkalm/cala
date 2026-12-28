import { Popover } from '@base-ui/react/popover';
import { Check, Info } from 'lucide-react';
import { useId } from 'react';
import { uiText as t } from '../../i18n';
import { useSelectionMotion } from '../../ui/useSelectionMotion';
import { DeviceGlyph, FiberDots } from './DeviceIsland';

function ControlFlow({ mesh }: { mesh: boolean }) {
  const arrow = useId();
  // The phone sends to both computers. Only computers can receive commands.
  function send(path: string, target: number, delay: number) {
    const animationDelay = `${delay}s`;
    return (
      <g>
        <path d={path} markerEnd={`url(#${arrow})`} className="pair-link" />
        <g className="route-pulse pair-signal" style={{ offsetPath: `path("${path}")`, animationDelay }}>
          <g transform="scale(1.35)">
            <FiberDots />
          </g>
        </g>
        <circle
          className="pair-arrival"
          cx={target}
          cy="62"
          r="30"
          fill={`url(#${arrow}-glow)`}
          style={{ animationDelay }}
        />
      </g>
    );
  }
  return (
    <svg className="pair-flow" aria-hidden="true" viewBox={mesh ? '0 0 260 86' : '0 37 260 49'}>
      <defs>
        <radialGradient id={`${arrow}-glow`}>
          <stop offset=".5" stopColor="currentColor" />
          <stop offset="1" stopColor="currentColor" stopOpacity="0" />
        </radialGradient>
        <marker
          id={arrow}
          markerWidth="8"
          markerHeight="10"
          refX="6"
          refY="5"
          orient="auto"
          markerUnits="userSpaceOnUse"
        >
          <path
            d="M2 1.5 6 5 2 8.5"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.7"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        </marker>
      </defs>
      {mesh ? (
        <>
          {send('M110 20 Q77 20 51 38', 40, 0)}
          {send('M150 20 Q183 20 209 38', 220, 0)}
          {send('M76 56 H184', 220, 1.2)}
          {send('M184 68 H76', 40, 2.4)}
        </>
      ) : (
        send('M76 62 H184', 220, 0)
      )}
      <g transform="translate(0 28) scale(.5)">
        <DeviceGlyph kind="laptop" />
      </g>
      <g transform="translate(178 28) scale(.5)">
        <DeviceGlyph kind="desktop" />
      </g>
      <g transform={mesh ? 'translate(98 -3) scale(.4)' : 'translate(-2 50) scale(.32)'}>
        <DeviceGlyph kind="phone" />
      </g>
    </svg>
  );
}

export function DeviceHelp({ label, anchor, children }: {
  label: string;
  anchor?: React.RefObject<HTMLElement | null>;
  children: React.ReactNode;
}) {
  return (
    <Popover.Root>
      <Popover.Trigger type="button" className="mesh-info" aria-label={label}>
        <Info size={16} aria-hidden="true" />
      </Popover.Trigger>
      <Popover.Portal container={document.querySelector('.workspace-app,.mobile-intro')}>
        <Popover.Positioner className="base-positioner" anchor={anchor}
          side={anchor ? 'bottom' : 'top'} align={anchor ? 'start' : 'center'} sideOffset={6} collisionPadding={12}>
          <Popover.Popup className="base-popup mesh-help" aria-label={label}>
            {children}
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}

export function MeshInfo() {
  return (
    <DeviceHelp label={t('aboutMesh')}>
      <strong>{t('calaMesh')}</strong>
      <ControlFlow mesh />
      <p>{t('meshDescription')}</p>
      <strong>{t('oneWayControl')}</strong>
      <ControlFlow mesh={false} />
      <p>{t('oneWayDescription')}</p>
    </DeviceHelp>
  );
}

export function PairingMode({
  mesh,
  busy,
  change,
}: {
  mesh: boolean;
  busy: boolean;
  change: (mesh: boolean) => void;
}) {
  const ref = useSelectionMotion<HTMLDivElement>(String(mesh), '[data-selected=true]');
  return (
    <div ref={ref} className="pair-modes" role="group" aria-label={t('pairDevice')}>
      {[true, false].map((personal) => (
        <div key={String(personal)} className="pair-mode" data-selected={personal === mesh}>
          <button
            type="button"
            aria-pressed={personal === mesh}
            disabled={busy}
            onClick={() => {
              if (mesh !== personal) change(personal);
            }}
          >
            <Check size={15} aria-hidden="true" />
            {t(personal ? 'calaMesh' : 'oneWayControl')}
          </button>
          {personal && <MeshInfo />}
        </div>
      ))}
    </div>
  );
}
