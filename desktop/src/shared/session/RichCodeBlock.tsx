import { Maximize2 } from 'lucide-react';
import { currentLocale, uiText } from '../../i18n';
import { useEffect, useId, useRef, useState } from 'react';
import DOMPurify from 'dompurify';
import { DiagramDialog } from './DiagramDialog';
import { highlightCode } from './codeHighlight';
import type { ContentProps } from './SessionContent';
import { Markdown } from './SessionContent';
let runtime: Promise<typeof import('./mermaidRuntime')> | undefined;

async function loadMermaid() {
  const data = document.getElementById('cala-mermaid')!;
  const raw = atob(data.textContent!);
  const bytes = new Uint8Array(raw.length);
  for (let i = 0; i < raw.length; i++) bytes[i] = raw.charCodeAt(i);
  const stream = new Blob([bytes]).stream().pipeThrough(new DecompressionStream('gzip'));
  const source = await new Response(stream).blob();
  const url = URL.createObjectURL(new Blob([source], { type: 'text/javascript' }));
  try {
    const module = await import(url);
    data.remove();
    return module;
  } finally {
    URL.revokeObjectURL(url);
  }
}

// Fenced code and code nested in Markdown quotes share the same button lifecycle.
const resets = new WeakMap<HTMLButtonElement, number>();
export async function copyCode(button: HTMLButtonElement, source: string) {
  if (button.ariaBusy === 'true') return;
  window.clearTimeout(resets.get(button));
  button.ariaBusy = 'true';
  let result: 'copied' | 'copyFailed';
  try {
    await navigator.clipboard.writeText(source);
    result = 'copied';
  } catch {
    result = 'copyFailed';
  }
  const label = button.querySelector('span')!;
  label.textContent = uiText(result);
  button.dataset.copyCode = result;
  button.ariaBusy = 'false';
  resets.set(
    button,
    window.setTimeout(() => {
      label.textContent = uiText('copy');
      button.dataset.copyCode = '';
    }, 2000),
  );
}
function CodeFrame({ source, language, error }: { source: string; language: string; error?: string }) {
  const title = (language || 'text') + (error ? ' · ' + uiText('unableToRender') : '');
  return (
    <div className="message-code rich-code">
      <div className="message-code-bar">
        <span title={title}>{title}</span>
        <button
          type="button"
          data-copy-code=""
          data-success={uiText('copied')}
          data-failure={uiText('copyFailed')}
          aria-live="polite"
          onClick={(e) => void copyCode(e.currentTarget, source)}
        >
          <span>{uiText('copy')}</span>
        </button>
      </div>
      <pre tabIndex={0}>
        <code dangerouslySetInnerHTML={{ __html: highlightCode(source, language) }} />
      </pre>
    </div>
  );
}
function Diagram({ source }: { source: string }) {
  const ref = useRef<HTMLDivElement>(null),
    id = useId().replace(/[^a-zA-Z0-9]/g, ''),
    [trigger, setTrigger] = useState<HTMLButtonElement>(),
    [svg, setSvg] = useState(''),
    [error, setError] = useState(''),
    [dark, setDark] = useState(false);
  useEffect(() => {
    const app = ref.current?.closest('.workspace-app');
    if (!app) return;
    const update = () => setDark(app.getAttribute('data-theme') === 'dark');
    update();
    const observer = new MutationObserver(update);
    observer.observe(app, { attributes: true, attributeFilter: ['data-theme'] });
    return () => observer.disconnect();
  }, []);
  useEffect(() => {
    let active = true;
    setError('');
    const timer = setTimeout(() => {
      void (runtime ??= loadMermaid().catch((err) => {
        runtime = undefined;
        throw err;
      }))
        .then((module) => module.render('mermaid-' + id, source, dark))
        .then((value) => {
          if (active) setSvg(DOMPurify.sanitize(value, { USE_PROFILES: { svg: true, svgFilters: true } }));
        })
        .catch((error) => {
          if (active) {
            setSvg('');
            setError(String(error));
            console.warn(uiText('mermaidRenderingFailed'), error);
          }
        });
    }, 180);
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [source, dark, id, currentLocale()]);
  return (
    <div ref={ref} className="embedded-diagram">
      {error ? (
        <CodeFrame source={source} language="mermaid" error={error} />
      ) : svg ? (
        <>
          <button type="button" className="diagram-trigger" aria-haspopup="dialog"
            aria-label={uiText('zoomIn') + ' · Mermaid'} title={uiText('zoomIn')}
            onClick={e => setTrigger(e.currentTarget)}>
            <span dangerouslySetInnerHTML={{ __html: svg }} />
            <Maximize2 className="diagram-expand" size={16} />
          </button>
          {trigger && <DiagramDialog trigger={trigger} closed={() => setTrigger(undefined)} />}
        </>
      ) : (
        <span role="status">{uiText('rendering')}</span>
      )}
    </div>
  );
}
export function RichCodeBlock({
  source,
  language,
  ...props
}: ContentProps & { source: string; language: string }) {
  if (language === 'mermaid') return <Diagram source={source} />;
  if (['markdown', 'md'].includes(language))
    return (
      <div className="embedded-markdown">
        <Markdown text={source} {...props} />
      </div>
    );
  return <CodeFrame source={source} language={language} />;
}
