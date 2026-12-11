import React,{useRef} from 'react';
import {Collapsible} from '@base-ui/react/collapsible';
import {ChevronRight} from 'lucide-react';
import type {WorkspaceApi} from '../features/topics/AgentPicker';
import {InstallInfo,InstallProgress,Latest,useVersions,type AgentInstallation} from './InstallInfo';

type GroupedAgent = AgentInstallation & {components:NonNullable<AgentInstallation['components']>};

export function hasComponentGroup(agent:AgentInstallation):agent is GroupedAgent {
  return !!agent.components && Object.keys(agent.components).length>1;
}

type Props = {
  api:WorkspaceApi;
  hostId?:string;
  agent:GroupedAgent;
  agentName:string;
  revision:number;
  zh:boolean;
  button:string;
  children:React.ReactNode;
  onAction:(component:string|undefined,update:boolean)=>void;
};

export function AgentComponentGroup({api,hostId='',agent,agentName,revision,zh,button,children,onAction}:Props) {
  const {versions,failed,running,retry}=useVersions(api,hostId,agent,revision);
  const trigger=useRef<HTMLButtonElement>(null);
  const parts=Object.entries(agent.components).map(([id,part])=>{
    const name=part.name||(id===agent.id?agentName:id);
    // Older hosts identified version results by their display name.
    const result=versions?.find(v=>v.id?v.id===id:v.name===name||v.name===id);
    const checkFailed=part.installed&&(failed||result?.error||(versions&&!result));
    return {...part,id,name,result,checkFailed};
  });
  parts.sort((a,b)=>Number(b.id===agent.id)-Number(a.id===agent.id));

  const missing=parts.filter(part=>!part.installed);
  const updates=parts.filter(part=>part.installed&&part.result?.available);
  const installing=missing.length>0;
  const targets=installing?missing:updates;
  const single=targets.length===1?targets[0]:undefined;
  const plan=single??agent;
  const command=installing?plan.install_command:plan.update_command;
  const actionLabel=installing?(zh?'安装':'Install'):(zh?'更新':'Update');
  const bulkLabel=installing?(zh?'全部安装':'Install All'):(zh?'全部更新':'Update All');
  const actionName=single?actionLabel+' '+single.name:bulkLabel;
  const label=single&&!installing?actionLabel:actionName;
  const job=agent.operation;
  const progress=<InstallProgress stage={job?.stage} zh={zh}/>;

  const summary=[];
  const requirement=parts.find(part=>part.requirement)?.requirement;
  if(requirement)summary.push((zh?'需要 ':'Requires ')+requirement);
  else if(parts.some(part=>part.checkFailed))summary.push(zh?'版本检测失败':'Version check failed');
  else if(!versions&&missing.length<parts.length)summary.push(zh?'检查中…':'Checking…');
  if(missing.length&&!command)summary.push(zh?`${missing.length} 项待安装`:`${missing.length} to install`);
  if(updates.length&&(installing||!command)){
    if(updates.length===1)summary.push(updates[0].name+(zh?' 可更新':' update available'));
    else summary.push(zh?`${updates.length} 项可更新`:`${updates.length} to update`);
  }
  const latest=!targets.length&&!summary.length;

  function controls(id:string|undefined,name:string,update:boolean,cmd:string,text:string) {
    function start(){
      trigger.current?.focus({preventScroll:true});
      onAction(id,update);
    }
    return <>
      <button type="button" className={button} disabled={running} onClick={start}>{text}</button>
      <InstallInfo zh={zh} label={zh?name+'说明':name+' details'}>
        {id&&id!==agent.id&&!update&&(zh?`安装 ${agent.components[id].name||id}，让 Cala 使用 ${agentName}。`:`Install ${agent.components[id].name||id} so Cala can use ${agentName}.`)}
        <code>{cmd}</code>
      </InstallInfo>
    </>;
  }

  function partAction(part:typeof parts[number]){
    if(running&&(!job?.component||job.component===part.id))
      return progress;
    if(part.checkFailed)return <button type="button" className={button} disabled={running} onClick={retry}>{zh?'重试检测':'Retry check'}</button>;
    if(part.requirement&&!part.result?.available)return <span>{part.requirement}</span>;
    if(part.installed&&!part.result?.available){
      if(part.result)return <Latest zh={zh}/>;
      return running?null:(zh?'检查中…':'Checking…');
    }
    const cmd=part.installed?part.update_command:part.install_command;
    if(!cmd&&!part.installed&&!requirement)return <a className={button} href={part.guide_url||agent.guide_url} target="_blank" rel="noreferrer">{zh?'安装指南':'Install guide'}</a>;
    if(!cmd)return <span>{requirement||(zh?'暂不可用':'Unavailable')}</span>;
    const text=part.installed?(zh?'更新':'Update'):(zh?'安装':'Install');
    return controls(part.id,text+' '+part.name,part.installed,cmd,text);
  }

  return <Collapsible.Root className="agent-component-group">
    <div className="agent-group-header">
      <Collapsible.Trigger ref={trigger} type="button" className="agent-group-trigger">
        {children}
        <ChevronRight size={15} aria-hidden="true"/>
        <span className="agent-group-summary">{!running&&summary.join(' · ')}</span>
      </Collapsible.Trigger>
      {(running||latest)&&<span className="install-actions group-result">{running?progress:<Latest zh={zh}/>}</span>}
      {!running&&targets.length>0&&command&&<span className="install-actions">
        {controls(single?.id,actionName,!installing,command,label)}
      </span>}
    </div>
    <Collapsible.Panel className="agent-group-panel">
      {parts.map(part=><div key={part.id} className="agent-group-part">
        <span className="agent-group-part-name">{part.name}</span>
        <span className="agent-group-version">
          {part.installed?(part.result?.current||part.version||(zh?'无法读取版本':'Version unavailable')):(zh?'未安装':'Not installed')}
          {part.result?.available&&' → '+part.result.latest}
        </span>
        <span className="install-actions">{partAction(part)}</span>
      </div>)}
    </Collapsible.Panel>
  </Collapsible.Root>;
}
