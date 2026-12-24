import { modifiers } from '../../shared/shortcuts';

export const dictationKey = 'cala.voice.mode';
export const dictationMode = () => localStorage.getItem(dictationKey) || 'auto';

function finish(input: HTMLElement) {
  if (input.dataset.state === 'recording') input.querySelector<HTMLButtonElement>('[aria-pressed]')?.click();
  if (input.dataset.state === 'loading' || input.dataset.state === 'requesting') {
    input.querySelector<HTMLButtonElement>('button:not([aria-pressed])')?.click();
  }
}

export function dictate(event: KeyboardEvent) {
  const target = event.target instanceof Element ? event.target : null;
  if (target?.closest('.cm-editor,input,textarea,[contenteditable=true]') && !target.closest('.session-compose')) return;
  if (document.querySelector('.goto-desktop-panel,.base-popup[data-open]:not([role=tooltip]),.bot-voice')) return;
  const bot = document.querySelector('.bot-sheet:not([hidden])');
  const scope = bot && (bot.contains(target) || bot.getAttribute('data-mode') === 'full') ? bot : document;
  const inputs = Array.from(scope.querySelectorAll<HTMLElement>('.session-compose .voice-input'))
    .filter(input => input.getClientRects().length && !input.closest('[inert]'));
  const input = inputs.find(el => el.dataset.active === 'true')
    ?? inputs.find(el => el.closest('.session-compose')?.contains(target)) ?? inputs[0];
  if (!input) return;
  event.preventDefault();
  if (event.repeat) return;
  if (input.dataset.active === 'true') return finish(input);
  input.querySelector<HTMLButtonElement>('[aria-pressed]')?.click();
  const mode = dictationMode();
  if (mode === 'toggle') return;

  // Start immediately. Only the release decides whether to keep listening.
  function release(up: KeyboardEvent | FocusEvent) {
    if (up instanceof KeyboardEvent && up.code !== event.code && !modifiers(event).split('+').includes(up.key)) return;
    window.removeEventListener('keyup', release, true);
    window.removeEventListener('blur', release);
    if (up.type === 'blur' || mode === 'hold' || up.timeStamp - event.timeStamp >= 300) finish(input!);
  }
  window.addEventListener('keyup', release, true);
  window.addEventListener('blur', release);
}
