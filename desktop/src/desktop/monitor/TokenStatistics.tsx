import { useRef, useState } from 'react';
import { TokenFilters, filterTrigger, type PickerProps, type FilterProps } from '../../shared/monitor/TokenFilters';
import { UsageReport, type StatisticsProps } from '../../shared/monitor/UsageReport';

import { Popover } from '@base-ui/react/popover';

function Picker(props: PickerProps) {
  const { label, children } = props;
  const [open, setOpen] = useState(false);
  const popup = useRef<HTMLDivElement>(null);
  const close = () => setOpen(false);
  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger {...filterTrigger(props)} />
      <Popover.Portal container={document.querySelector('.workspace-app')}>
        <Popover.Positioner className="base-positioner" align="start" sideOffset={8} collisionPadding={12}>
          <Popover.Popup
            ref={popup}
            className="base-popup token-picker"
            aria-label={label}
            initialFocus={() => popup.current?.querySelector('input') || true}
          >
            {children(close)}
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}

function Filters(props: FilterProps) {
  return <TokenFilters {...props} picker={Picker} monthsShown={2} />;
}
export function TokenStatistics(props: StatisticsProps) {
  return (
    <UsageReport
      {...props}
      filters={Filters}
      monthLabel={(date, locale) => date.toLocaleDateString(locale, { month: 'short' })}
      weekday="short"
      tableDate={{ year: 'numeric', month: 'long', day: 'numeric' }}
    />
  );
}
