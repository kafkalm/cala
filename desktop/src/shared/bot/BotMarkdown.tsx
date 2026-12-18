import { memo } from 'react';
import DOMPurify from 'dompurify';
import { marked, Renderer } from 'marked';

const literal = (text: string) => text.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');

// Text and delivered Markdown share typography. Only the explicit A2UI
// components can create interactive controls or act on the workspace.
export const BotMarkdown = memo(function BotMarkdown({ text }: { text: string }) {
  const renderer = new Renderer();
  renderer.html = ({ text }) => literal(text);
  renderer.image = ({ text }) => literal(text);
  renderer.checkbox = ({ checked }) => (checked ? '☑ ' : '☐ ');
  const link = renderer.link.bind(renderer);
  renderer.link = (token) =>
    /^https?:\/\//i.test(token.href)
      ? link(token).replace('<a ', '<a target="_blank" rel="noopener noreferrer" ')
      : renderer.parser.parseInline(token.tokens);
  const html = DOMPurify.sanitize(marked.parse(text, { renderer, async: false, breaks: true }), {
    ADD_ATTR: ['target'],
  });
  return (
    <div className="chat-markdown tool-markdown bot-markdown" dangerouslySetInnerHTML={{ __html: html }} />
  );
});
