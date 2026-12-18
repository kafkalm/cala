import { marked } from 'marked';

export type Visual =
  | { type: 'visual'; path: string; title?: string; wide: boolean }
  | { type: 'visual'; html: string; title?: string; pending: boolean };
type Block = Visual | { type: 'prose'; text: string } | { type: 'code'; text: string; language: string };

// Codex emits a standalone content reference. Never interpret a path inside a code sample.
function reference(line: string): Visual | undefined {
  const match = line.trim().match(/^\uE200visualize\uE202(.+)\uE201$/);
  if (!match) return;
  try {
    const data = JSON.parse(match[1]);
    if (typeof data?.path !== 'string' || !/\.html?$/i.test(data.path)) return;
    const path = data.path.replaceAll('\\', '/');
    if (path.startsWith('//') || (/^[a-z][\w+.-]*:/i.test(path) && !/^[a-z]:\//i.test(path))) return;
    return {
      type: 'visual',
      path,
      title: typeof data.title === 'string' ? data.title : undefined,
      wide: data.mode === 'wide',
    };
  } catch {
    return;
  }
}

export function messageBlocks(text: string, assistant = false) {
  const blocks: Block[] = [];
  function prose(raw: string) {
    const last = blocks.at(-1);
    if (last?.type === 'prose') last.text += raw;
    else if (raw.trim()) blocks.push({ type: 'prose', text: raw });
  }
  for (const token of marked.lexer(text)) {
    if (token.type === 'code') {
      const [lang, ...title] = (token.lang || '').split(/\s+/);
      const language = lang.toLowerCase();
      if (assistant && language === 'visualize') {
        // Marked also returns a code token for a fence that is still streaming.
        const fence = token.raw.trimStart().match(/^`+|^~+/)![0];
        const raw = token.raw.trimEnd();
        const end = raw.slice(raw.lastIndexOf('\n') + 1).trim();
        const pending = !end.startsWith(fence) || end.replaceAll(fence[0], '') !== '';
        blocks.push({ type: 'visual', html: token.text, title: title.join(' '), pending });
      } else blocks.push({ type: 'code', text: token.text, language });
    } else if (assistant && token.type === 'paragraph' && token.raw.includes('\uE200visualize')) {
      for (const line of token.raw.split(/(?<=\n)/)) {
        const visual = reference(line);
        if (visual) blocks.push(visual);
        else prose(line);
      }
    } else prose(token.raw);
  }
  return blocks;
}

// Keep the turn navigator readable without parsing ordinary answers twice.
export function answerPreview(text: string) {
  if (!text.includes('visualize')) return text;
  return messageBlocks(text, true)
    .map((block) => (block.type === 'visual' ? block.title || '' : block.text))
    .join('\n')
    .trim();
}
