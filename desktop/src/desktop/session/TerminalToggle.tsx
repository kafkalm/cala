import { toolActions, type ToolAction, matches, shortcutLabel, useShortcuts } from '../../shared/shortcuts';
import { useEffect, useEffectEvent, type Ref } from 'react';
import { PanelsTopLeft } from 'lucide-react';
import { uiText } from '../../i18n';
import { TooltipButton } from '../../ui/TooltipButton';

export function useToolShortcuts(enabled: boolean, toggle: (action: ToolAction) => void) {
  const onShortcut = useEffectEvent(toggle);
  useEffect(() => {
    if (!enabled) return;
    function shortcut(event: KeyboardEvent) {
      const action = toolActions.find(key => matches(key, event));
      if (
        (event.target instanceof Element && event.target.matches('#shortcut-search:read-only')) ||
        !action ||
        event.isComposing ||
        document.querySelector('.base-dialog,[aria-modal=true]')
      )
        return;
      event.preventDefault();
      event.stopPropagation();
      if (!event.repeat) onShortcut(action);
    }
    window.addEventListener('keydown', shortcut, true);
    return () => window.removeEventListener('keydown', shortcut, true);
  }, [enabled]);
}

export function TerminalToggle({
  enabled,
  pressed,
  toggle,
  ref,
}: {
  enabled: boolean;
  pressed: boolean;
  toggle: (action: ToolAction) => void;
  ref?: Ref<HTMLButtonElement>;
}) {
  useToolShortcuts(enabled, toggle);
  const label = uiText('toolsWorkspace');
  const { tools } = useShortcuts();
  const hint = label + (enabled && tools ? ' (' + shortcutLabel(tools) + ')' : '');
  const trigger = (
    <button
      ref={ref}
      type="button"
      className="global-tools-trigger"
      aria-label={label}
      aria-keyshortcuts={enabled && tools ? tools : undefined}
      aria-pressed={pressed}
      onClick={() => toggle('tools')}
    >
      <PanelsTopLeft size={19} strokeWidth={1.75} aria-hidden="true" />
    </button>
  );
  return <TooltipButton label={hint} render={trigger} />;
}
