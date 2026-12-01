export const button=(label,value)=>({tag:'button',text:{tag:'plain_text',content:label},value});
export function card(title,text,buttons=[]) {
  const elements=[{tag:'div',text:{tag:'plain_text',content:String(text).slice(0,7000)}}];
  for(let i=0;i<buttons.length;i+=4) elements.push({tag:'action',actions:buttons.slice(i,i+4)});
  return {header:{title:{tag:'plain_text',content:title.slice(0,100)}},elements};
}
export function approval(request) {
  const interaction=request.interaction;
  if(interaction?.kind==='question') {
    const questions=interaction.questions;
    if(questions.some(q=>q.secret))return card('私密问题','请在 Cala 中回答。');
    const lines=questions.map((q,i)=>[
      (questions.length>1?(i+1)+'. ':'')+q.text,
      ...q.options.map((o,j)=>'#'+(j+1)+' '+o.label+(o.description?' · '+o.description:''))
    ].join('\n'));
    const choices=questions.length===1 && questions[0].mode==='single' ? questions[0].options.map(o=>
      button(o.label,{op:'answer',id:request.id,response:{kind:'question',answers:[{question_id:questions[0].id,option_ids:[o.id]}]}})) : [];
    const instructions=['回复「回答 …」',questions.length>1?'每题一行':'',questions.some(q=>q.options.length)?'选项用 #1，多选用 #1 #2':''].filter(Boolean).join('，');
    const body=lines.join('\n\n')+'\n\n'+instructions+'。';
    return body.length>6000?card('问题详情较长','请在 Cala 查看完整问题。'):card('需要你回答',body,choices);
  }
  if(interaction?.kind==='approval') {
    const detail=JSON.stringify(interaction.detail,null,2);
    if(detail.length>6000)return card('请求详情较长','请在 Cala 查看完整请求后应答。');
    return card('请求审批',detail,interaction.actions.map(a=>button(a.label,{op:'answer',id:request.id,response:{kind:'approval',action_id:a.id}})));
  }
  const {method,params:p,id}=request;
  const choice=(label,response)=>button(label,{op:'answer',id,response});
  let buttons=[];
  if(method==='acp/requestApproval') buttons=(p.options||[]).filter(o=>['allow_once','reject_once'].includes(o.kind))
    .map(o=>choice(o.name,{option_id:o.optionId}));
  else if(method==='item/permissions/requestApproval') buttons=[
    choice('允许本轮所列权限',{permissions:p.permissions,scope:'turn'}),choice('拒绝',{permissions:{},scope:'turn'})];
  else if(method.endsWith('requestApproval')) buttons=['accept','decline'].filter(d=>!p.availableDecisions || p.availableDecisions.includes(d))
    .map(d=>choice(d==='accept'?'允许一次':'拒绝',{decision:d}));
  const detail=JSON.stringify(p,null,2);
  // Keep the entire scope visible before offering an approval.
  if(detail.length>6000) return card('请求详情较长','请在 Cala 查看完整请求后应答。');
  const instructions=buttons.length?'':'\n回复此卡：@机器人 回答 <答案>。多个问题请发送 answers 对象的 JSON。';
  return card('需要你决定',detail+instructions,buttons);
}
export function answerText(r,text) {
  if(r.interaction?.kind==='question'){
    const qs=r.interaction.questions;
    if(qs.some(q=>q.secret))throw Error('私密问题请在 Cala 中回答');
    const lines=qs.length===1?[text.trim()]:text.trim().split(/\r?\n/);
    if(lines.length!==qs.length)throw Error('请按题目顺序每题回答一行');
    const answers=qs.map((q,i)=>{
      const value=lines[i].trim();
      if(q.options.length && /^#\d+(?:\s+#\d+)*$/.test(value)){
        const option_ids=value.split(/\s+/).map(n=>{
          const option=q.options[Number(n.slice(1))-1];
          if(!option)throw Error('选项编号无效');
          return option.id;
        });
        return {question_id:q.id,option_ids};
      }
      if(!value || !q.allow_text)throw Error('请填写答案或使用选项编号');
      return {question_id:q.id,text:value};
    });
    return {kind:'question',answers};
  }
  const qs=r.params.questions || r.params.input?.questions;
  if(!Array.isArray(qs)||!qs.length) throw Error('请使用审批卡按钮');
  if(qs.length>1) return {answers:JSON.parse(text)};
  return {answers:r.method==='claude/question'?{[qs[0].question]:text}:{[qs[0].id]:{answers:[text]}}};
}
export function phase(tasks) {
  const states=tasks.map(t=>t.status);
  if(states.some(s=>['waiting_for_approval','needs_input'].includes(s)))return '待我处理';
  if(states.includes('running'))return '进行中';
  if(states.some(s=>['failed','interrupted'].includes(s)))return '待跟进';
  return states.length&&states.every(s=>s==='completed')?'已完成':'待开始';
}
