import {uiText} from '../i18n';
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

  button:string;
  children:React.ReactNode;
  onAction:(component:string|undefined,update:boolean)=>void;
};

export function AgentComponentGroup({api,hostId='',agent,agentName,revision,button,children,onAction}:Props) {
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
  const actionLabel=installing?uiText('install'):uiText('update');
  const bulkLabel=installing?uiText('installAll'):uiText('updateAll');
  const actionName=single?actionLabel+' '+single.name:bulkLabel;
  const label=single&&!installing?actionLabel:actionName;
  const job=agent.operation;
  const progress=<InstallProgress stage={job?.stage}/>;

  const summary=[];
  const requirement=parts.find(part=>part.requirement)?.requirement;
  if(requirement)summary.push(uiText('requires')+requirement);
  else if(parts.some(part=>part.checkFailed))summary.push(uiText('versionCheckFailed'));
  else if(!versions&&missing.length<parts.length)summary.push(uiText('checking'));
  if(missing.length&&!command)summary.push(uiText('toInstall',{value:missing.length}));
  if(updates.length&&(installing||!command)){
    if(updates.length===1)summary.push(updates[0].name+uiText('updateAvailable'));
    else summary.push(uiText('toUpdate',{value:updates.length}));
  }
  const latest=!targets.length&&!summary.length;

  function controls(id:string|undefined,name:string,update:boolean,cmd:string,text:string) {
    function start(){
      trigger.current?.focus({preventScroll:true});
      onAction(id,update);
    }
    return <>
      <button type="button" className={button} disabled={running} onClick={start}>{text}</button>
      <InstallInfo label={uiText('componentDetails',{value:name})}>
        {id&&id!==agent.id&&!update&&(uiText('installSoCalaCanUse',{value:agent.components[id].name||id,value2:agentName}))}
        <code>{cmd}</code>
      </InstallInfo>
    </>;
  }

  function partAction(part:typeof parts[number]){
    if(running&&(!job?.component||job.component===part.id))
      return progress;
    if(part.checkFailed)return <button type="button" className={button} disabled={running} onClick={retry}>{uiText('retryCheck')}</button>;
    if(part.requirement&&!part.result?.available)return <span>{part.requirement}</span>;
    if(part.installed&&!part.result?.available){
      if(part.result)return <Latest/>;
      return running?null:uiText('checking');
    }
    const cmd=part.installed?part.update_command:part.install_command;
    if(!cmd&&!part.installed&&!requirement)return <a className={button} href={part.guide_url||agent.guide_url} target="_blank" rel="noreferrer">{uiText('installGuide')}</a>;
    if(!cmd)return <span>{requirement||uiText('unavailable')}</span>;
    const text=part.installed?uiText('update'):uiText('install');
    return controls(part.id,text+' '+part.name,part.installed,cmd,text);
  }

  return <Collapsible.Root className="agent-component-group">
    <div className="agent-group-header">
      <Collapsible.Trigger ref={trigger} type="button" className="agent-group-trigger">
        {children}
        <ChevronRight size={15} aria-hidden="true"/>
        <span className="agent-group-summary">{!running&&summary.join(' · ')}</span>
      </Collapsible.Trigger>
      {(running||latest)&&<span className="install-actions group-result">{running?progress:<Latest/>}</span>}
      {!running&&targets.length>0&&command&&<span className="install-actions">
        {controls(single?.id,actionName,!installing,command,label)}
      </span>}
    </div>
    <Collapsible.Panel className="agent-group-panel">
      {parts.map(part=><div key={part.id} className="agent-group-part">
        <span className="agent-group-part-name">{part.name}</span>
        <span className="agent-group-version">
          {part.installed?(part.result?.current||part.version||uiText('versionUnavailable')):uiText('notInstalled')}
          {part.result?.available&&' → '+part.result.latest}
        </span>
        <span className="install-actions">{partAction(part)}</span>
      </div>)}
    </Collapsible.Panel>
  </Collapsible.Root>;
}
