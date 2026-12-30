// Controls are keyed by position. Provider IDs and labels can contain punctuation.
const plain=content=>({tag:'plain_text',content});
const label=o=>o.description?o.label+' · '+o.description:o.label;
const checks=q=>q.mode==='multiple'&&q.options.length<=6;

export function questionForm(questions,submit){
  const fields=[];
  questions.forEach((q,i)=>{
    const multi=q.mode==='multiple';
    if(i)fields.push({tag:'hr'});
    // Card JSON 1.0 disallows a div directly inside a form.
    fields.push({tag:'markdown',content:(questions.length>1?(i+1)+'. ':'')+q.text});
    if(checks(q)){
      q.options.forEach((o,j)=>fields.push({tag:'checker',name:'pick'+i+'_'+j,
        text:plain(label(o)),checked:false,overall_checkable:true}));
    }else if(q.options.length){
      fields.push({tag:multi?'multi_select_static':'select_static',name:'pick'+i,width:'fill',
        required:!q.allow_text,placeholder:plain(multi?'多选':'单选'),
        options:q.options.map((o,j)=>({text:plain(label(o)),value:String(j)}))});
    }
    if(q.allow_text||!q.options.length){
      fields.push({tag:'input',name:'text'+i,input_type:'multiline_text',required:!q.options.length,
        placeholder:plain(q.options.length?'其他回答':'回答')});
    }
  });
  fields.push({...submit,name:'submit',type:'primary',action_type:'form_submit'});
  return {tag:'form',name:'question',elements:fields};
}

export function answerForm(request,values){
  const answers=request.interaction.questions.map((q,i)=>{
    const picked=values['pick'+i];
    const indices=checks(q)?q.options.flatMap((_,j)=>{
      const v=values['pick'+i+'_'+j];
      return v===true||v==='true'?[j]:[];
    }):picked==null||picked===''?[]:[].concat(picked);
    const ids=indices.map(j=>q.options[j]?.id);
    const text=values['text'+i]?.trim();
    const count=ids.length+(text?1:0);
    if(ids.some(id=>!id)||new Set(ids).size!==ids.length)throw Error('第 '+(i+1)+' 题选项无效');
    if(!count)throw Error('请回答第 '+(i+1)+' 题');
    if(q.mode!=='multiple'&&count>1)throw Error('第 '+(i+1)+' 题只能选一项或填写其他回答');
    return {question_id:q.id,...(ids.length&&{option_ids:ids}),...(text&&{text})};
  });
  return {kind:'question',answers};
}
