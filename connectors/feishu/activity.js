const reads={search:'搜索会话',history:'读取会话历史',changes:'查看改动',files:'读取文件',
  sessions:'查看会话',board:'查看看板',race:'查看竞赛',requests:'查看待处理项'};
const tools={commandExecution:'执行命令',fileChange:'修改文件',webSearch:'搜索网页',imageGeneration:'生成图片',
  read:'读取文件',edit:'编辑文件',search:'搜索',execute:'执行命令',tool:'工具调用'};

const name=item=>tools[item.text]||item.text;
export function currentStep({step,activity}){
  const active=activity?.items.findLast(item=>item.state==='running');
  return active?'正在调用 '+name(active):step||'处理中';
}

function describe(item,finished){
  switch(item.kind){
    case 'tool':{
      const status=item.state==='failed'?'失败':item.state==='done'?'完成':finished?'未完成':'执行中';
      return name(item)+' · '+status;
    }
    case 'read':return reads[item.text]||item.text;
    case 'approval':return '审批 · '+item.text;
    case 'answer':return '回答 · '+item.text;
    default:return item.text;
  }
}

// Prioritize the full answer and interactive fields over older steps.
export function withActivity(view,activity,finished=false){
  if(!activity?.items.length)return view;
  const {items,total}=activity;
  const lines=items.map((item,i)=>(total-items.length+i+1)+'. '+describe(item,finished).replace(/\s+/g,' '));
  let bytes=29000-Buffer.byteLength(JSON.stringify(view));
  let start=lines.length;
  while(start&& (bytes-=Buffer.byteLength(JSON.stringify(lines[start-1])))>=0)start--;
  if(start===lines.length)return view;
  const omitted=total-items.length+start;
  const content=(omitted?'已省略前 '+omitted+' 步\n':'')+lines.slice(start).join('\n');
  view.elements.push({tag:'collapsible_panel',expanded:false,header:{
    title:{tag:'plain_text',content:'执行过程 · '+total+' 步'},
    icon:{tag:'standard_icon',token:'down-small-ccm_outlined',size:'16px 16px'},icon_position:'right',icon_expanded_angle:-180
  },elements:[{tag:'div',text:{tag:'plain_text',content}}]});
  return view;
}
