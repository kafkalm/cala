import { useEffect, useEffectEvent, type Ref } from 'react';
import { PanelsTopLeft } from 'lucide-react';
import { uiText } from '../../i18n';
import { TooltipButton } from '../../ui/TooltipButton';

export function useTerminalShortcut(enabled: boolean, toggle: () => void) {
  const onShortcut = useEffectEvent(toggle);
  useEffect(() => {
    if (!enabled) return;
    function shortcut(event: KeyboardEvent) {
      if (
        event.code !== 'Backquote' ||
        !event.ctrlKey ||
        event.altKey ||
        event.metaKey ||
        event.isComposing ||
        document.querySelector('.base-dialog,[aria-modal=true]')
      )
        return;
      event.preventDefault();
      event.stopPropagation();
      if (!event.repeat) onShortcut();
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
  toggle: () => void;
  ref?: Ref<HTMLButtonElement>;
}) {
  useTerminalShortcut(enabled, toggle);
  const label = uiText('toolsWorkspace');
  const hint = label + (enabled ? ' (Ctrl+`)' : '');
  const trigger = (
    <button
      ref={ref}
      type="button"
      className="global-tools-trigger"
      aria-label={label}
      aria-keyshortcuts={enabled ? 'Control+`' : undefined}
      aria-pressed={pressed}
      onClick={toggle}
    >
      <PanelsTopLeft size={19} strokeWidth={1.75} aria-hidden="true" />
    </button>
  );
  return <TooltipButton label={hint} render={trigger} />;
}
