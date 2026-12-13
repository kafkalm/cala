import {newId} from '../../ui/newId';
import React, {useEffect,useRef,useState} from 'react';
import {Popover} from '@base-ui/react/popover';
import {ArrowRightToLine, Circle, Gauge, LoaderCircle} from 'lucide-react';
import type {SessionTask} from './transcript';

type Usage = SessionTask['session']['context_usage'];

type CompactOperation={id:string;status:'running'|'succeeded'|'failed';error:string|null};
type CompactStatus={supported:boolean;can_compact:boolean;reason:string|null;operation:CompactOperation|null};

export function ContextWindow({usage,zh,id,api,onCompacted,compact:mobile}:{usage:Usage;compact?:boolean;zh:boolean;id:string;api:<T>(op:string,args?:unknown)=>Promise<T>;onCompacted:()=>void}) {
  const [open,setOpen]=useState(false),[status,setStatus]=useState<CompactStatus|null>(null),[error,setError]=useState(''),[sending,setSending]=useState(false);
  const key=useRef<string|null>(null),seen=useRef<string|null>(null),previous=useRef<string|null>(null);
  const latest=useRef({api,onCompacted});latest.current={api,onCompacted};
  const running=sending||status?.operation?.status==='running';
  useEffect(()=>{
    if(!open&&!running)return;
    let active=true,timer:ReturnType<typeof setTimeout>;
    async function read(){
      try{
        const next=await latest.current.api<CompactStatus>('compactStatus',{id});
        if(!active)return;
        setStatus(next);setError('');
        const op=next.operation;
        if(op&&op.status!=='running'){
          if(op.id!==previous.current)key.current=null;
          if(op.status==='succeeded'&&seen.current!==op.id){seen.current=op.id;latest.current.onCompacted()}
        }
      }catch(e){if(active)setError(String(e))}
      if(active)timer=setTimeout(read,2000);
    }
    void read();return()=>{active=false;clearTimeout(timer)};
  },[id,open,running]);
  async function compact(){
    if(sending||!status?.can_compact)return;
    setSending(true);setError('');if(!key.current){key.current=newId();previous.current=status.operation?.id??null;}
    try{
      const operation=await latest.current.api<CompactOperation>('compactSession',{id,idempotencyKey:key.current});
      key.current=null;
      setStatus({...status,can_compact:false,reason:'compacting',operation:operation.status?operation:null});
    }catch(e){
      setError(String(e));
      try{setStatus(await latest.current.api<CompactStatus>('compactStatus',{id}))}catch{}
      if(String(e).includes('409'))key.current=null;
    }finally{setSending(false)}
  }
  const EmptyMeter=mobile?Gauge:Circle;
  const used=usage?.remaining_percent==null?null:100-usage.remaining_percent;
  const level=used==null?'unknown':used>=90?'critical':used>=60?'warning':'normal';
  const label=zh?'上下文窗口':'Context Window';
  const format=(n:number|null|undefined)=>n==null?'—':new Intl.NumberFormat('en',{notation:'compact',maximumFractionDigits:1}).format(n);
  const reasons:Record<string,string>={unsupported:zh?'此 Agent 不支持压缩':'This Agent does not support compaction',compacting:zh?'压缩中…':'Compacting…',waiting_for_user:zh?'请先处理待确认项':'Resolve the pending request first',running:zh?'当前轮结束后可压缩':'Available after this turn',no_session:zh?'会话尚未启动':'Session has not started',session_offline:zh?'会话已离线':'Session is offline',switch_pending:zh?'正在切换 Agent':'Agent switch pending'};
  const notice=error||(running?reasons.compacting:status?.operation?.status==='failed'?status.operation.error|| (zh?'压缩失败':'Compaction failed'):status?.reason?reasons[status.reason]||status.reason:status?.operation?.status==='succeeded'?(zh?'已压缩':'Compacted'):'');
  return <Popover.Root open={open} onOpenChange={setOpen}>
    <Popover.Trigger className="session-context-meter" data-context-level={level} aria-label={label} title={label}>
      {used!=null?<svg aria-hidden="true" width="20" height="20" viewBox="0 0 20 20">
        <circle cx="10" cy="10" r="8" fill="none" stroke="currentColor" strokeWidth="2" opacity=".18"/>
        <circle cx="10" cy="10" r="8" fill="none" stroke="currentColor" strokeWidth="2" pathLength="100" strokeDasharray={`${used} 100`} transform="rotate(-90 10 10)"/>
      </svg>:<EmptyMeter size={20} aria-hidden="true"/>}
      <span>{used==null?'—':`${used}%`}</span>
    </Popover.Trigger>
    <Popover.Portal container={document.querySelector('.workspace-app')}>
      <Popover.Positioner className="base-positioner" side="top" align="end" sideOffset={10} collisionPadding={12}>
        <Popover.Popup className="context-window base-popup" data-context-level={level} aria-label={label}>
          <div className="context-window-heading"><Popover.Title>{label}</Popover.Title><span>{used==null?'—':`${used}%`} {zh?'已用':'Used'}</span></div>
          <div className="context-window-track" role="meter" aria-label={zh?'上下文使用比例':'Context used'} aria-valuemin={0} aria-valuemax={100} aria-valuenow={used==null?undefined:used} aria-valuetext={used==null?(zh?'暂无测量':'No measurement'):`${used}%`}>
            {used!=null&&<span style={{width:`${used}%`}}/>}
          </div>
          <div className="context-window-footer">
            <span title={usage?`${usage.used_tokens.toLocaleString()} / ${usage.limit_tokens?.toLocaleString()??'—'} tokens`:undefined}>{format(usage?.used_tokens)} / {format(usage?.limit_tokens)} <small>tokens</small></span>
            <button type="button" disabled={running||!status?.can_compact} onClick={()=>void compact()}>{running?<LoaderCircle size={14} className="spin" aria-hidden="true"/>:<ArrowRightToLine size={14} aria-hidden="true"/>}Compact</button>
          </div>
          {notice&&<p className="context-window-notice" role={error?"alert":"status"}>{notice}</p>}
        </Popover.Popup>
      </Popover.Positioner>
    </Popover.Portal>
  </Popover.Root>;
}
