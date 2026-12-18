import { Tooltip } from '@base-ui/react/tooltip';

export function TooltipButton({
  label,
  side = 'bottom',
  ...props
}: Tooltip.Trigger.Props & { label: string; side?: Tooltip.Positioner.Props['side'] }) {
  return (
    <Tooltip.Root disableHoverablePopup>
      <Tooltip.Trigger type="button" aria-label={label} {...props} />
      <Tooltip.Portal container={document.querySelector('.workspace-app')}>
        <Tooltip.Positioner className="base-positioner" side={side} sideOffset={8} collisionPadding={8}>
          <Tooltip.Popup className="base-tooltip base-popup" role="tooltip">
            {label}
          </Tooltip.Popup>
        </Tooltip.Positioner>
      </Tooltip.Portal>
    </Tooltip.Root>
  );
}
