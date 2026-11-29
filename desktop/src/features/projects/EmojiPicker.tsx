import React, {useId, useRef, useState} from 'react';
import english from 'emojibase-data/en/compact.json';
import chinese from 'emojibase-data/zh/compact.json';
import enMessages from 'emojibase-data/en/messages.json';
import zhMessages from 'emojibase-data/zh/messages.json';
import type {Appearance} from '../../useAppearance';

const categories = ['🙂','👋','🧑‍🦰','🌿','🍋','⛵','🎯','💡','🔣','🏳️'];
function flatten(data: typeof english) {
  const entries = data.filter(entry => entry.group !== undefined);
  return [...entries, ...entries.flatMap(entry => entry.skins ?? [])];
}
const translations = new Map(flatten(chinese).map(entry => [entry.hexcode, entry]));
const catalog = flatten(english).map(entry => {
  const zh = translations.get(entry.hexcode);
  const terms = [entry.unicode, entry.label, zh?.label, ...entry.tags ?? [], ...zh?.tags ?? []];
  return {icon:entry.unicode, group:entry.group, en:entry.label, zh:zh?.label ?? entry.label,
    search:terms.join(' ').toLowerCase()};
});
const pageSize = 96;

export function EmojiPicker({value, label, onChange, locale, t}: {
  value:string; label:string; onChange:(icon:string) => void; locale:Appearance['locale']; t:Appearance['t'];
}) {
  const id = useId();
  const trigger = useRef<HTMLButtonElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const results = useRef<HTMLDivElement>(null);
  const [category, setCategory] = useState(0);
  const [query, setQuery] = useState('');
  const [limit, setLimit] = useState(pageSize);
  const term = query.trim().toLowerCase();
  const matches = catalog.filter(item => term ? item.search.includes(term) : item.group === category);
  const groups = locale === 'en' ? enMessages.groups : zhMessages.groups;
  function resetPage() {
    setLimit(pageSize);
    results.current?.scrollTo(0, 0);
  }
  function loadNearBottom(event: React.UIEvent<HTMLDivElement>) {
    const {scrollHeight, scrollTop, clientHeight} = event.currentTarget;
    if (limit < matches.length && scrollHeight - scrollTop - clientHeight <= 64) {
      setLimit(Math.min(limit + pageSize, matches.length));
    }
  }
  return <>
    <button ref={trigger} type="button" className="emoji-trigger" popoverTarget={id}
      aria-label={label} title={label}>{value}</button>
    <div id={id} ref={panel} popover="auto" className="emoji-panel" role="group" aria-label={label}
      onToggle={e => {if (e.newState === 'open') panel.current?.querySelector('input')?.focus();}}>
      <input type="search" aria-label={t('emojiSearch')} placeholder={t('emojiSearch')} value={query}
        onKeyDown={e => {if (e.key === 'Enter') e.preventDefault();}}
        onChange={e => {setQuery(e.target.value); resetPage();}} />
      <div className="emoji-categories">
        {groups.map(group => <button key={group.order} type="button" title={group.message} aria-label={group.message}
          aria-pressed={!term && category === group.order}
          onClick={() => {setCategory(group.order); setQuery(''); resetPage();}}>{categories[group.order]}</button>)}
      </div>
      <div className="emoji-results" ref={results} onScroll={loadNearBottom}>
        <div className="emoji-grid">
          {matches.slice(0,limit).map(item => <button type="button" key={item.icon}
            title={locale === 'en' ? item.en : item.zh} aria-pressed={value === item.icon}
            onClick={() => {onChange(item.icon); panel.current?.hidePopover(); trigger.current?.focus();}}>{item.icon}</button>)}
        </div>
        {!matches.length && <p>{t('emojiEmpty')}</p>}
      </div>
    </div>
  </>;
}
