import {uiText} from '../../i18n';
import React,{useEffect,useRef} from 'react';
import {useVirtualizer} from '@tanstack/react-virtual';
import {Button} from '@base-ui/react/button';
import {LoaderCircle} from 'lucide-react';
export function RadarVirtualList<T extends {cursor:number}>({items,render,estimate=80,busy,error,more,load,label}:{items:T[];render:(item:T,index:number)=>React.ReactNode;estimate?:number;busy:boolean;error:string;more:boolean;load:()=>Promise<void>;label:string;}){
 const viewport=useRef<HTMLDivElement>(null);
 const virtual=useVirtualizer({count:items.length+(more||error?1:0),getScrollElement:()=>viewport.current,estimateSize:()=>estimate,overscan:5,getItemKey:index=>items[index]?.cursor??'loading'});
 const rows=virtual.getVirtualItems(),last=rows.at(-1)?.index??-1;
 useEffect(()=>{if(more&&!busy&&!error&&last>=items.length-5)void load()},[last,items.length,more,busy,error,load]);
 return <div ref={viewport} className="radar-scroll" tabIndex={0} aria-label={label} aria-busy={busy}>
 {!items.length&&!busy&&!error&&<div className="radar-empty">{uiText('noMatchingResults')}</div>}
 <div className="radar-virtual" role="list" style={{height:virtual.getTotalSize()}}>{rows.map(row=><div key={row.key} data-index={row.index} ref={virtual.measureElement} role={row.index<items.length?'listitem':undefined} className="radar-virtual-row" style={{transform:`translateY(${row.start}px)`}}>{row.index<items.length?render(items[row.index],row.index):<div className="radar-page-state">{error?<><span role="alert">{error}</span><Button onClick={()=>void load()}>{uiText('retry')}</Button></>:busy?<><LoaderCircle className="radar-spin" size={16}/><span className="sr-only">{uiText('loadingLabel')}</span><span className="radar-skeleton"/></>:null}</div>}</div>)}</div>
 </div>;
}
