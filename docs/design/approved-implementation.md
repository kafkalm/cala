# 已确认设计与当前实现

更新：2026-11-30。桌面加载与 Web 预览使用同一份构建；入口为 `workspace/preview.html`。

| 页面／组件 | 定稿 | 实现 |
| --- | --- | --- |
| Duo 底部 Go To | [agy 分层面板](proposals/duo-outer-navigation/go-to-input-agy.png) | 搜索胶囊贴近键盘，结果和新建 Topic 在上方独立卡片。 |
| 连续侧栏／顶栏、Quiet Tide 材质 | [全局](references/quiet-tide-approved.png) | `materials.css`，背景只承托界面；手写 Cala，正文等宽 |
| 三阶段整列玻璃 | [B 版](references/kanban-approved.png) | `TopicBoard.tsx`；蓝紫 Working、暖橙 Needs You、绿色 Done |
| Topic／Task 卡片 | [卡片](references/topic-cards-approved.png) | 所有 Topic 复用折叠卡片，Task 状态、打开 Session、添加 Task；移除旧 Demo 大卡分支 |
| Session 普通态 | [普通态](references/session-approved.png) | `SessionPage.tsx`；覆盖而非挤压看板，Topic／Task 标题、气泡、执行记录、审批、输入区 |
| Session 展开态 | [展开态](references/session-expanded-approved.png) | 同一 Session 扩至内容区；可调宽度，Electron 原生 WebView、Markdown 文件阅读 |
| 新建 Topic／多 Agent | [单 Agent](references/topic-create-approved.png)、[多 Agent](references/topic-multi-agent-approved.png) | 单 prompt 自动取标题，Create 调用 start；设备、项目、模型、Worktree、Commander／Worker |
| 新建 Task | [参考](references/task-create-reference.png) | 单 prompt＋共用 Agent 选择器；真实 Host 创建后 run，进入对应 Session |
| 新建 Project／Project 设置 | [表单](references/project-forms-approved.png)、[分级设置](concepts/space-project-v2.png) | 新建选择本机目录、Agent／模型／Worktree；完整设置页维护默认配置与消息目标 |
| User 连接／Device | [定稿](references/user-device-approved.png) | `ConnectionsPage.tsx`、`DevicesPage.tsx`；分组玻璃列表、状态和实际配置操作 |
| Space 设置 | [定稿](concepts/space-project-v2.png) | 独立设置页面，名称／图标、全部或部分继承连接；无默认 Agent |
| 分组／表情／指标 | 之前通过的功能设计 | 共用玻璃弹窗／Base UI 浮层，保留拖动和右键分组、表情搜索、指标开关 |

## 以较晚确认的决定为准

- 保留岛屿背后的原版太阳／月亮切换；底部只保留设置，语言和主题在 General。
- Topic 在看板组织；一个 Task 对应一个 Session。没有 Topic 级 Session 切换器。
- 不实现设计草图中的无操作装饰、重复辅助说明、草稿或 Create and Start 按钮。
- 实际字段与状态使用已有 API。模型列表由当前设备提供，不照抄概念稿中的模型名称。
- 概念稿中的计时器、示例文件、Token 数值是示例内容，不能伪装成真实任务产物／遥测。没有数据时保留空值；真实内容在 Session 展示。
- Web 演示数据与 Host 分离。浏览器预览不能提供 Electron 原生浏览器，会明确显示桌面端限制。

## 验证

- TypeScript 检查、双入口构建。
- Chrome + 隔离 Electron／Core：Topic 创建、单次 start 请求、多 Agent、远端设备／模型、嵌套 Escape、移动尺寸。
- 两端分组创建／表情、右键移动、新建 Space、指标选择、深色浮层。
- 两端 Topic 折叠、Session 打开后卡片宽度不变、展开／关闭、Markdown 文件读取。
- Electron WebView 实际导航到本机测试服务；无应用 iframe 替代实现。
- 新建 Project 实际保存默认 provider、model、Worktree；User／Device／Space 设置实际打开。

截图保存在 `workspace/approved-*-web.png` 与 `workspace/approved-*-desktop.png`。
