import feishu from '@assets/shared/integrations/feishu.png';
import slack from '@assets/shared/integrations/slack.svg';
import type {Account} from '../../api/accounts';
import {uiText} from '../../i18n';

export function AccountLabel({account}:{account:Pick<Account,'brand'|'name'|'deviceName'>}) {
  const {name,brand,deviceName}=account;
  return <span className="connection-label">
    {brand&&<span className="connector-brand-badge" data-brand={brand}>{brand==='lark'?'Lark':uiText('feishu')}</span>}
    <span className="connection-name" title={name}>{name}</span>
    {deviceName&&<span className="connection-device" title={deviceName}>{deviceName}</span>}
  </span>;
}

export function accountChoice(account:Account){
  return {value:account.id,label:account.name,content:<AccountLabel account={account}/>};
}

export function ConnectionIcon({kind}:{kind:'feishu'|'slack'}) {
  return <span className={`settings-connection-icon ${kind}`} aria-hidden="true">
    <img width="28" height="28" alt="" src={kind==='feishu'?feishu:slack}/>
  </span>;
}
