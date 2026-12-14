import React,{useState} from 'react';

// Only the number changes. The enclosing tab or progress control keeps its focus.
export function RollingCount({value,className}:{value:number;className:string}){
  const [reading,setReading]=useState({from:value,to:value});
  if(reading.to!==value)setReading({from:reading.to,to:value});
  return <span className={'rolling-count '+className} key={value}
    data-from={reading.from===value?undefined:reading.from} data-down={reading.from>value||undefined}>
    <span>{value}</span>
  </span>;
}
