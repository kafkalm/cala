import feishu from '@assets/shared/integrations/feishu.png';
import slack from '@assets/shared/integrations/slack.svg';

export function ConnectionIcon({kind}:{kind:'feishu'|'slack'}) {
  return <span className={`settings-connection-icon ${kind}`} aria-hidden="true">
    <img width="28" height="28" alt="" src={kind==='feishu'?feishu:slack}/>
  </span>;
}
