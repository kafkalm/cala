const {BrowserWindow}=require('electron');
const labels={
  starting:'正在请求飞书授权…',scan:'用飞书扫描二维码，在手机上确认授权',
  configure:'正在配置权限、事件和卡片回调…',connecting:'正在连接机器人…',
  connected:'已连接。将机器人加入项目群，即可绑定 Project。',
  external:'此 Host 已配置独立飞书连接器。'
};
const escape=s=>String(s).replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;');
function page(state){
  let qr='';
  if(state.phase==='scan'){
    const n=state.size;
    if(!Number.isInteger(n)||n<21||n>177||state.qr?.length!==n*n||/[^01]/.test(state.qr))throw Error('无效二维码');
    let d='';
    for(let i=0;i<n*n;i++)if(state.qr[i]==='1')d+='M'+(i%n)+' '+Math.floor(i/n)+'h1v1h-1z';
    qr='<svg role="img" aria-label="飞书授权二维码" viewBox="-4 -4 '+(n+8)+' '+(n+8)+'" shape-rendering="crispEdges"><path fill="white" d="M-4 -4h'+(n+8)+'v'+(n+8)+'h-'+(n+8)+'z"/><path d="'+d+'"/></svg>';
  }
  const message=state.phase==='error'?(state.message+'。关闭窗口后可重新连接。'):labels[state.phase]||'正在连接…';
  return '<!doctype html><html lang="zh-CN"><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="default-src \'none\'; style-src \'unsafe-inline\'"><style>body{font:16px system-ui;text-align:center;margin:28px;color:CanvasText;background:Canvas;color-scheme:light dark}svg{width:min(100%,320px);display:block;margin:16px auto}p{line-height:1.6}</style><h2>连接飞书</h2>'+qr+'<p role="status">'+escape(message)+'</p></html>';
}
const windows=new Map();
async function connect(parent,api,account='default'){
  const active=windows.get(account);
  if(active&&!active.isDestroyed()){active.focus();return}
  const win=new BrowserWindow({title:'连接飞书',width:425,height:495,parent:parent||undefined,autoHideMenuBar:true,webPreferences:{sandbox:true,contextIsolation:true,nodeIntegration:false}});
  windows.set(account,win);
  win.once('closed',()=>windows.delete(account));
  let last='';
  async function render(state){
    const html=page(state);
    if(!win.isDestroyed()&&html!==last){last=html;await win.loadURL('data:text/html;charset=utf-8,'+encodeURIComponent(html))}
  }
  try{
    await render({phase:'starting'});
    let state=await api('/v1/connectors/feishu/setup','POST',{});
    while(!win.isDestroyed()){
      await render(state);
      if(['connected','error','external'].includes(state.phase))return;
      await new Promise(r=>setTimeout(r,900));
      if(!win.isDestroyed())state=await api('/v1/connectors/feishu/setup');
    }
  }catch(e){if(!win.isDestroyed())await render({phase:'error',message:e.message})}
}
module.exports={connect,page};
