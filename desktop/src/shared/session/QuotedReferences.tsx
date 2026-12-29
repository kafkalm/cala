import React, { useState } from 'react';
import { ArrowUpRight, ChevronDown, Forward, X } from 'lucide-react';
import { uiText } from '../../i18n';
import { referenceSnippet, type MessageReference } from './references';

function isLongQuote(text: string): boolean {
  const lines = text.trim().split(/\r?\n/);
  return lines.length > 2 || text.trim().length > 110;
}

export function SentReferences({
  references,
  onOpenReference,
}: {
  references: MessageReference[];
  onOpenReference?: (reference: MessageReference, trigger: HTMLElement) => void;
}) {
  const [expanded, setExpanded] = useState<Record<number, boolean>>({});
  if (!references.length) return null;
  return (
    <div className="sent-references">
      {references.map((ref, index) => {
        const long = isLongQuote(ref.text);
        const open = Boolean(expanded[index]);
        const title = ref.source_title || ref.source_topic_title || uiText('chatSession');
        return (
          <div className="sent-reference" key={index} data-expanded={open || undefined}>
            <div className="sent-reference-head">
              {onOpenReference ? (
                <button
                  type="button"
                  className="sent-reference-source"
                  title={uiText('openSourceSession')}
                  onClick={(e) => onOpenReference(ref, e.currentTarget)}
                >
                  <Forward size={13} aria-hidden="true" />
                  <span>{uiText('quotedFrom', { title })}</span>
                  <ArrowUpRight size={13} aria-hidden="true" />
                </button>
              ) : (
                <span className="sent-reference-source is-static">
                  <Forward size={13} aria-hidden="true" />
                  <span>{uiText('quotedFrom', { title })}</span>
                </span>
              )}
              {long && (
                <button
                  type="button"
                  className="sent-reference-toggle"
                  aria-expanded={open}
                  aria-label={uiText(open ? 'collapseQuote' : 'expandQuote')}
                  onClick={() => setExpanded((state) => ({ ...state, [index]: !open }))}
                >
                  <ChevronDown size={14} aria-hidden="true" />
                </button>
              )}
            </div>
            <div className="sent-reference-body">
              {open ? ref.text : ref.text.replace(/\s*\n+\s*/g, ' ')}
            </div>
          </div>
        );
      })}
    </div>
  );
}

export function DraftReferences({
  references,
  disabled,
  onRemove,
}: {
  references: MessageReference[];
  disabled?: boolean;
  onRemove: (index: number) => void;
}) {
  const [expanded, setExpanded] = useState<number | null>(null);
  if (!references.length) return null;
  return (
    <div className="draft-references" aria-label={uiText('quotedReferences')}>
      {references.map((ref, index) => {
        const title = ref.source_title || ref.source_topic_title || uiText('chatSession');
        const open = expanded === index;
        return (
          <div className="draft-reference" key={index} data-expanded={open || undefined}>
            <div className="draft-reference-row">
              <button
                type="button"
                className="draft-reference-summary"
                aria-expanded={open}
                title={title}
                onClick={() => setExpanded(open ? null : index)}
              >
                <Forward size={13} aria-hidden="true" />
                <span className="draft-reference-from">{title}</span>
                <span className="draft-reference-sep" aria-hidden="true">·</span>
                <span className="draft-reference-snippet">{referenceSnippet(ref.text, 90)}</span>
              </button>
              <button
                type="button"
                className="draft-reference-remove"
                disabled={disabled}
                aria-label={uiText('removePrefix') + title}
                onClick={() => {
                  if (open) setExpanded(null);
                  onRemove(index);
                }}
              >
                <X size={13} />
              </button>
            </div>
            {open && <div className="draft-reference-full">{ref.text}</div>}
          </div>
        );
      })}
    </div>
  );
}
