import { useEffect, useEffectEvent, type Ref } from 'react';
import { PanelsTopLeft, Terminal } from 'lucide-react';
import { uiText } from '../../i18n';
import { TooltipButton } from '../../ui/TooltipButton';

export function TerminalToggle({
  enabled,
  pressed,
  toggle,
  global,
  ref,
}: {
  enabled: boolean;
  pressed: boolean;
  toggle: () => void;
  global?: boolean;
  ref?: Ref<HTMLButtonElement>;
}) {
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
  const label = global ? uiText('toolsWorkspace') : uiText('terminal');
  const hint = label + (enabled ? ' (Ctrl+`)' : '');
  const trigger = (
    <button
      ref={ref}
      type="button"
      className={global ? 'global-tools-trigger' : 'session-back terminal-toggle'}
      title={global ? undefined : hint}
      aria-label={label}
      aria-keyshortcuts={enabled ? 'Control+`' : undefined}
      aria-pressed={pressed}
      onClick={toggle}
    >
      {global ? <PanelsTopLeft size={19} strokeWidth={1.75} aria-hidden="true" /> : <Terminal size={16} />}
    </button>
  );
  return global ? <TooltipButton label={hint} render={trigger} /> : trigger;
}
