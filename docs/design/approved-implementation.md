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

## 2026-12-02 · Cala 手机工作区

沿用[已批准的 Codex 概念稿](references/cala-mobile-approved.png)。[补充设计参考](references/cala-mobile-navigation.png)呈现后续确认的项目列表、项目快速切换和横屏 Session。

- 底部保留 Needs You 和 Projects。Needs You 汇总当前 Space 的待处理请求，直接定位对应 Session 中的请求。Working 可展开查看进行中的任务。
- Projects 先列出项目及 Needs You / Working 的 Topic 数量。进入项目后切换三个阶段，点标题快速换项目，返回保留列表滚动。设置从列表右上角进入；项目归档在看板菜单中。
- 手机 Session 铺满页面，复用对话、审批、补充消息、停止及恢复操作。每个 Task 对应一个 Session，Context 数字表示已用百分比。
- Web 演示参数为 `workspace/preview.html?layout=mobile`。连接真实 Core 使用[手机配对入口](../api.md#手机浏览器工作区)。手机、桌面与演示共用前端构建。
- 视口按 [WebKit 公布的 iPhone Duo Safari 尺寸](https://webkit.org/blog/18486/webkit-features-for-safari-27-1/#viewport-sizes)验收。外屏 382×580–618 及 594×368–406，内屏 669×867–902 及 951×585–620，并覆盖分屏窗口 385×571–609。尺寸均为 CSS 像素。

**Web 与折叠布局**：Chrome 用 WebKit 公布的视口验证内外屏、横竖屏和分屏尺寸，并覆盖 320px。验证触摸操作、项目快切、浅深色、模拟安全区与 272px 键盘可视区、改尺寸时保留会话及草稿、返回保留项目列表滚动。

**Core 与桌面**：隔离 Core + 测试 Agent 验证设备配对及撤销、同一 Task 的多个待处理请求、审批、问答、派发、停止和恢复。Electron 验证三阶段看板、打开和关闭 Session、手机与 Core 两种邀请二维码。TypeScript、Core 构建、两份前端产物和 24 项现有桌面测试通过。

**待验收**：iPhone Duo 实机 Safari、系统键盘和公网 HTTPS 入口。


## 2026-12-02 · Duo 展开工作区

用户确认[展开设计](proposals/duo-expanded/concept-v1.png)后实现；替代此前展开内屏仍居中单列的方向。外屏保留手机导航，内屏按容器宽度恢复三列看板和会话／工具并排，较窄内屏使用导航抽屉。复用现有 TopicBoard、SessionPage、SessionTools 与数据层，触摸区域独立于布局宽度。

折叠保留 Session、草稿、文件标签及滚动位置；长标题与键盘弹起可同时使用。Web 与 Electron 共用产物已重建，24 项现有测试及真实 Core、Electron 和 Chrome 视口回归通过。完整检查与实际截图见[验收记录](proposals/duo-expanded/README.md#implementation-and-verification--2026-12-02)。尚未进行 Duo 实机 Safari 验收。

## 2026-12-02 · iOS App 入口

用户明确要求以已安装 App 验收后，新增轻量 UIKit/WKWebView 工程，内置原共享界面，原生层负责配对、钥匙串和网络连接。沿用已有配对与工作区设计。构建、连接层集成测试及配对页折叠/旋转已验证；完整 App UI 验收及模拟器初始化错误仍未完成。详见 [iOS 验收记录](../../ios/ACCEPTANCE.md)。


## 2026-12-03 · iOS App 交互验收

按用户授权补充 XCTest UI 测试。已验证 Needs You 直达 Session、审批完成、重启恢复连接、项目列表进入看板并派发任务，以及 Duo 实际折叠/展开和旋转时保持 Session 草稿。原生短键盘附件栏现在也参与 visualViewport 避让；共享桌面和浏览器构建同步生成。完整屏幕键盘回答问题流程与系统初始化状态的最终结果以 [iOS 验收记录](../../ios/ACCEPTANCE.md) 为准，不把连接层测试代替 UI 验收。
