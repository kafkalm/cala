import React from 'react';

export function useKeyboard(ref: React.RefObject<HTMLElement | null>) {
  React.useEffect(() => {
    const viewport = window.visualViewport;
    const root = ref.current;
    if (!viewport || !root) return;
    let pressing = false;
    let frame = 0;
    const update = () => {
      const editing = document.activeElement?.matches(
        'textarea, input:not([type]), input[type="text"], input[type="search"], input[type="password"]',
      );
      if (!editing && pressing) return;
      // WKWebView can pan the page as well as resize it, even for the accessory bar.
      const covered = window.innerHeight - viewport.height;
      // On blur WKWebView restores its scroll offset after the keyboard animation.
      // Keep the header in the visible viewport until that transition finishes.
      const keyboard = viewport.scale === 1 && (editing || covered > 100);
      // A hardware keyboard can leave the floating iOS accessory bar over an unchanged viewport.
      const height = Math.min(viewport.height, window.innerHeight - 64);
      root.style.setProperty('--mobile-keyboard-height', keyboard ? `${height}px` : '');
      root.style.setProperty('--mobile-viewport-top', keyboard ? `${viewport.pageTop}px` : '');
      root.toggleAttribute('data-keyboard-open', Boolean(keyboard));
      root.toggleAttribute('data-software-keyboard', Boolean(keyboard && covered > 100));
    };
    // Blur can come between pointerdown and click. Keep the tapped control
    // under the pointer until activation, even with an external keyboard.
    const start = () => {
      cancelAnimationFrame(frame);
      pressing = root.hasAttribute('data-keyboard-open');
    };
    const finish = () => {
      if (!pressing) return;
      frame = requestAnimationFrame(() => {
        pressing = false;
        update();
      });
    };
    root.addEventListener('pointerdown', start, true);
    // WebKit can send the mouse sequence that blurs the field a frame after pointerup.
    root.addEventListener('mousedown', start, true);
    window.addEventListener('mouseup', finish, true);
    window.addEventListener('pointerup', finish, true);
    window.addEventListener('pointercancel', finish, true);
    window.addEventListener('resize', update);
    viewport.addEventListener('resize', update);
    viewport.addEventListener('scroll', update);
    document.addEventListener('focusin', update);
    document.addEventListener('focusout', update);
    return () => {
      cancelAnimationFrame(frame);
      root.removeEventListener('pointerdown', start, true);
      root.removeEventListener('mousedown', start, true);
      window.removeEventListener('mouseup', finish, true);
      window.removeEventListener('pointerup', finish, true);
      window.removeEventListener('pointercancel', finish, true);
      window.removeEventListener('resize', update);
      viewport.removeEventListener('resize', update);
      viewport.removeEventListener('scroll', update);
      document.removeEventListener('focusin', update);
      document.removeEventListener('focusout', update);
      root.style.removeProperty('--mobile-keyboard-height');
      root.style.removeProperty('--mobile-viewport-top');
      root.removeAttribute('data-keyboard-open');
      root.removeAttribute('data-software-keyboard');
    };
  }, [ref]);
}
