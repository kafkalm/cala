// Only implemented handlers travel over the wire. A renderer without a
// decoder cannot keep a turn open, even on a two-way transport.
const methods=['send','receive','update','append','stop','context','publish'];
const paired=h=>typeof h?.show==='function'&&typeof h.decode==='function';
const encode=encodeURIComponent;

export class Channel {
  constructor(cala,state,platform,account){
    Object.assign(this,{cala,state,platform,account});
  }
  describe(conversation,enabled=()=>true){
    const {platform,account}=this;
    return {address:{platform,account,conversation},
      methods:methods.filter(k=>typeof this[k]==='function'&&enabled(k)),
      questions:Object.keys(this.questions||{}).filter(k=>paired(this.questions[k])&&enabled(k)),
      approval:paired(this.approval)&&enabled('approval')};
  }
  handler({interaction:q}){
    if(q.kind==='approval')return this.approval;
    return this.questions[q.questions.length===1?q.questions[0].mode||'text':'form'];
  }
  request(id,method){
    return this.cala('/v1/connectors/bot/'+encode(this.platform)+'/'+encode(this.account)+'/requests/'+encode(id),undefined,method);
  }
  async start(id,input){
    const {flow}=await this.cala('/v1/bot/send',input);
    const methods=input.channel?.methods;
    const outbound=methods?methods.includes('send'):!!this.send;
    this.state.advance(id,outbound?'running':'done',{flow,input:null,methods});
  }
  async poll(route,user){
    let streaming=false;
    for(const r of this.state.active()){
      if(r.phase==='received'){
        if(r.input)await this.start(r.id,r.input);
        else this.state.advance(r.id,'uncertain');
        continue;
      }
      const result=await this.request(r.id);
      if(result.context){
        const page=await this.context(r,user,result.context).catch(()=>({error:'无法读取原会话，请提供原文'}));
        await this.cala('/v1/connectors/bot/context/'+encode(result.context.read),page);
      }
      if(!result.pending){
        await this.send(r,result,route,user);
      }else if(result.request||result.state==='running'&&this.update&&(!r.methods||r.methods.includes('update'))){
        streaming ||= result.state==='running';
        try{
          if(result.request)await this.handler(result.request).show(r,result);
          else await this.update(r,result);
        }catch(err){console.error('Bot reply',r.id,err.message)}
      }
    }
    return streaming;
  }
}
