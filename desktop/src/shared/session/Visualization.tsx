import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { uiText } from '../../i18n';
import type { ContentProps } from './SessionContent';
import type { Visual } from './messageBlocks';
import styles from './visualization.css';

// The opaque frame owns the interactive DOM. The only values crossing back
// into the conversation are its measured height and a render failure.
export const framePolicy = `<!doctype html><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; font-src data:; base-uri 'none'; form-action 'none'">`;
const frameStart = `${framePolicy}
<style>${styles}</style><body>
<script>
window.openai={widgetState:null,async setWidgetState(state){this.widgetState=state}};
addEventListener('error',()=>parent.postMessage({visual:'error'},'*'));
addEventListener('message',event=>{
  if(event.source!==parent || event.data?.visual!=='theme')return;
  document.documentElement.style.colorScheme=event.data.theme;
  document.documentElement.style.fontSize=event.data.size;
});
addEventListener('DOMContentLoaded',()=>{
  new ResizeObserver(()=>{
    parent.postMessage({visual:'size',height:Math.ceil(document.body.getBoundingClientRect().height)},'*');
  }).observe(document.body);
});
</script>`;

export function Visualization({ block, loadFile }: { block: Visual; loadFile: ContentProps['loadFile'] }) {
  const frame = useRef<HTMLIFrameElement>(null);
  const [attempt, retry] = useState(0);
  const [failed, setFailed] = useState(false);
  const [file, setFile] = useState<string>();
  const path = 'path' in block ? block.path : undefined;
  const html = 'html' in block ? (block.pending ? undefined : block.html) : file;
  const title = block.title || path?.split('/').at(-1) || uiText('preview');

  useEffect(() => {
    if (!path) return;
    let active = true;
    loadFile(path)
      .then((result) => {
        if (active) setFile(result.text ?? '');
      })
      .catch(() => {
        if (active) setFailed(true);
      });
    return () => {
      active = false;
    };
  }, [loadFile, path, attempt]);

  useLayoutEffect(() => {
    const node = frame.current;
    if (!node) return;
    const app = node.closest('.workspace-app')!;
    const theme = () =>
      node.contentWindow?.postMessage(
        {
          visual: 'theme',
          theme: app.getAttribute('data-theme'),
          size: getComputedStyle(node).fontSize,
        },
        '*',
      );
    const receive = (event: MessageEvent) => {
      if (event.source !== node.contentWindow) return;
      const data = event.data;
      if (data?.visual === 'error') setFailed(true);
      if (data?.visual === 'size' && Number.isFinite(data.height) && data.height > 0) {
        // Only follow the initial layout when the reader was already at the end.
        const scroll = node.closest('.session-scroll');
        const follow =
          !node.style.height && scroll && scroll.scrollHeight - scroll.scrollTop - scroll.clientHeight <= 2;
        node.style.height = Math.min(data.height, 4096) + 'px';
        if (follow) scroll.scrollTop = scroll.scrollHeight;
      }
    };
    window.addEventListener('message', receive);
    node.addEventListener('load', theme);
    const observer = new MutationObserver(theme);
    observer.observe(app, { attributes: true, attributeFilter: ['data-theme'] });
    const page = node.closest('.session-page');
    if (page) observer.observe(page, { attributes: true, attributeFilter: ['style'] });
    return () => {
      window.removeEventListener('message', receive);
      node.removeEventListener('load', theme);
      observer.disconnect();
    };
  }, [html, failed]);

  return (
    <div className="session-visual" data-wide={('wide' in block && block.wide) || undefined}>
      {failed || html?.trim() === '' ? (
        <div role="alert">
          <span>
            {title} · {uiText('unableToRender')}
          </span>
          <button
            type="button"
            onClick={() => {
              setFailed(false);
              setFile(undefined);
              retry((n) => n + 1);
            }}
          >
            {uiText('retry')}
          </button>
        </div>
      ) : html === undefined ? (
        <span role="status">{uiText('rendering')}</span>
      ) : (
        <iframe
          ref={frame}
          sandbox="allow-scripts"
          referrerPolicy="no-referrer"
          title={title}
          srcDoc={frameStart + html}
        />
      )}
    </div>
  );
}
