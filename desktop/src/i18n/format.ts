import {currentLocale,type Locale} from './catalog.cjs';

// Board cards and live token counters share formatters across render passes.
function numberFormat(options:Intl.NumberFormatOptions) {
  let locale:Locale|undefined, formatter:Intl.NumberFormat;
  return (value:number)=>{
    const next=currentLocale();
    if(locale!==next){
      locale=next;
      formatter=new Intl.NumberFormat(next,options);
    }
    return formatter.format(value);
  };
}

export const compactNumber=numberFormat({notation:'compact',maximumFractionDigits:1});
export const rateNumber=numberFormat({maximumFractionDigits:1});
const usd = {
  style: 'currency', currency: 'USD', currencyDisplay: 'narrowSymbol',
  minimumFractionDigits: 2, maximumFractionDigits: 2,
} as const;
const dollars = numberFormat(usd);
const compactDollars = numberFormat({...usd, notation:'compact'});

export function formatCostEstimate(cost: number | null, compact = false) {
  if (cost == null) return undefined;
  if (cost > 0 && cost < 0.01) return '<' + dollars(0.01);
  return compact && cost >= 1000 ? compactDollars(cost) : dollars(cost);
}

const hours=numberFormat({style:'unit',unit:'hour',unitDisplay:'narrow'});
const minutes=numberFormat({style:'unit',unit:'minute',unitDisplay:'narrow'});
const seconds=numberFormat({style:'unit',unit:'second',unitDisplay:'narrow'});

export function duration(ms?:number|null){
  if(ms==null)return '—';
  const s=Math.floor(ms/1000),m=Math.floor(s/60),h=Math.floor(m/60);
  if(h)return hours(h)+' '+minutes(m%60);
  return m?minutes(m)+' '+seconds(s%60):seconds(s);
}
