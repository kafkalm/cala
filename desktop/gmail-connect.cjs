const {uiText}=require('./src/i18n/catalog.cjs');
const http=require('node:http');
async function connectGmail(api,openExternal){
  let expected,complete,fail;
  const callback=new Promise((resolve,reject)=>{complete=resolve;fail=reject});
  // Attach a handler immediately: cancellation can arrive while opening the browser.
  callback.catch(()=>{});
  const server=http.createServer((req,res)=>{
    const url=new URL(req.url,'http://127.0.0.1');
    if(url.pathname!='/callback'||!expected||url.searchParams.get('state')!==expected){res.writeHead(400);res.end(uiText('invalidCallback'));return}
    res.setHeader('Content-Type','text/plain; charset=utf-8');res.end(uiText('returnToCala'));
    const code=url.searchParams.get('code');
    if(!code)fail(Error(url.searchParams.get('error')||uiText('googleCancelled')));
    else complete({state:expected,code});
  });
  await new Promise((resolve,reject)=>{server.once('error',reject);server.listen(0,'127.0.0.1',resolve)});
  const timer=setTimeout(()=>fail(Error(uiText('googleExpired'))),600000);
  try{
    const redirect_uri='http://127.0.0.1:'+server.address().port+'/callback';
    const start=await api('/v1/connectors/gmail/start','POST',{redirect_uri});expected=start.state;
    await openExternal(start.authorization_url);
    return await api('/v1/connectors/gmail/finish','POST',await callback);
  }finally{clearTimeout(timer);server.close();server.closeAllConnections();}
}
module.exports={connectGmail};
