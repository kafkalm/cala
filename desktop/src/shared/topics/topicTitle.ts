export function titleFromPrompt(prompt: string) {
  const text = prompt.trim();
  const body = text.replace(/^(?:\d+[.)、]|[-*+])\s+/, '').trimStart() || text;
  const first = body.split(/\n|(?<=[.!?。！？])\s+/, 1)[0];
  return Array.from(first).slice(0, 64).join('');
}
