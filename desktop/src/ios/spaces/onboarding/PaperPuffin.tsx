import {useId} from 'react';

export function PaperPuffin(){
  const id=useId();
  const paint=(name:string)=>'url(#'+id+name+')';
  return <g transform="translate(57 193) scale(.92)">
    <defs>
      <linearGradient id={id+'paper'} x2=".35" y2="1">
        <stop stopColor="#fffefb"/><stop offset=".52" stopColor="#f4f1ee"/><stop offset="1" stopColor="#dedad7"/>
      </linearGradient>
      <linearGradient id={id+'wing'} x1=".15" y1="1" x2=".78" y2="0">
        <stop stopColor="#dcd7d3"/><stop offset=".44" stopColor="#efebe8"/><stop offset=".88" stopColor="#e4e0dc"/><stop offset="1" stopColor="#faf9f7"/>
      </linearGradient>
      <linearGradient id={id+'silver'} x2=".45" y2="1">
        <stop stopColor="#eeebe8"/><stop offset=".62" stopColor="#d8d4d1"/><stop offset="1" stopColor="#a7a29f"/>
      </linearGradient>
      <linearGradient id={id+'breast'} x1=".65" y1=".23" x2=".82" y2="1">
        <stop stopColor="#ccc6c1"/><stop offset=".24" stopColor="#eae6e2"/><stop offset=".76" stopColor="#dedad6"/><stop offset="1" stopColor="#c2beba"/>
      </linearGradient>
      <linearGradient id={id+'crease'} x2="0" y2="1">
        <stop stopColor="#948c85"/><stop offset="1" stopColor="#e3ded9" stopOpacity="0"/>
      </linearGradient>
      <linearGradient id={id+'mint'} x2=".34" y2="1">
        <stop stopColor="#bce8da"/><stop offset=".6" stopColor="#8ed4c0"/><stop offset="1" stopColor="#53b19d"/>
      </linearGradient>
    </defs>
    <g className="puffin-arrive">
      <ellipse className="puffin-shadow" cx="138" cy="218" rx="118" ry="16"/>
      <g className="puffin-flight">
        <g className="puffin-paper" strokeLinejoin="round" stroke="#aaa19a" strokeOpacity=".3" strokeWidth=".7">
          {/* Each folded wing turns about its own local x-axis. */}
          <g transform="translate(128 124) rotate(-14)">
            <g className="puffin-far">
              <path fill={paint('silver')} d="M-51 -112L20 -50L46 0H0L-35 -60Z"/>
              <path fill="#fff" opacity=".24" d="M-51 -112L20 -50L46 0L17 -48Z"/>
            </g>
          </g>
          <g className="puffin-tail">
            <path fill={paint('wing')} d="M35 171L117 163L86 190Z"/>
            <path fill={paint('silver')} d="M61 197L93 186L75 182Z"/>
          </g>
          <path fill={paint('breast')} d="M67 187L108 141L128 122L166 109L201 129Q194 166 137 189Q108 192 67 187Z"/>
          <path fill={paint('paper')} d="M58 201L101 144L114 157Z"/>
          <path fill={paint('paper')} d="M150 116L181 84Q205 80 220 98L213 121L196 136Z"/>
          <path fill={paint('silver')} d="M149 118Q171 53 216 91L220 98Q197 77 179 92Z"/>
          <path fill={paint('silver')} d="M201 82Q181 77 174 67Q173 77 182 80Q188 76 201 82Z"/>
          <path fill={paint('silver')} d="M205 83Q196 71 180 69L194 78Z"/>
          <circle cx="200" cy="103" r="4.2" fill="#716d6c" stroke="#fff" strokeOpacity=".9"/>
          <circle cx="201" cy="102" r="1.1" fill="#fff" stroke="none"/>
          <path fill={paint('mint')} d="M151 118Q187 134 201 132Q190 148 180 151L183 140Z"/>
          <path fill={paint('mint')} d="M201 132L183 140L180 151L194 146L192 154Q200 144 201 132Z"/>
          <g transform="translate(234 121)">
            <g className="puffin-list">
              <rect x="-27" y="6" width="54" height="57" rx="2.5" fill={paint('paper')}/>
              <path fill="#bcb7b2" d="M-1 -2H2L2.5 9H-2Z"/>
              <g fill="none" strokeLinecap="round" strokeOpacity="1">
                <path d="M-18 27H1M-18 44H0" stroke="#c6c2bf" strokeWidth="2"/>
                <g stroke="#54bfa7" strokeWidth="3" strokeLinejoin="round">
                  <path className="puffin-tick" pathLength="1" d="M9 27L13 31L20 22"/>
                  <path className="puffin-tick" pathLength="1" d="M9 44L13 48L20 39"/>
                </g>
              </g>
            </g>
          </g>
          <path fill="#9b9591" d="M216 107Q230 111 238 122L213 121Z"/>
          <path fill={paint('silver')} d="M220 98Q234 108 238 122Q229 114 215 110Z"/>
          <g transform="translate(113 157) rotate(-13.65)">
            <path fill={paint('crease')} opacity=".5" stroke="none" d="M0 0H72L-22 14Z"/>
            <g className="puffin-near">
              <path fill={paint('wing')} d="M-61 -99L22 -61L72 0H0L-20 -18Z"/>
              <path fill="#fff" stroke="none" opacity=".84" d="M-61 -99L22 -61L72 0L21 -59Z"/>
              <path className="puffin-fold" fill="#c4bdb7" stroke="none" d="M-61 -99L21 -59L0 0Z"/>
            </g>
          </g>
        </g>
      </g>
    </g>
  </g>;
}
