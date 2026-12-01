import mermaid from 'mermaid';
// Keep initialization and rendering in one queue so two diagrams cannot exchange themes.
let queue:Promise<unknown>=Promise.resolve();
export function render(id:string,source:string,dark:boolean):Promise<string>{
 const result=queue.then(async()=>{
  const ink=dark?'#e1e2ed':'#343747',line=dark?'#85899f':'#9598ae';
  mermaid.initialize({
   startOnLoad:false,htmlLabels:false,securityLevel:'strict',theme:'base',look:'classic',suppressErrorRendering:true,
   fontFamily:'ui-monospace, SFMono-Regular, monospace',
   flowchart:{curve:'monotoneY',nodeSpacing:28,rankSpacing:36,padding:14},
   sequence:{actorMargin:32,diagramMarginX:12,diagramMarginY:12,messageMargin:28},
   themeVariables:{darkMode:dark,background:dark?'#272934':'#fafbff',fontSize:'13px',
    primaryColor:dark?'#353443':'#f0eef9',primaryTextColor:ink,primaryBorderColor:dark?'#686579':'#c9c4dc',
    secondaryColor:dark?'#303d37':'#edf5ef',secondaryTextColor:ink,secondaryBorderColor:dark?'#607b6b':'#bfd3c6',
    tertiaryColor:dark?'#413a30':'#faf3e8',tertiaryTextColor:ink,tertiaryBorderColor:dark?'#8a7557':'#dbc9aa',
    lineColor:line,textColor:ink,edgeLabelBackground:dark?'#292b36':'#fafbff',
    clusterBkg:dark?'#2c2e3a':'#f5f5fa',clusterBorder:dark?'#474958':'#dcdde7',
    actorBkg:dark?'#353443':'#f0eef9',actorBorder:dark?'#686579':'#c9c4dc',actorTextColor:ink,
    actorLineColor:line,signalColor:line,signalTextColor:ink,noteBkgColor:dark?'#413a30':'#faf3e8',noteBorderColor:dark?'#8a7557':'#dbc9aa',noteTextColor:ink},
   themeCSS:'.node rect,.actor {rx:7px;ry:7px}.node rect,.node polygon,.node circle,.node path {stroke-width:1px}.flowchart-link {stroke-width:1.15px}.edgeLabel {font-size:11px}.cluster rect {rx:10px;ry:10px;stroke-width:1px}.label {font-weight:400}'
  });
  return (await mermaid.render(id,source)).svg;
 });queue=result.catch(()=>{});return result;
}
