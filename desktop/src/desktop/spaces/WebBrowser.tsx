import { useRef, useState } from 'react';
import { ExternalLink } from 'lucide-react';
import { browserAddress, BrowserBar } from '../../shared/session/SessionBrowser';
import type { Appearance } from '../../useAppearance';

// Cross-origin frames expose neither their title nor their internal history.
// Track addresses entered here and let sites that disallow embedding open in a separate tab.
export function WebBrowser({
  appearance: { t },
  active,
  onTitle,
}: {
  appearance: Appearance;
  active: boolean;
  onTitle: (title: string) => void;
}) {
  const frame = useRef<HTMLIFrameElement>(null);
  const [address, setAddress] = useState('');
  const [error, setError] = useState('');
  const [history, setHistory] = useState<string[]>([]);
  const [index, setIndex] = useState(-1);
  const current = history[index];
  function visit(url: string, position: number) {
    setError('');
    setAddress(url);
    setIndex(position);
    onTitle(new URL(url).host);
    if (frame.current) frame.current.src = url;
  }
  function submit() {
    try {
      const { href } = browserAddress(address);
      if (href === current) return visit(current, index);
      setHistory([...history.slice(0, index + 1), href]);
      visit(href, index + 1);
    } catch {
      setError(t('toolsInvalidUrl'));
    }
  }
  return (
    <>
      <BrowserBar
        active={active}
        address={address}
        setAddress={setAddress}
        submit={submit}
        back={index > 0 ? () => visit(history[index - 1], index - 1) : undefined}
        forward={index < history.length - 1 ? () => visit(history[index + 1], index + 1) : undefined}
        reload={current ? () => visit(current, index) : undefined}
      >
        <button
          type="button"
          title={t('newBrowserTab')}
          aria-label={t('newBrowserTab')}
          disabled={!current}
          onClick={() => window.open(current, '_blank', 'noopener,noreferrer')}
        >
          <ExternalLink size={15} />
        </button>
      </BrowserBar>
      {error && (
        <p className="tool-error" role="alert">
          {error}
        </p>
      )}
      <div className="tool-browser-surface">
        <iframe ref={frame} title={t('toolsBrowser')} sandbox="allow-scripts allow-forms" hidden={!current} />
      </div>
    </>
  );
}
