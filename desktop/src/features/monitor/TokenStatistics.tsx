import {currentLocale,uiText} from '../../i18n';
import React,{useEffect,useMemo,useRef,useState} from 'react';
import {Tooltip} from '@base-ui/react/tooltip';
import {ArrowLeft,Check,ChevronLeft,ChevronRight,Monitor,RefreshCw} from 'lucide-react';
import {workspaceRef} from '../../api/workspaceSnapshot';
import {ChoicePicker} from '../../ui/ChoicePicker';
import type {WorkspaceApi} from '../topics/AgentPicker';
import {readTokenActivity,yearBoundaries,type ActivityReport,type GroupBy} from './tokenActivity';

export function TokenStatistics({api,space,scope,projects,onScope,back}:{api:WorkspaceApi;space:string;scope:string;projects:{id:string;name:string;deviceName?:string}[];onScope:(scope:string)=>void;back:()=>void;}){
  const now=new Date(),currentYear=now.getFullYear();
  const [year,setYear]=useState(currentYear),[revision,setRevision]=useState(0);
  const [result,setResult]=useState<{key:string;report:ActivityReport}>();
  const [groupBy,setGroupBy]=useState<GroupBy>('none');
  const [error,setError]=useState(''),[refreshing,setLoading]=useState(true),[table,setTable]=useState(false);
  const boundaries=useMemo(()=>yearBoundaries(year),[year]);
  const today=new Date(now.getFullYear(),now.getMonth(),now.getDate()).getTime();
  const [selected,setSelected]=useState(today),[focused,setFocused]=useState(today);
  const grid=useRef<HTMLDivElement>(null),heading=useRef<HTMLHeadingElement>(null);
  const key=JSON.stringify([space,scope,year,groupBy]);
  const report=result?.key===key?result.report:undefined;
  const loading=refreshing&&!report;
  const devices=report?.devices;
  const days=report?.days||boundaries.slice(0,-1).map((from_ms,i)=>({from_ms,to_ms:boundaries[i+1],total_tokens:null,complete:false,turns:0}));
  const elapsed=days.filter(day=>day.from_ms<=today);
  const locale=currentLocale();

  const compact=new Intl.NumberFormat(locale,{notation:'compact',maximumFractionDigits:2});
  const number=(n:number|null)=>n==null?'—':n.toLocaleString(locale);
  const dateLabel=(at:number)=>new Date(at).toLocaleDateString(locale,{year:'numeric',month:'long',day:'numeric'});
  const status=(complete:boolean)=>complete?uiText('complete'):uiText('partial');
  useEffect(()=>{heading.current?.focus()},[]);
  useEffect(()=>{
    let active=true;setLoading(true);setError('');
    void readTokenActivity(api,space,scope,boundaries,groupBy).then(report=>{if(active)setResult({key,report})}).catch(error=>{if(active)setError(String(error))}).finally(()=>{if(active)setLoading(false)});
    return ()=>{active=false};
  },[api,space,scope,boundaries,revision,groupBy]);
  useEffect(()=>{
    const selected=year===currentYear?today:boundaries[boundaries.length-2];
    setSelected(selected);setFocused(selected);
  },[year]);
  useEffect(()=>{
    const scroll=grid.current?.closest<HTMLElement>('.token-calendar-scroll');
    if(!scroll||loading)return;
    const reveal=()=>{
      const target=grid.current?.querySelector<HTMLElement>('[data-selected=true]');
      if(!target)return;
      const a=target.getBoundingClientRect(),b=scroll.getBoundingClientRect();
      if(a.left<b.left||a.right>b.right)scroll.scrollLeft+=a.left-b.left-scroll.clientWidth/2+a.width/2;
    };
    const observer=new ResizeObserver(reveal);observer.observe(scroll);reveal();
    return ()=>observer.disconnect();
  },[selected,loading,table]);
  const day=days.find(day=>day.from_ms===selected);
  const known=elapsed.filter(day=>day.total_tokens!=null);
  const complete=Boolean(devices?.length)&&elapsed.every(day=>day.complete);
  const total=known.length?known.reduce((n,day)=>n+day.total_tokens!,0):null;
  const peak=known.length?Math.max(...known.map(day=>day.total_tokens!)):null;
  const activeDays=known.length?known.filter(day=>day.total_tokens!>0).length:null;
  const unavailable=devices?.filter(device=>!device.report).length||0;
  const firstWeekday=new Date(year,0,1).getDay();
  const weeks=Math.ceil((days.length+firstWeekday)/7);
  const months=Array.from({length:12},(_,month)=>{
    const at=new Date(year,month,1).getTime(),index=boundaries.indexOf(at);
    return {label:new Date(at).toLocaleDateString(locale,{month:'short'}),column:Math.floor((index+firstWeekday)/7)+1};
  });
  function level(tokens:number|null){return tokens==null?-1:tokens===0?0:Math.max(1,Math.ceil(tokens/(peak||1)*4))}
  function navigate(event:React.KeyboardEvent<HTMLDivElement>){
    if(event.altKey||event.ctrlKey||event.metaKey||event.shiftKey||!['ArrowLeft','ArrowRight','ArrowUp','ArrowDown'].includes(event.key))return;
    const origin=event.target as HTMLElement;if(!origin.matches('button[data-day]'))return;
    const rect=origin.getBoundingClientRect();
    const horizontal=event.key==='ArrowLeft'||event.key==='ArrowRight',forward=event.key==='ArrowRight'||event.key==='ArrowDown';
    const candidates=Array.from(event.currentTarget.querySelectorAll<HTMLButtonElement>('button[data-day]:not(:disabled)')).filter(button=>button!==origin).map(button=>{
      const r=button.getBoundingClientRect();
      const gap=horizontal?(forward?r.left-rect.right:rect.left-r.right):(forward?r.top-rect.bottom:rect.top-r.bottom);
      const overlap=horizontal?r.bottom>rect.top&&r.top<rect.bottom:r.right>rect.left&&r.left<rect.right;
      const offset=horizontal?Math.abs(r.top-rect.top):Math.abs(r.left-rect.left);
      return {button,gap,overlap,score:gap+offset*2};
    }).filter(item=>item.gap>=-1).sort((a,b)=>Number(b.overlap)-Number(a.overlap)||a.score-b.score);
    const next=candidates[0]?.button;if(!next)return;
    event.preventDefault();setFocused(Number(next.dataset.day));next.focus();next.scrollIntoView({block:'nearest',inline:'nearest'});
  }
  const noActivity=!loading&&complete&&total===0;
  return <main className="token-page">
    <header className="token-heading">
      <button className="settings-button token-back" onClick={back} aria-label={uiText('backToBoard')}><ArrowLeft size={18}/></button>
      <h1 ref={heading} tabIndex={-1}>{uiText('tokenStatistics')}</h1>
      <div className="token-filters"><ChoicePicker hideLabel label={uiText('project')} value={scope} onChange={onScope} items={[{value:'ALL',label:uiText('allProjects')},...projects.map(p=>({value:p.id,label:p.name+(workspaceRef(p.id).hostId?' · '+(p.deviceName||workspaceRef(p.id).hostId.slice(0,8)):'' )}))]}/>
      <div className="token-year"><button aria-label={uiText('previousYear')} onClick={()=>setYear(year-1)}><ChevronLeft size={15}/></button>
      <ChoicePicker hideLabel label={uiText('year')} value={String(year)} onChange={value=>setYear(Number(value))} items={Array.from({length:Math.max(6,currentYear-year+1)},(_,i)=>({value:String(currentYear-i),label:String(currentYear-i)}))}/>
      <button aria-label={uiText('nextYear')} disabled={year>=currentYear} onClick={()=>setYear(year+1)}><ChevronRight size={15}/></button></div>
      <button className="settings-button token-refresh" disabled={refreshing} onClick={()=>setRevision(value=>value+1)} aria-label={uiText('refreshStatistics')}><RefreshCw size={15}/></button></div>
    </header>
    <div className="token-content" aria-busy={loading}>
      <dl className="token-summary">{[[uiText('totalTokens'),total],[uiText('activeDays'),activeDays],[uiText('peakDay'),peak]].map(([label,value])=><div key={label}><dt>{label}</dt><dd title={number(value as number|null)}>{loading?<span className="token-skeleton"/>:value==null?'—':compact.format(value as number)}{!loading&&!complete&&value!=null&&<span className="token-partial" title={uiText('partialStatistics')}>*</span>}</dd></div>)}</dl>
      <section className="token-panel" aria-labelledby="token-activity-title">
        <div className="token-section-heading"><h2 id="token-activity-title">{uiText('tokenActivity')}</h2><div className="token-panel-actions"><ChoicePicker hideLabel label={uiText('groupBy')} value={groupBy} onChange={setGroupBy} items={[{value:'none',label:uiText('noGrouping')},{value:'agent',label:uiText('agentLabel')},{value:'model',label:uiText('modelLabel')}]}/>{!loading&&!complete&&devices&&<span className="token-badge">{uiText('partial')}</span>}<button className="token-text-button" aria-pressed={table} onClick={()=>setTable(!table)}>{table?uiText('calendar'):uiText('dailyData')}</button></div></div>
        {error&&<div className="token-error" role="alert"><span>{uiText('statisticsUnavailable')}</span><button className="settings-button" onClick={()=>setRevision(value=>value+1)}>{uiText('retry')}</button><details><summary>{uiText('details')}</summary>{error}</details></div>}
        {!table?<div className="token-calendar-scroll">
          <div className="token-calendar" style={{'--weeks':weeks} as React.CSSProperties}>
            <div className="token-months">{months.map(month=><span key={month.label} style={{gridColumn:month.column}}>{month.label}</span>)}</div>
            <div className="token-weekdays" aria-hidden="true">{[1,3,5].map(weekday=><span key={weekday} style={{gridRow:weekday+1}}>{new Date(2026,10,1+weekday).toLocaleDateString(locale,{weekday:'short'})}</span>)}</div>
            <Tooltip.Provider delay={180}><div ref={grid} className="token-grid" role="grid" aria-label={uiText('dailyTokenActivity')} onKeyDown={navigate}>
              {Array.from({length:7},(_,weekday)=><div role="row" key={weekday} className="token-grid-row">
                {Array.from({length:weeks},(_,week)=>{
                  const item=days[week*7+weekday-firstWeekday];
                  if(!item)return <span role="gridcell" key={week}/>;
                  const future=item.from_ms>today,selected=item.from_ms===day?.from_ms;
                  const label=dateLabel(item.from_ms)+' · '+number(item.total_tokens)+' '+uiText('metricTokens')+' · '+status(item.complete);
                  return <div role="gridcell" aria-selected={selected} key={week}><Tooltip.Root><Tooltip.Trigger render={<button type="button"/>} className="token-day" data-day={item.from_ms} data-level={loading?'loading':level(item.total_tokens)} data-partial={!loading&&!future&&!item.complete} data-selected={selected} data-future={future} disabled={future||loading||(!report&&!!error)} tabIndex={item.from_ms===focused?0:-1} aria-label={label} onFocus={()=>setFocused(item.from_ms)} onClick={()=>setSelected(item.from_ms)}/><Tooltip.Portal container={document.querySelector('.workspace-app')}><Tooltip.Positioner sideOffset={8} data-slot="token-tooltip-positioner"><Tooltip.Popup className="token-tooltip">{dateLabel(item.from_ms)}<strong>{number(item.total_tokens)} {uiText('metricTokens')}</strong>{!item.complete&&<span>{uiText('partial')}</span>}</Tooltip.Popup></Tooltip.Positioner></Tooltip.Portal></Tooltip.Root></div>;
                })}
              </div>)}
            </div></Tooltip.Provider>
          </div>
        </div>:<div className="token-table-scroll"><table className="token-table"><thead><tr><th>{uiText('date')}</th><th>{uiText('metricTokens')}</th><th>{uiText('turns')}</th><th>{uiText('coverage')}</th></tr></thead><tbody>{[...elapsed].reverse().map(item=><tr key={item.from_ms}><th scope="row"><button onClick={()=>{setSelected(item.from_ms);setFocused(item.from_ms);setTable(false)}}>{dateLabel(item.from_ms)}</button></th><td>{loading?'—':number(item.total_tokens)}</td><td>{loading||!devices?.some(d=>d.report)?'—':item.turns}</td><td>{loading?'—':status(item.complete)}</td></tr>)}</tbody></table></div>}
        <div className="token-legend"><span>{uiText('less')}</span>{[0,1,2,3,4].map(level=><i data-level={level} key={level}/>)}<span>{uiText('more')}</span><i className="token-unknown"/><span>{uiText('partialLabel')}</span></div>
        {groupBy!=='none'&&<div className="token-group-table token-table-scroll" tabIndex={0} role="region" aria-label={uiText('tokenBreakdown')}><table className="token-table"><thead><tr><th scope="col">{groupBy==='agent'?uiText('agentLabel'):uiText('modelLabel')}</th><th scope="col">{uiText('yearTokens')}</th><th scope="col">{uiText('selectedDay')}</th></tr></thead><tbody>{report?.groups.map(group=>{
          const elapsed=group.days.filter(day=>day.from_ms<=today),known=elapsed.filter(day=>day.total_tokens!=null);
          const total=known.length?known.reduce((n,day)=>n+day.total_tokens!,0):null;
          const day=group.days.find(day=>day.from_ms===selected);
          return <tr key={group.id}><th scope="row">{group.label||uiText('unknown')}</th><td>{number(total)}{!elapsed.every(day=>day.complete)&&' *'}</td><td>{number(day?.total_tokens??null)}{day&&!day.complete&&' *'}</td></tr>;
        })}{!loading&&!report?.groups.length&&<tr><td colSpan={3}>{uiText('noActivity')}</td></tr>}</tbody></table></div>}
        <section className="token-day-detail" aria-label={uiText('selectedDay')}>
          <div className="token-detail-title"><h2>{dateLabel(selected)}</h2><strong>{loading?'—':number(day?.total_tokens??null)} <small>{uiText('metricTokens')}</small></strong></div>
          <div className="token-detail-meta">{loading?<span className="token-skeleton"/>:<><span>{devices?.some(d=>d.report)?day?.turns:'—'} {uiText('turnsUnit')}</span><span className={day?.complete?'token-complete':'token-incomplete'}>{day?.complete&&<Check size={14}/>} {status(Boolean(day?.complete))}</span>{noActivity&&<span>{uiText('noActivity')}</span>}</>}</div>
          {devices&&<div className="token-devices">{devices.map(device=>{
            const reading=device.report?.days.find(d=>d.from_ms===selected);
            return <div className="token-device" key={device.id}><Monitor size={14}/><span>{device.name||uiText('thisDevice')}</span><strong>{number(reading?.total_tokens??null)}</strong><small>{device.error?uiText('unavailable'):status(Boolean(reading?.complete))}</small></div>;
          })}</div>}
        </section>
      </section>
      {unavailable>0&&<div className="token-unavailable" role="status"><span>{unavailable} {uiText('unavailableDevices')}</span><button className="settings-button" disabled={refreshing} onClick={()=>setRevision(value=>value+1)}>{uiText('retry')}</button></div>}
    </div>
  </main>;
}
