import type {Topic} from '../topics/topic';
import {receiptText,type ChatEntry,type SessionReply} from './transcript';
import type {SessionRequestData} from './SessionRequest';
export const previewQuestion:SessionRequestData={id:'preview-question',interaction:{kind:'question',blocking:true,questions:[{id:'platforms',text:'这次优先验证哪些平台？',mode:'multiple',allow_text:true,secret:false,options:[{id:'desktop',label:'桌面 App'},{id:'web',label:'Web 预览'}]}]}};
export const PREVIEW_SESSION_ID='session-walkthrough';
export const previewSession:Topic={id:PREVIEW_SESSION_ID,type:'TOPIC',column:'HITL',project:'cala',title:'Session 示例',summaryKey:'spaceQueued',timestampKey:'timestamp5',sessions:[{id:'review',name:'优化看板 · 完整流程',status:'BLOCKED',progress:85,logs:[]}]};
const embeddedExample = [
 '## 交互方案',
 '```mermaid',
 'flowchart TD',
 '  A[打开看板] --> B[选择任务]',
 '  B --> C[查看 Session]',
 '  C --> D{需要产品决策?}',
 '  D -->|是| E[用户选择方案]',
 '  D -->|否| F[Agent 继续执行]',
 '  E --> F',
 '  class A,B,C working',
 '  class D,E attention',
 '  class F done',
 '```',
 '',
 '```markdown',
 '### 验证摘要',
 '| 检查 | 结果 |',
 '| --- | --- |',
 '| 键盘操作 | 通过 |',
 '| 浅色 / 深色 | 通过 |',
 '',
 '- [x] 复用现有玻璃样式',
 '- [x] 保持卡片尺寸稳定',
 '```'
].join('\n');
export function previewSessionEntries(decision?:SessionReply|null):ChatEntry[]{return [
 {id:'prompt',kind:'user',text:'优化看板的布局，保持现有玻璃风格。完成后给我看预览和代码变更。'},
 {id:'reply',kind:'assistant',text:'我会先检查布局和现有组件，完成修改后，确认需要优先验证的平台。'},
 {id:'plan',kind:'plan',text:'',steps:[{step:'检查布局与现有组件',status:'completed'},{step:'生成预览并验证变更',status:'completed'},{step:'确认验证平台',status:decision?'completed':'pending'}]},
 {id:'read',kind:'activity',title:'检查 Workspace.tsx 与共享样式',status:'completed',text:'src/pages/Workspace.tsx\nsrc/styles/materials.css\n复用现有玻璃容器、卡片与操作按钮。'},
 {id:'test',kind:'activity',title:'运行布局与交互测试',status:'completed',text:'✓ 键盘 Tab 顺序\n✓ 添加任务\n✓ 浅色 / 深色\n✓ 窄屏布局\n\n4 passed · 0 failed'},
 {id:'result',kind:'assistant',text:'已统一间距，卡片标题与操作按钮共用同一条对齐线。\n\n```tsx\n<section className="topic-card">\n  <TopicTitle />\n  <AddTaskButton />\n</section>\n```\n\n下面是界面截图和代码变更。'},
 {id:'embedded',kind:'assistant',text:embeddedExample},
 {id:'image',kind:'image',text:'Cala 界面预览示例',title:'workspace-preview.png',src:'./approved-board-web.png'},
 {id:'diff',kind:'diff',text:'',files:[{path:'src/pages/Workspace.tsx',diff:'diff --git a/src/pages/Workspace.tsx b/src/pages/Workspace.tsx\n--- a/src/pages/Workspace.tsx\n+++ b/src/pages/Workspace.tsx\n@@ -12,3 +12,3 @@\n-<section className="space-y-8">\n+<section className="topic-card">\n   <TopicTitle />\n   <AddTaskButton />'},{path:'src/styles/materials.css',diff:'diff --git a/src/styles/materials.css b/src/styles/materials.css\n--- a/src/styles/materials.css\n+++ b/src/styles/materials.css\n@@ -20,2 +20,5 @@\n .topic-card {\n+  display: grid;\n+  gap: 16px;\n+  padding: 24px;\n }'}]},
 {id:'report',kind:'file',title:'verification.md',text:'# 验证结果\n\n| 检查 | 结果 |\n| --- | --- |\n| 键盘操作 | 通过 |\n| 添加任务 | 通过 |\n| 浅色 / 深色 | 通过 |\n| 窄屏布局 | 通过 |\n\n这是预览演示，没有修改真实仓库。'},
 ...(decision?[{id:'receipt',kind:'receipt' as const,status:'answered',text:receiptText(previewQuestion.interaction,decision)}, {id:'after',kind:'assistant' as const,text:'已收到，我会按所选平台继续验证。'}]:[])
]}
