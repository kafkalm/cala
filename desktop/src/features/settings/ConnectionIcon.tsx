import React from 'react';

export function ConnectionIcon({kind}:{kind:'feishu'|'slack'}) {
  return <span className={`settings-connection-icon ${kind}`} aria-hidden="true">
    {kind==='feishu'?<svg width="28" height="28" viewBox="0 0 32 32" fill="none"><path d="M3 10c5 1 9 4 13 8L29 6c-3 9-8 15-14 20C10 21 6 16 3 10Z" fill="#3370FF"/><path d="M3 10c5 1 9 4 13 8l5-5C14 9 9 7 3 10Z" fill="#00D6B9"/><path d="m15 26 7-13 7-7c-3 9-8 15-14 20Z" fill="#70A7FF"/></svg>:<svg width="28" height="28" viewBox="0 0 32 32"><g strokeWidth="5.4" strokeLinecap="round"><path d="M12 4v9M4 12h0" stroke="#36C5F0"/><path d="M28 12h-9M20 4h0" stroke="#2EB67D"/><path d="M20 28v-9M28 20h0" stroke="#ECB22E"/><path d="M4 20h9M12 28h0" stroke="#E01E5A"/></g></svg>}
  </span>;
}
