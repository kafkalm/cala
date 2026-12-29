import {Mail,Webhook,MessageCircle,Link2} from 'lucide-react';
import Gmail from '@assets/shared/integrations/gmail.inline.svg';
import GitHub from '@assets/shared/integrations/github.inline.svg';
import {FeishuGroupAvatar} from './FeishuGroupPicker';
import {ConnectionIcon} from '../settings/ConnectionIcon';

function SourceMark({kind}:{kind:string}){
  switch(kind){
    case 'feishu':
    case 'slack': return <ConnectionIcon kind={kind}/>;
    case 'link': return <Link2 size={19}/>;
    case 'gmail': return <Gmail/>;
    case 'github': return <GitHub/>;
    case 'email': return <Mail size={19}/>;
    case 'push': return <Webhook size={19}/>;
    case 'x':
    case 'x-mail': return <span>𝕏</span>;
    default: return <MessageCircle size={19}/>;
  }
}

export function SourceIcon({kind,avatar}:{kind:string;avatar?:string}){
  if(kind==='feishu'&&avatar)return <FeishuGroupAvatar avatar={avatar}/>;
  return <span className={'radar-source-icon '+kind} aria-hidden="true"><SourceMark kind={kind}/></span>;
}
