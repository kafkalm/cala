export function literal(query: string) {
  return new RegExp(query.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'), 'giu');
}

// Ranges preserve rendered Markdown and existing annotation anchors.
export function renderedMatches(root: HTMLElement, query: string, skip: string) {
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  const matches: Range[] = [];
  const pattern = literal(query);
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    if (node.parentElement?.closest(skip)) continue;
    for (const hit of (node.nodeValue || '').matchAll(pattern)) {
      const range = new Range();
      range.setStart(node, hit.index);
      range.setEnd(node, hit.index + hit[0].length);
      matches.push(range);
    }
  }
  return matches;
}
