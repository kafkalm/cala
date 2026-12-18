import { useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { MicOff, X } from 'lucide-react';
import { uiText as t } from '../../i18n';
import { VoiceInput, type VoiceState } from '../../shared/session/VoiceInput';
import {dictation} from './ShortcutSetting';

declare global {
  interface Window {
    calaBotShortcut?: (start: () => void) => () => void;
    calaBotShortcutAvailable?: () => Promise<boolean>;
  }
}

export function BotVoice({
  request,
  open,
  send,
  setup,
  report,
}: {
  request: number;
  open: () => void;
  send: (text: string) => void;
  setup: () => void;
  report: (error: string) => void;
}) {
  const last = useRef(request);
  const [armed, arm] = useState(false);
  const [unavailable, setUnavailable] = useState(false);
  const [state, display] = useState<VoiceState>('idle');
  const recording = state === 'recording' && armed;
  useEffect(() => {
    if (!unavailable) return;
    const clear = () => setUnavailable(false);
    window.addEventListener('input', clear, { once: true });
    return () => window.removeEventListener('input', clear);
  }, [unavailable]);
  useEffect(() => {
    if (request === last.current) return;
    last.current = request;
    if (armed) {
      arm(false);
      return;
    }
    if (!dictation.current) {
      open();
      return;
    }
    if (document.querySelector('.voice-input[data-active=true]')) {
      document.querySelector<HTMLButtonElement>('.voice-input[data-active=true] button')?.focus();
      return;
    }
    setUnavailable(false);
    display('idle');
    arm(true);
  }, [request]);
  useEffect(() => {
    if (!armed) return;
    function cancel(event: KeyboardEvent) {
      if (event.key === 'Escape') {
        event.preventDefault();
        event.stopPropagation();
        arm(false);
      }
    }
    window.addEventListener('keydown', cancel, true);
    return () => window.removeEventListener('keydown', cancel, true);
  }, [armed]);
  const slot = document.querySelector('.bot-voice-slot');
  const fallback = () => {
    arm(false);
    open();
    setUnavailable(true);
  };
  return (
    <>
      {armed && (
        <>
          <div className="bot-voice" hidden>
            <VoiceInput
              handsFree
              compact
              deviceId={localStorage.getItem('cala.voice.microphone') || ''}
              onUnavailable={fallback}
              onSetup={fallback}
              onCancel={() => arm(false)}
              onState={(value, error) => {
                display(value);
                if (error) {
                  fallback();
                  report(error);
                } else if (value === 'transcribing') open();
              }}
              onText={(text) => {
                arm(false);
                if (document.hasFocus()) {
                  open();
                  send(text);
                }
              }}
            />
          </div>
          {recording && createPortal(<div className="bot-glow" aria-hidden="true" />, document.body)}
          {slot &&
            createPortal(
              <button
                className="bot-voice"
                data-recording={recording}
                aria-label={t('cancelRecording')}
                title={t('cancelRecording')}
                onClick={() => arm(false)}
              >
                {recording ? (
                  <span role="status" aria-label={t('botListening')}>
                    {[8, 14, 10, 18, 13, 9].map((h, i) => (
                      <i key={i} style={{ height: h, animationDelay: -0.13 * i + 's' }} />
                    ))}
                  </span>
                ) : null}
                <X size={15} />
              </button>,
              slot,
            )}
        </>
      )}
      {unavailable && (
        <button
          type="button"
          className="bot-unavailable"
          onClick={() => {
            setUnavailable(false);
            setup();
          }}
        >
          <MicOff size={15} />
          {t('botVoiceSetup')}
        </button>
      )}
      {armed && state === 'transcribing' && <span role="status">{t('transcribing')}</span>}
    </>
  );
}
