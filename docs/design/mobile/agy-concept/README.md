# Cala Mobile · 独立交互与视觉设计方案（AGY）

> 目标：在对齐 Cala 桌面端 **Quiet Tide** 液态玻璃美学（微弱淡紫/冰蓝环境透色、深色文字、手写 `Cala` 字标、正文全等宽体、琥珀/紫/绿三态语义）的前提下，围绕**远离电脑时的远程 Agent 监管与调度**场景，独立重构手机端的信息架构、导航层级、核心动线与配置边界。

---

## 一、核心设计判断与信息架构

手机不是缩小的桌面三列看板，用户离开电脑后的核心任务只有四件事：**跨项目清零待确认（Unblock）**、**按项目掌握进展（Inspect）**、**深入会话审阅与干预（Steer & Approve）**、**随时捕获并派发新任务（Launch）**。

### 1. 顶层空间结构（零冗杂、单手拇指优先）

- **常驻顶部范围栏（Persistent Scope Header）**
  - 在 `Board` 与 `Radar` 视图中，左侧固定为 **Cala 岛屿品牌图标 + 可点击的 Space / Project 范围胶囊（如 `Focus ⌄` + `Personal · Mac mini ●`）**；用户永远清楚当前所在 Space 与 Project，且**任意时刻 1 次点击即可切换项目**。
  - 在 `Needs You`（跨项目待确认）视图中，左侧展示完整的 **岛屿图标 + 手写 `Cala` 字标**，右侧提供 Space 范围切换胶囊与全局搜索。
- **底部悬浮液态玻璃胶囊（Floating Liquid Glass Dock）+ 独立 `+` 发起钮**
  - 左侧悬浮玻璃胶囊承载 3 个清晰互斥的一级视图：
    1. **`Needs You`（跨项目待确认）**：琥珀菱形图标 + 跨项目聚合待处理红/琥珀计数。
    2. **`Board`（项目工作视图）**：当前 Project（或 `All Projects`）的 `Needs You → Working → Done` 三态看板。
    3. **`Radar`（项目反馈雷达）**：当前 Project 的反馈归类、手动/自动模式切换与一键建 Topic。
  - 右侧独立悬浮圆形玻璃按钮 **`+`**：随时呼出「新建 Topic」半屏面板，默认预填当前 Project 与在线执行机。
- **项目级次级入口（不污染主导航）**
  - `Archived`（归档 Topic）与 `Project Defaults`（精简默认配置）收敛在 `Board` 顶栏右侧 `···` 菜单（同时在 Space/Project 抽屉底部提供快捷入口），严格遵守“归档属于项目上下文，不做全局 Tab”。

---

## 二、五大关键动线与问题解法

### 1. Space 与 Project 选择（解决多项目定位）
- **触发**：点击顶栏 `Focus ⌄` 范围胶囊（或下拉范围栏），弹出高度 82%（可拖至全屏）的液态玻璃抽屉。
- **多项目收敛设计**：
  1. 顶部内置即时搜索框（`Search N projects…`），右侧直达 `Devices` 与 `Settings`。
  2. **横向 Space 切换条**：展示 `GET /v1/spaces` 的自定义 Emoji 图标；若其他 Space 有未处理待确认项，直接显示琥珀微点提示。
  3. **`All Projects` 聚合行**：一行总览当前 Space 下总待确认数与工作中数。
  4. **`ACTIVE` 活跃速跳条**（项目数 > 6 时自动出现）：横向置顶当前有 `Needs You` 或 `Working` 任务的活跃项目，避免在几十个沉寂项目中翻找。
  5. **分组项目列表**：保留桌面 Project Groups 折叠结构；每行展示项目名、绑定主机/默认 Agent、以及右对齐的琥珀/紫色实时计数胶囊，离线的执行机直接标灰 `Offline`。

### 2. 跨项目待确认主路径（Needs You Triage）
- **聚合来源**：直接映射快照与 `/requests` 中的 `waiting_for_approval`、`needs_input`、`failed`、`interrupted` 四类需人工介入状态。
- **顶部筛选**：`All` · `Approvals` · `Questions` · `Offline / Interrupted`。
- **卡片内直接决策（无需必进 Session）**：
  - **审批卡（`kind: "approval"`）**：展示 Project 标签、Topic/Task 名、等待时长（`waiting_since`）、等宽代码块呈现命令/作用范围（`detail`），下方直接渲染服务端返回的 `actions[]`（如 `Allow once` / `Deny`），右侧保留 `Session →` 用于先看上下文/Diff 再决定。
  - **提问卡（`kind: "question"`）**：完整支持 `single` / `multiple` / `text` 模式及自定义补充文本；当 `secret: true` 时自动切换为私密掩码输入面（答案不落历史记录）。
  - **中断/失败卡**：展示摘要与一键 `Resume`（`POST /tasks/{id}/resume`）或打开会话排障。
- **操作反馈**：提交后展示绿色已受理回执并平滑折叠（280ms ease-out），自动顶上下一条待办。

### 3. 项目工作视图（Board：Topic、Task 与三阶段）
- **三阶段顺序**：严格对齐已确认规范 **`Needs You → Working → Done`**，以顶部 3 段液态玻璃切换条呈现，支持列表区左右轻扫切换；底板玻璃随阶段柔和过渡（暖琥珀 / 淡蓝紫 / 浅鼠尾草绿）。
- **Topic 折叠卡与大数据治理**：
  - `Needs You` 与 `Working` 默认展开，显示 Topic 标题、`+` 新增 Task、`···`（重命名/归档）、执行机连通路径（`LAN` / `Relay` / `Tunnel` / `Offline`）、Worktree 分支及真实累计耗时/Token；若 Topic 含阻塞请求，卡片内顶部直接展示琥珀 Attention 提示条。
  - `Done` 阶段默认折叠为单行摘要卡（标题 + Task 计数 + 耗时/Token），配合游标滚动自动加载与顶栏关键词检索，从容应对大量历史 Topic。
- **Task 行**：严格 1 Task = 1 Session；展示状态图标、标题、Agent 品牌图标、生效模型、只读 `reasoning_effort`（非空才展示）及状态胶囊；点击右滑 push 进入 Session。

### 4. Session 深度交互与快捷切换
- **顶部导航与跨会话速切**：
  - 左侧 `‹` 返回（支持 iOS 左边缘右滑手势），原路返回 `Board` 或 `Needs You`。
  - 中央为可点击的 `Task 标题 + 状态` 与 `Project · Topic ⌄` 面包屑；点击弹出 **Quick Session Switcher 抽屉**，上区列出同 Topic 兄弟 Task（含 `+ Task` 按钮），下区列出跨项目 `Needs You` 待处理任务，实现**不退回看板即可连续切换 Session**。
  - 右上角提供 **Artifacts 抽屉入口（带计数）**（集中查看 Diff、打开的文件、PDF、执行机浏览器截图与语义控制）与 `···`（Interrupt / Resume / Switch Agent）。
- **富内容流与大量消息**：
  - 按游标分批向上加载历史（批大小 40，复用执行机增量游标），避免长会话卡顿。
  - 内联支持 Markdown（表格横向滚动）、代码高亮与一键复制、默认折叠的工具执行时间线（`activity-group`）、可展开/全屏横屏查看的 Unified Diff、采用 Quiet Tide 柔和三色节点的 Mermaid 流程图（点击双指缩放）、图片与远端浏览器截图（调用 `/browser/screenshot` 与 `/browser/snapshot`，不伪造手机不存在的 Electron 原生 WebView）。
  - 阻塞审批/提问卡片内联出现在消息流底部；若用户向上翻阅历史，输入栏上方浮现琥珀跳转胶囊，一键回落答题。
- **单行精简输入栏（Composer）**：
  - 上方按需浮现 **Queued 待发队列胶囊**（支持删除/重试）与 **附件缩略条**（最多 8 个，经 `POST /v1/attachments` 上传至目标执行机）。
  - **Steer 与 Queue 明确分离**：仅当 Agent 为 Codex 且存在活跃 `active_turn_id` 时，输入文本后在输入区上方浮现 `[ Steer now | Queue ]` 微切换条，防止误把排队消息当成打断插话；非 Codex Agent 运行中则明确显示 `Queue for next turn`（`expected_idle: true`）。
  - 底部单行控件（36pt 触控区、光学居中）：`+` 附件 · 统一配置胶囊（`[Agent图标] 模型 · 权限 ⌄`）· 环形剩余 Context 指示（`89%`）· 本地 Whisper 语音按钮 · 主操作钮（空闲为发送 `↑`、运行且空输入为中断 `■`、插话为 `↳`）。
  - **Session 配置与 Context 压缩抽屉**：点击模型胶囊或 Context 环打开同一套液态玻璃半屏面板，整合 Context 进度条与手动 `Compact`（读取 `/session/compact` 状态与禁用原因）、Agent 切换标签（`Codex / Claude / agy / OpenCode`）、Provider、可搜索 Model 列表、只读 `reasoning_effort`、统一 `permission_mode`（按 `capabilities.permission_modes` 动态渲染）、`Applies next turn` 标记及 `Switch agent now`（`/switch-agent`）。
  - **本地 Whisper 语音输入**：点击麦克风就地切换为波形录制态（上限 2:00，带取消 `×` 与完成转写 `✓`），纯端侧转写追加至草稿。

### 5. 执行设备离线与网络切换处理
- **诚实降级，不中断阅读**：手机依托 `GET /v1/workspace/snapshot` 的 `stale` 与 `device.state`（`online / connecting / offline / unauthorized`）感知主机状态。
- **离线表现**：
  - 看板顶栏下方以单行细条呈现 `MacBook Pro offline · cached 14:22` + `Retry`；不弹窗打断。
  - 归属离线主机的 Topic 卡降低元信息透明度至 65%，冻结计时器，保留已缓存的对话、Diff 与执行记录只读浏览。
  - 离线主机的待确认审批与 Session 输入栏明确置灰（`MacBook Pro offline — read only`），禁止误触发失效写操作；网络恢复前台时按 LAN（300ms 优先）→ Relay / Tunnel 自动选路重连，复用 `Idempotency-Key` 避免重复建单。

---

## 三、手机端配置范围决策（保留 / 简化 / 放回桌面）

严格遵循减法原则，不照搬桌面全量设置页：

| 级别 | 手机端范围 | 设计依据（基于真实 API 与离桌场景） |
| --- | --- | --- |
| **完整保留** | • Session 级 Agent / Provider / Model / Permission mode（含 next-turn 与 immediate switch-agent）<br>• Context 剩余占比与手动 `Compact`<br>• 新建 Topic / Task（选 Project、在线 Device、Agent/Model、Worktree、Commander 开关、语音/附件）<br>• Radar 运行/暂停、Manual/Auto 切换、Finding 详情与一键 `Start Topic` / 归档<br>• Topic 重命名、归档与恢复<br>• **扫码配对执行机**（`POST /v1/pairing/claim`）与连接路径状态（LAN / Relay / Tunnel / Offline）<br>• 外观（浅/深色）、语言、本地 Whisper 语音模型安装/缓存管理 | 全部直接决定远程能否解阻塞、派活、调优模型与随时连通主机。 |
| **适度简化** | • **Project 默认项**：仅查看与快改默认 Agent / Model / Worktree；不提供本机目录浏览器<br>• **Radar Sources**：仅查看来源健康/报错与启用/暂停开关<br>• **Provider 用量与配额**：在设备/Provider 面板中以只读进度条展示 `GET /v1/providers/usage` 窗口余量与重置时间 | 满足外出排查“为什么卡住/切哪个账号”的刚需，避免手机端出现长表单。 |
| **放回桌面** | • 新建 Project 并选取执行机本地仓库目录<br>• 新增/轮换 Provider API Key、配置自定义 Base URL、CLI 浏览器 OAuth 登录（需在执行机完成浏览器回调）<br>• 飞书/Slack 机器人托管配置、Gmail 本地回环 OAuth 授权、Radar Scanner 并发数调优<br>• Space 群连接继承策略、项目分组拖拽排序<br>• Electron 原生回环端口 WebView 与多栏分屏工作区 | 强依赖执行机文件系统、桌面浏览器 OAuth 回调或低频运维管理，留在桌面体验更稳妥。 |

---

## 四、动效与触控规范摘要

- **触控底线**：所有可点击行 ≥ 48pt、独立按钮 ≥ 44pt（视觉尺寸可为 32–36pt，热区扩展至 44pt），杜绝边缘误触。
- **手势与转场**：
  - `Board` 三阶段支持水平滑动切换，玻璃底色与选中胶囊实时跟手插值（spring 280ms, damping 0.88）。
  - `Task → Session` 采用原生左滑入栈与边缘右滑返回，支持中途取消。
  - 所有选择器（Space/Project、Session Config、Quick Switcher、New Topic）统一采用可中断、支持下滑关闭的液态玻璃 Bottom Sheet；遵循 `prefers-reduced-motion` 与 `prefers-reduced-transparency`。

---

## 五、本次产物清单（均位于 `/tmp/cala-agy-mobile/`）

### 1. Imagegen 高保真手机设计稿（真实生图产物）
- `/tmp/cala-agy-mobile/01-needs-you-inbox.png` — 跨项目待确认主路径（Approval / Question / Offline Interrupted，含 Cala 岛屿图标与手写字标、悬浮液态玻璃底栏）
- `/tmp/cala-agy-mobile/02-project-workspace-board.png` — 项目工作视图（顶栏 `Focus ⌄` 项目选择胶囊、`Needs You → Working → Done` 三阶段、在线与离线/Stale Topic 卡片）
- `/tmp/cala-agy-mobile/03-space-project-switcher.png` — Space 与 Project 选择抽屉（即时搜索、Space Emoji 横向切换条、`All Projects`、`ACTIVE` 速跳条、分组项目及离线/在线统计、Archived 快捷入口）
- `/tmp/cala-agy-mobile/04-session-execution-rich.png` — Session 核心视图（可点击速切顶栏、折叠执行步骤、Unified Diff、Mermaid 状态图、Queued 待发条、Steer/Queue 明确切换、单行模型/权限/89% Context/语音输入栏）
- `/tmp/cala-agy-mobile/05-session-interactive-states.png` — Session 关键交互态三联图（A：会话内多选提问 + 本地 Whisper 波形录音；B：Session 配置与 Context Compact 抽屉；C：Quick Session Switcher 跨会话速切）
  - *注：图 B 初版存在两处 AI 生图局部瑕疵（`Codex` 上方出现多余 `SELECTED` 标签、权限第二行误拼为 `Ask for approvad`），原计划立即重绘 v2，但此时生图模型触发配额上限（HTTP 429 `RESOURCE_EXHAUSTED`），故如实保留初版说明。*

### 2. 独立静态可视化总览与补充稿（HTML/CSS，非 imagegen 产物）
- `/tmp/cala-agy-mobile/showcase.html` — 汇总展示上述 5 张 imagegen 高保真稿，并以同源 Quiet Tide CSS 静态补充呈现因 429 配额未能出图的第 6 组画面（A：Project Radar 手动/自动控制与发现流；B：`+` 呼出新建 Topic 抽屉；C：项目级 Archived 归档与恢复）。
- `/tmp/cala-agy-mobile/README.md` — 本动线与配置范围说明文档。
