import { uiText } from '../../i18n';
import React, { useEffect, useRef, useState } from 'react';
import { selectedSpeech, speechInstalled, speechWorker, whisperLanguage } from './speechResources';
import { Mic, Square, LoaderCircle, X } from 'lucide-react';
declare global {
  interface Window {
    CalaSpeechWorker: string;
  }
}
export type VoiceState = 'idle' | 'loading' | 'requesting' | 'recording' | 'transcribing';
declare global {
  interface Window {
    calaMicrophoneReady?: () => Promise<boolean>;
  }
}
export function VoiceInput({
  onText,
  onState,
  onUnavailable,
  onCancel,
  disabled,
  onSetup,
  deviceId,
  onRecording,
  test = false,
  onLevel,
  compact = false,
  handsFree = false,
}: {
  onState?: (state: VoiceState, error: string) => void;
  onUnavailable?: () => void;
  onCancel?: () => void;
  handsFree?: boolean;
  onText: (text: string) => void;
  disabled?: boolean;
  onSetup: () => void;
  deviceId?: string;
  onRecording?: (blob: Blob) => void;
  test?: boolean;
  compact?: boolean;
  onLevel?: (level: number) => void;
}) {
  const [state, setState] = useState<VoiceState>('idle'),
    [error, setError] = useState('');
  const report = useRef(onState);
  report.current = onState;
  useEffect(() => {
    report.current?.(state, error);
  }, [state, error]);
  const waveform = useRef<HTMLSpanElement>(null);
  const generation = useRef(0),
    meter = useRef<AudioContext | undefined>(undefined),
    frame = useRef(0);
  const activeModel = useRef('');
  const worker = useRef<Worker | undefined>(undefined),
    recorder = useRef<MediaRecorder | undefined>(undefined),
    stream = useRef<MediaStream | undefined>(undefined),
    alive = useRef(true),
    timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined),
    text = useRef(onText);
  text.current = onText;
  function release() {
    cancelAnimationFrame(frame.current);
    void meter.current?.close();
    meter.current = undefined;
    onLevel?.(0);
    clearTimeout(timer.current);
    stream.current?.getTracks().forEach((t) => t.stop());
    stream.current = undefined;
  }
  function cancel() {
    generation.current++;
    if (recorder.current) {
      recorder.current.onstop = null;
      if (recorder.current.state !== 'inactive') recorder.current.stop();
    }
    release();
    worker.current?.terminate();
    worker.current = undefined;
    setState('idle');
    onCancel?.();
  }
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
      generation.current++;
      if (recorder.current) recorder.current.onstop = null;
      release();
      worker.current?.terminate();
      worker.current = undefined;
      setState('idle');
    };
  }, []);
  useEffect(() => {
    if (!handsFree) return;
    const attempt = generation.current;
    void (async () => {
      try {
        const permission = await navigator.permissions.query({ name: 'microphone' as PermissionName });
        const ready =
          permission.state === 'granted' &&
          (!window.calaMicrophoneReady || (await window.calaMicrophoneReady())) &&
          (await speechInstalled());
        if (!alive.current || generation.current !== attempt) return;
        if (ready && document.hasFocus()) void start();
        else onUnavailable?.();
      } catch {
        if (alive.current && generation.current === attempt) onUnavailable?.();
      }
    })();
    window.addEventListener('blur', cancel);
    return () => window.removeEventListener('blur', cancel);
  }, [handsFree]);
  async function record() {
    const attempt = generation.current;
    setState('requesting');
    try {
      const audio = await navigator.mediaDevices.getUserMedia({
        audio: deviceId ? { deviceId: { exact: deviceId } } : true,
      });
      if (!alive.current || attempt !== generation.current) {
        audio.getTracks().forEach((t) => t.stop());
        return;
      }
      stream.current = audio;
      if (onLevel || compact) {
        const ctx = new AudioContext();
        meter.current = ctx;
        const analyser = ctx.createAnalyser();
        analyser.fftSize = 256;
        ctx.createMediaStreamSource(audio).connect(analyser);
        const values = new Uint8Array(256);
        const began = performance.now();
        let heard = 0;
        const tick = () => {
          analyser.getByteTimeDomainData(values);
          const level = Math.min(1, Math.sqrt(values.reduce((sum, v) => sum + (v - 128) ** 2, 0) / 256) / 35);
          if (handsFree) {
            const now = performance.now();
            if (level > 0.08) heard = now;
            if (!heard && now - began > 6000) {
              cancel();
              return;
            }
            if (heard && now - heard > 750 && recorder.current?.state === 'recording') {
              recorder.current.stop();
              return;
            }
          }
          onLevel?.(level);
          waveform.current?.style.setProperty('--voice-level', String(level));
          frame.current = requestAnimationFrame(tick);
        };
        tick();
      }
      const r = new MediaRecorder(audio);
      recorder.current = r;
      const chunks: Blob[] = [];
      r.ondataavailable = (e) => {
        if (e.data.size) chunks.push(e.data);
      };
      r.onstop = async () => {
        release();
        setState('transcribing');
        const context = new AudioContext();
        try {
          const blob = new Blob(chunks, { type: r.mimeType });
          onRecording?.(blob);
          const decoded = await context.decodeAudioData(await blob.arrayBuffer());
          const offline = new OfflineAudioContext(1, Math.ceil(decoded.duration * 16000), 16000);
          const source = offline.createBufferSource();
          source.buffer = decoded;
          source.connect(offline.destination);
          source.start();
          const pcm = (await offline.startRendering()).getChannelData(0);
          if (!alive.current || attempt !== generation.current) return;
          const model = activeModel.current;
          if (model.startsWith('apple:')) {
            const samples = Int16Array.from(pcm, n => Math.round(Math.max(-1, Math.min(1, n)) * 32767));
            const result = await window.calaAppleSpeech!.transcribe(model.slice(6), samples);
            if (alive.current && attempt === generation.current) complete(result);
          } else {
            worker.current?.postMessage({ kind: 'transcribe', model, language: whisperLanguage(), audio: pcm }, [pcm.buffer]);
          }
        } catch (e) {
          if (alive.current && attempt === generation.current) {
            setError(
              e instanceof DOMException && e.name === 'NotAllowedError'
                ? uiText('allowMicrophoneAccessInSystemOrBrowser')
                : String(e),
            );
            setState('idle');
          }
        } finally {
          void context.close();
        }
      };
      r.start();
      setState('recording');
      timer.current = setTimeout(() => {
        if (r.state === 'recording') r.stop();
      }, 120000);
    } catch (e) {
      if (alive.current && attempt === generation.current) {
        release();
        setError(
          e instanceof DOMException && e.name === 'NotAllowedError'
            ? uiText('allowMicrophoneAccessInSystemOrBrowser')
            : String(e),
        );
        setState('idle');
      }
    }
  }
  function complete(result: string) {
    if (result.trim()) text.current(result.trim());
    else if (handsFree) onCancel?.();
    setState('idle');
  }
  async function start() {
    setError('');
    const attempt = ++generation.current;
    setState('loading');
    try {
      const model = await selectedSpeech();
      const installed = await speechInstalled(model);
      if (!alive.current || attempt !== generation.current) return;
      if (!installed) {
        setState('idle');
        onSetup();
        return;
      }
      if (activeModel.current !== model) {
        worker.current?.terminate();
        worker.current = undefined;
        activeModel.current = model;
      }
      if (worker.current || model.startsWith('apple:')) {
        void record();
        return;
      }
      const w = speechWorker();
      worker.current = w;
      w.onmessage = ({ data }) => {
        if (!alive.current || worker.current !== w) return;
        if (data.kind === 'ready') void record();
        if (data.kind === 'result') complete(data.text);
        if (data.kind === 'error') {
          setError(
            data.message === 'speechMissing' ||
              data.message === 'speechUnavailable' ||
              data.message === 'downloadFailedStatus'
              ? uiText(data.message, { status: data.status })
              : data.message,
          );
          setState('idle');
          w.terminate();
          worker.current = undefined;
        }
      };
      w.onerror = (e) => {
        setError(e.message);
        setState('idle');
        w.terminate();
        worker.current = undefined;
      };
      w.postMessage({ kind: 'load', model });
    } catch (e) {
      setError(
        e instanceof DOMException && e.name === 'NotAllowedError'
          ? uiText('allowMicrophoneAccessInSystemOrBrowser')
          : String(e),
      );
      setState('idle');
    }
  }
  const label =
    state === 'recording'
      ? uiText('stopRecording')
      : state === 'requesting'
        ? uiText('allowMicrophone')
        : state === 'loading'
          ? uiText('preparingSpeechModel')
          : state === 'transcribing'
            ? uiText('transcribing')
            : test
              ? uiText('test')
              : uiText('voiceInput');
  return (
    <span className="voice-input" data-state={state} data-active={state !== 'idle'} data-compact={compact}>
      <span
        ref={waveform}
        className="voice-waveform"
        hidden={!compact || state !== 'recording'}
        aria-hidden="true"
      >
        {[0.4, 0.7, 1, 0.6, 0.9].map((height, i) => (
          <i key={i} style={{ '--bar': height } as React.CSSProperties} />
        ))}
      </span>
      <button
        type="button"
        className={test ? 'voice-test-button' : 'chat-stop'}
        aria-label={label}
        title={label}
        aria-pressed={state === 'recording'}
        disabled={disabled || state === 'loading' || state === 'requesting' || state === 'transcribing'}
        onClick={() => (state === 'recording' ? recorder.current?.stop() : start())}
      >
        {test ? (
          <span>
            {state === 'recording' ? (
              uiText('stop')
            ) : state === 'idle' ? (
              uiText('test')
            ) : (
              <LoaderCircle size={16} className="spin" />
            )}
          </span>
        ) : state === 'recording' ? (
          <Square size={17} />
        ) : state === 'idle' ? (
          <Mic size={18} />
        ) : (
          <LoaderCircle size={18} className="spin" />
        )}
      </button>
      {state !== 'idle' && (
        <>
          <small className="voice-status" role="status" aria-label={label}>
            {label}
          </small>
          <button type="button" className="chat-stop" aria-label={uiText('cancelRecording')} onClick={cancel}>
            <X size={14} />
          </button>
        </>
      )}
      {error && <small role="alert">{error}</small>}
    </span>
  );
}
