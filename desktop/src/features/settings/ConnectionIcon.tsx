import React from 'react';
// Feishu site icon, bundled locally for offline use.
import feishu from './feishu.png';

export function ConnectionIcon({kind}:{kind:'feishu'|'slack'}) {
  return <span className={`settings-connection-icon ${kind}`} aria-hidden="true">
    {kind==='feishu'?<img width="28" height="28" alt="" src={feishu}/>:<svg width="28" height="28" viewBox="0 0 32 32"><g strokeWidth="5.4" strokeLinecap="round"><path d="M12 4v9M4 12h0" stroke="#36C5F0"/><path d="M28 12h-9M20 4h0" stroke="#2EB67D"/><path d="M20 28v-9M28 20h0" stroke="#ECB22E"/><path d="M4 20h9M12 28h0" stroke="#E01E5A"/></g></svg>}
  </span>;
}
