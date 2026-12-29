// Markdown replaces the DOM as it streams. Keep the age of each visible batch
// across replacements, and only wrap the short tail that's still fading in.
const duration = 400;
type Batch = { start: number; end: number; time: number };
export type ReplyReveal = { text: string; batches: Batch[]; settled?: Promise<unknown> };

export function revealReply(root: HTMLElement, previous?: ReplyReveal): ReplyReveal {
  const content = root.textContent;
  const text = content.trimEnd();
  const before = previous?.text ?? '';
  if (matchMedia('(prefers-reduced-motion: reduce)').matches) return { text, batches: [] };

  const now = performance.now();
  // Closing a Markdown marker can rewrite the tail. Keep the unchanged prefix
  // in flight without treating the reformatted text as new.
  const append = text.startsWith(before);
  const batches = previous?.batches.filter(batch => now - batch.time < duration &&
    (append || text.startsWith(before.slice(0, batch.end)))) ?? [];
  if (append && text.length > before.length) batches.push({ start: before.length, end: text.length, time: now });
  if (!batches.length) return { text, batches };

  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  const animations: Promise<unknown>[] = [];
  let offset = content.length;
  let current = walker.lastChild();
  while (current && offset > batches[0].start) {
    const node = current as Text;
    current = walker.previousNode();
    const end = offset;
    offset -= node.length;
    if (node.parentElement?.closest('code,pre,button,svg,.message-code')) continue;
    // Split from right to left so the next range still uses the original offsets.
    for (let i = batches.length - 1; i >= 0; i--) {
      const batch = batches[i];
      if (batch.end <= offset) break;
      if (batch.start >= end) continue;
      const from = Math.max(0, batch.start - offset);
      const to = Math.min(end, batch.end) - offset;
      if (!node.data.slice(from, to).trim()) continue;
      if (to < node.length) node.splitText(to);
      const part = from ? node.splitText(from) : node;
      const span = document.createElement('span');
      part.replaceWith(span);
      span.append(part);
      const animation = span.animate([
        { opacity: 0, filter: 'blur(.09em)', easing: 'cubic-bezier(0,0,.2,1)' },
        { filter: 'none', offset: .6 },
        { opacity: 1 },
      ], { duration, delay: batch.time - now });
      animations.push(animation.finished.then(() => span.replaceWith(part)));
    }
  }
  return { text, batches, settled: Promise.allSettled(animations) };
}
