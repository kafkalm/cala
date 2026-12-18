import { ChevronRight } from 'lucide-react';
import { uiText } from '../../i18n';
import { useRef, useState } from 'react';
import { TokenFilters, filterTrigger, type PickerProps, type FilterProps } from '../../shared/monitor/TokenFilters';
import { UsageReport, type StatisticsProps } from '../../shared/monitor/UsageReport';

import { Modal } from '../../ui/Modal';

function Breakdown({ children }: React.PropsWithChildren) {
  return (
    <details>
      <summary>
        {uiText('tokenBreakdown')}
        <ChevronRight size={16} />
      </summary>
      {children}
    </details>
  );
}
function Picker(props: PickerProps) {
  const { label, children } = props;
  const [open, setOpen] = useState(false);
  const trigger = useRef<HTMLButtonElement>(null);
  const close = () => setOpen(false);
  return (
    <>
      <button
        {...filterTrigger(props)}
        ref={trigger}
        aria-haspopup="dialog"
        aria-expanded={open}
        onClick={() => setOpen(true)}
      />
      {open && (
        <Modal className="token-picker token-sheet" aria-label={label} finalFocus={trigger} onClose={close}>
          {children(close)}
        </Modal>
      )}
    </>
  );
}
function Filters(props: FilterProps) {
  return <TokenFilters {...props} picker={Picker} monthsShown={1} shortenCurrentYear />;
}
export function TokenStatistics(props: StatisticsProps) {
  return (
    <UsageReport
      {...props}
      filters={Filters}
      breakdown={Breakdown}
      monthLabel={(date) => String(date.getMonth() + 1)}
      weekday="narrow"
      tableDate={{ day: 'numeric', month: 'short' }}
    />
  );
}
