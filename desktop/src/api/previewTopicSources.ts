import type {TopicSource,SourceSummary} from '../features/topics/TopicSources';
export function previewSources():TopicSource[]{return [
 {id:'github:261',item_id:'demo-github',platform:'github',label:'cala #261',open_url:'https://github.com/kafkalm/cala/issues/261',excerpt:'导出的 PDF 中，中文字符变成了方框。',evidence_count:3},
 {id:'feishu:feedback',item_id:'demo-feishu',platform:'feishu',label:'设计反馈群',excerpt:'预览正常，下载后字体就丢失了。',evidence_count:1},
 {id:'slack:feedback',item_id:'demo-slack',platform:'slack',label:'#customer-feedback',excerpt:'Missing glyphs in the exported PDF.',evidence_count:1}
]}
export function sourceSummary(items:TopicSource[]):SourceSummary{return {primary:items[0]||null,target_count:items.length,evidence_count:items.reduce((n,s)=>n+s.evidence_count,0),platforms:[...new Set(items.map(s=>s.platform))]}}
