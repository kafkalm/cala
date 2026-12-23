import { shortcutLabel, useShortcuts } from '../../shared/shortcuts';
import { useLayoutEffect, useRef } from 'react';
import { uiText } from '../../i18n';
import { defaultSpaceIcon } from '../../api/workspace';
import { ChoicePicker } from '../../ui/ChoicePicker';
import { highlighted, useGoTo, type GoToProps } from '../../shared/navigation/useGoTo';

import { Popover } from '@base-ui/react/popover';
import { Search, Folder, Diamond, ArrowUpRight, Plus, Settings2, CornerDownLeft, LoaderCircle } from 'lucide-react';

type Props = GoToProps & {
  expanded: boolean;
  initialProject: string;
  onExpand: () => void;
  start: (query: string, project: string) => Promise<void>;
};
export function GoTo(props: Props) {
  const { space, expanded, onExpand, start, initialProject } = props;
  const { search } = useShortcuts();
  const anchor = useRef<HTMLLabelElement>(null);
  const {
    query,
    term,
    command,
    quick,
    quickLabel,
    quickDetail,
    busy,
    kind,
    chooseKind,
    names,
    project,
    inputProps,
    inputRef,
    projectPicker,
    projectControl,
    renderResults,
    starting,
    dismiss,
    openForm,
    openSettings,
  } = useGoTo(props, { expanded, onExpand, start, initialProject, rowHeight: 54 });
  useLayoutEffect(() => {
    if (expanded) inputRef.current?.focus({ preventScroll: true });
  }, [expanded]);
  const label = uiText('goToOrStartWork');
  const input = (
    <input
      {...inputProps}
      aria-label={label}
      placeholder={label}
      onKeyDown={(e) => {
        if (e.key === 'Escape' && expanded && !e.nativeEvent.isComposing && e.nativeEvent.keyCode !== 229) {
          e.preventDefault();
          e.stopPropagation();
          dismiss();
          return;
        }
        inputProps.onKeyDown(e);
      }}
    />
  );
  const quickAction = (
    <>
      {busy ? <LoaderCircle className="status-spin" size={17} /> : <Plus size={17} />}
      <span className="goto-action-copy">
        <strong>{quickLabel}</strong>
        {quickDetail && <small title={quickDetail}>{quickDetail}</small>}
      </span>
      <CornerDownLeft size={15} className="goto-enter" />
    </>
  );
  const panel = expanded && (
    <div className="goto-body">
      <div className="goto-scope">
        <span>
          <span aria-hidden="true" className="space-icon">
            {space.icon || defaultSpaceIcon}
          </span>
          <span>{space.name}</span>
        </span>
        <i aria-hidden="true">/</i>
        <div ref={projectControl} className="goto-project-control">
          <ChoicePicker {...projectPicker} finalFocus={inputRef} />
        </div>
      </div>
      {!command && !quick && (
        <div className="goto-filters" aria-label={uiText('type')}>
          {Object.entries(names).map(([value, label]) => (
            <button key={value} aria-pressed={kind === value} onClick={() => chooseKind(value)}>
              {label}
            </button>
          ))}
        </div>
      )}

      {renderResults(
        term ? '' : command ? uiText('actions') : uiText('recent'),
        (item) => {
          const Icon = item.kind === 'project' ? Folder : item.kind === 'topic' ? Diamond : ArrowUpRight;
          return (
            <>
              <Icon size={18} />
              <span className="goto-copy">
                <strong title={item.title}>{highlighted(item.title, term)}</strong>

                {item.snippet ? (
                  <small>{highlighted(item.snippet, term)}</small>
                ) : (
                  item.kind !== 'project' && item.projectId !== project && <small>{item.context}</small>
                )}
              </span>
              <small className="goto-type">
                {item.kind === 'project'
                  ? uiText('project')
                  : item.kind === 'task'
                    ? uiText('taskLabel')
                    : uiText('topicLabel')}
              </small>
            </>
          );
        },
        quickAction,
      )}
      {!command && (
        <footer className="goto-footer">
          <button disabled={busy} onMouseDown={(e) => e.preventDefault()} onClick={() => openForm(query)}>
            {uiText('createOptions')}
          </button>
          <button disabled={busy} onClick={openSettings} aria-label={uiText('settings')} title={uiText('settings')}>
            <Settings2 size={16} />
          </button>
        </footer>
      )}
    </div>
  );
  return (
    <Popover.Root
      open={expanded}
      onOpenChange={(value, details) => {
        if (value) return;
        const target = details.event instanceof FocusEvent ? details.event.relatedTarget : details.event.target;
        if (starting.current || (target instanceof Node && anchor.current?.contains(target))) {
          details.cancel();
          return;
        }
        dismiss();
      }}
    >
      <label ref={anchor} className="command-trigger goto-command">
        <Search size={15} aria-hidden="true" />
        {input}
        {search && <kbd aria-hidden="true">{shortcutLabel(search)}</kbd>}
      </label>
      {expanded && (
        <Popover.Portal container={anchor.current?.closest<HTMLElement>('.workspace-app')}>
          <Popover.Positioner
            anchor={anchor}
            side="bottom"
            align="start"
            sideOffset={4}
            className="goto-positioner"
          >
            <Popover.Popup
              className="goto-desktop-panel"
              aria-label={uiText('workspaceCommands')}
              initialFocus={false}
              finalFocus={false}
            >
              {panel}
            </Popover.Popup>
          </Popover.Positioner>
        </Popover.Portal>
      )}
    </Popover.Root>
  );
}
