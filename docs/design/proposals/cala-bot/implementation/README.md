# Cala Bot · 当前实现

**Cala Bot 是跨项目的常驻会话。** 与普通 Session 共用[轮次协议](../../../../../crates/cala-core/src/runtime/turn.rs)和 Agent 默认权限，可直接调用本地工具、Skill 和 MCP。Core 保管记忆、决策、操作记录和待答问题。发起指令的窗口负责导航、本地设置和授权。

```mermaid
flowchart LR
    A[主会话] <-->|恢复原生线程| B[用户选择的 Agent]
    B -->|委托| J[独立后台任务]
    J -->|进度和结果| T[Core 时间线]
    B -->|流式正文| DRAFT[内存中的回复]
    DRAFT --> P[Mesh 订阅]
    T --> P
    P --> W[桌面和 iOS]
    B -->|原生 Shell| C[cala CLI] --> D[Core 业务接口]
    A <-->|按范围读写| M[(记忆与历史)]
    B <-->|Frontend Tools| A
    A <-->|动作与执行回执| E[发起指令的窗口]
    A <-->|问题与选择| F[桌面或手机]
```

| 委托 | 执行与核验 |
| --- | --- |
| 处理「需要我」 | 汇总空间内的待答、审批和异常。委托代办时，Agent 参考原任务、偏好和决策，依据充分才答本机公开问题或恢复中断任务。重新检查剩余事项。远端待办仅汇总，标明不可用的设备 |
| 新建 Topic | 区分打开空白编辑器、保存草稿和直接启动。项目不明确时先让用户选，写入后使用实际返回的 ID |
| 打开某项目的 Radar | 解析项目，必要时切换空间。客户端回报实际页面和项目，打开页面不会启动扫描 |
| 切换深色或修改其他设置 | 客户端声明当前值和可选值，执行后回读。Core 上的项目、Agent、账号、会话、Worktree、卡片和 Radar 等配置通过 CLI 修改 |
| 连接飞书、Lark 和 Slack | 在发起请求的对话中自动安装、复用账号或展示扫码与私密表单。Core 核实飞书或 Lark `connected` 或 Slack `ready` 后返回结果。Slack 凭据仅允许在有主机管理权限的客户端配置 |

## 记忆与决策

- [持久记忆](../../../../../crates/cala-core/src/api/bot/memory.rs)保存在同一 Core 的 SQLite 中。更换模型、另开线程或重启后仍可使用。保存明确的偏好、事实和决定。相同键按项目、空间、全局的优先级取值。
- 每轮最多带入 16 条记忆，共 4 KiB，另取当前项目最多 3 条近期公开决策。代答有管家标记，排除在决策回忆之外。历史可另行检索。
- 例如全局偏好简体中文，Tide 项目使用英文。忘记 Tide 的覆盖值后，Tide 恢复全局偏好。删除记忆保留原会话和历史记录。
- Core 拒绝 Bot 代批或代答含私密字段的问题。更改执行权限、安装或更新 Agent、修改启动配置、移除供应商和订阅账号等会产生一次性确认。仅对本次请求的内容生效。连接器授权在对话中完成，二维码与令牌不进入消息。其他密钥和环境变量值仍在原设置界面管理。

## Frontend Tools

[客户端适配](../../../../../desktop/src/shared/bot/useBotClient.tsx)复用工作区路由、设置方法和连接控件。每个窗口随请求提交可用能力。主题、语言、聊天字号、终端主题、消息发送模式、听写、麦克风和 Dock 图标按设备能力提供。更改 Bot 的 Agent、账号或模型对新委托生效。

**工具怎样进入模型请求**　每次发送或回答问题时，窗口提交当前页面、支持的操作和设置。Core 将它们编成[同一份工具定义](../../../../../crates/cala-core/src/api/bot/client/tools.rs)。Agent 负责把名称、说明和参数 Schema 提供给模型，并把模型的调用交给 Core。前端实现和窗口 ID 留在宿主内。输入只带当前状态，麦克风名称和选项等按需读取。

| 工具 | 使用方式 |
| --- | --- |
| `client_settings` | 传 `key` 读取当前值和选项。再传 `value` 写入并回读。例如 `{"key":"theme","value":"dark"}` |
| `client_navigate` | 在窗口支持的 `view` 中选择。打开 Radar 还需提供 `project` ID |
| `client_reveal` | 用一个项目、Topic 或 Task ID 直接定位。Task 可带原提问 ID |
| `client_connect` | 在对话内执行连接，等待核验或取消 |
| `client_bot_agent` | 修改此设备后续独立委托的 Agent、连接和模型。进行中的委托沿用原 Agent |

[Codex app-server](https://learn.chatgpt.com/docs/app-server) 新线程通过 `thread/start.dynamicTools` 注册，恢复时沿用线程工具，调用通过 `item/tool/call` 返回。Claude Code、使用 [ACP](https://agentclientprotocol.com/protocol/v1/session-setup) 的 Agent 和创建时没有这些工具的 Codex 旧线程，通过 [Core 共享的 MCP 服务](../../../../../crates/cala-core/src/agent_mcp.rs) 收到 `cala_ui`。仅未声明支持 HTTP 的 ACP 客户端需要 `cala-mcp` 转发 stdio。两条路径共用执行逻辑，均无需另装服务。普通 Task 保持自己的预览工具。

**执行与反馈**　[Core](../../../../../crates/cala-core/src/api/bot/client.rs) 按本轮能力校验参数，保存操作，再唤醒发起窗口。同一窗口的导航依次执行，会话内授权不阻塞其他设置，工具在本轮内拿到实际结果。取消会撤销本轮操作权限。普通操作 30 秒无回执标为中断，交互授权使用该轮剩余时间。重启时清理未完成的窗口操作。重复回执返回首次结果，历史消息和回复中的标记不会执行操作。

**需要用户决定时**　按[信道能力](../channels.md)处理。桌面和手机复用 SessionRequest，原生提问与审批按请求 ID 在同一轮继续。Core 重启后原生审批失效，已保存的问题仍可回答。`cala bot question` 在回答后开启下一轮。

## 单条对话和并行执行

[首次打开](first.png)时，输入框和有消息时的位置、宽度相同。点海鹦下方的 Agent 名称可以直接调整配置。快捷操作位于「概览」底部。隐藏概览后，快捷操作移至输入框上方。点击快捷操作会直接发送，保留已有草稿。

![周报还在核对，登录说明已交付，回归审批沿用原会话](parallel.png)

| 入口 | 实际行为 |
| --- | --- |
| ⌘K | Go To |
| ⇧⌘K | 桌面全局唤起。启用快捷键听写、已授权且资源就绪时收音。转写后打开管家并发送。再次按键、取消或失焦会中止听写。缺少条件时进入文字输入 |
| 海鹦 | 默认静音。保留左侧导航，打开对话和概览。右上角依次为搜索、概览、设置、收至侧栏和关闭。标题只显示 Cala Bot |
| 搜索聊天记录 | 只匹配用户消息、管家提问及已提交的回答、管家回复。项目活动、跟进通知和窗口操作回执不参与匹配。近期决策和跟进摘要保留在「动态」中。 |
| [iOS 海鹦](../04-ios/README.md) | 在全屏对话里查看同一 Core 的进度、交付物和决策。概览从底部滑入，关闭后保留阅读位置和草稿 |

**[概览](overview.png)**　动态、交付物和定时任务垂直排列。最多预览 3 份交付物。扣除标题、间距、预览和快捷操作的实际高度，再按约 3∶2 分配动态和定时任务的行数。待回答的请求优先。某类内容较少时，另一类用剩下的空间。点分组标题查看完整列表和搜索。

桌面用 21 条动态、66 份交付物和 124 个定时任务实测，1440 × 900 首屏显示 6、3、4 项，1280 × 800 显示 4、3、3 项。缩放窗口保留当前工作区或双聊状态。iOS 在对话上方打开面板。面板首页显示关闭，深入列表时增加返回，手势下拉可直接回到对话。

**默认模型**　打开「Cala Bot 右上角齿轮 → Agent」选择管家用的 Agent 和模型。「记忆」也在这里。选择保存在当前客户端，对新委托生效。首次使用默认选 Codex。没有单独指定模型和来源时，Core 读取「设置 → Agent」中该 Agent 的默认模型。

Windows 和 Linux 使用 Ctrl 替代 ⌘。全局注册冲突时可以在工作区内按键。输入框里的麦克风只把转写加到该输入框的草稿。普通 Topic 与管家双聊时，两个草稿独立保存。Session 打开终端或文件工具时暂时让出右侧，关闭工具后恢复。

| 场景 | 谁负责 |
| --- | --- |
| 先发 A 再发 B | [Core](../../../../../crates/cala-core/src/api/bot/mod.rs) 在同一调用方、Space、执行机和 Agent 配置下复用空闲主会话。A 尚在运行或等回答时，B 单独执行。显式引用仍发给原任务 |
| 一句话做两件事 | Agent 决定拆分，用 [CLI](../../../../cli.md) 分配独立子任务。主会话交办后即可回复。后台委托独立执行、汇报和取消，始终关联发起委托的消息。下一轮主会话通过上下文通道接收新增结果 |
| 等上一项创建项目 | 通过 [wait](../../../../../crates/cala-core/src/api/bot/wait.rs) 等待成功写入的回执。拿到真实 ID 就能打开 Radar，无须等其他步骤完成 |
| 只改周报 | 明确引用直接绑定目标。自然语言由 Agent 结合最近对话和活动任务识别，必要时提问。Codex 尝试当前轮追加，其他协议和无法追加的请求等原线程下一轮 |
| 只停一项 | [任务控制](../../../../../crates/cala-core/src/api/bot/jobs.rs) 撤销当轮令牌并终止对应进程。保留已经写入的对象和回执。重启后显示中断，用户决定是否继续 |
| 失败后重试 | 从失败消息点重试。沿用原目标、原始委托和最近操作记录。路径与参数相同的已提交写入返回原回执。其他设备已经重试时拒绝过期请求 |
| 延迟打开目标 | 用户已转向其他工作，或窗口已执行更新的跳转时，保留当前页面和旧任务的可点击入口。审批按钮按 Task 与请求 ID 定位原会话 |
| 历史与交付 | [对话](../../../../../desktop/src/shared/bot/Conversation.tsx) 把进度放在原消息下。结果按完成顺序到达。阅读旧消息时保留视口。交付文件保存不可变快照，引用固定版本 |
| 定时执行 | [调度器](../../../../../crates/cala-core/src/api/bot/schedules.rs) 在 Core 运行时按本地日历和 IANA 时区触发。推进时间和登记运行同事务。离线错过多次只补一次。上轮仍在运行或等决定时跳过重叠触发。定时工作没有窗口权限 |

## 此前版本的实测记录

同一条指令经过 Codex、Core、CLI 和 Electron。用户选择邮箱验证码，Core 保存一个草稿，窗口改为深色并打开指定项目的 Radar。两次窗口操作均有回执，完成后没有遗留待答提示。

| 选择登录方式 | 切换主题并打开 Radar |
| --- | --- |
| [![桌面选择](native-question.png)](native-question.png) | [![深色 Radar](native-radar.png)](native-radar.png) |

[快速输入](quick.png) · [复合表单](multiple.png) · [桌面历史](panel.png) · [iOS 对话与概览](../04-ios/README.md)

## 数据流

```mermaid
sequenceDiagram
    participant U as 桌面或手机
    participant B as Core 管家会话
    participant A as 外部 Agent
    participant L as cala CLI
    participant C as Core 工作区接口
    U->>B: 发送指令
    B->>A: 启动或恢复会话
    A->>L: 运行 cala project create
    L->>C: 新建项目
    C-->>L: 项目 ID
    L-->>A: JSON
    A-->>B: 提交问题
    B-->>U: 问题 ID 和选项
    U->>B: 提交 SessionReply
    B->>A: 恢复同一线程，传入选中 ID 和标签
    A->>L: 运行 cala topic create
    L->>C: 创建 Topic 草稿
    C-->>L: Topic
    L-->>A: JSON
    A->>B: 调用 client_settings
    B->>U: 切换主题
    U-->>B: 回读 dark
    B-->>A: 同轮工具结果
    A->>B: 调用 client_navigate
    B->>U: 打开指定项目的 Radar
    U-->>B: 实际页面和项目
    B-->>A: 同轮工具结果
    A-->>B: 完成摘要
```

- [Agent 适配](../../../../../crates/cala-core/src/api/bot/agent.rs)通过[会话启动器](../../../../../crates/cala-core/src/agent_cli.rs)获得命令路径、当轮身份和内置 Skill。Agent 直接在原生 Shell 运行 `cala --json`。写入用 `--key` 和 `--reason` 关联操作与依据。手机无需安装 CLI。
- [提问与对象引用](../../../../../crates/cala-core/src/api/bot/interaction.rs)从工作区读取项目、Agent 和目标对象。[操作回执](../../../../../crates/cala-core/src/api/bot/jobs.rs)生成入口并按设备和目标合并。
- [Core 接口](../../../../../crates/cala-core/src/api/bot/mod.rs)在事务内核对问题和选项，只有第一个有效答复能启动续办。取消不续办。已有 Task 的公开问题沿用 Session 回答协议。审批和私密输入留在原会话。
- [历史](../../../../../crates/cala-core/src/api/bot/history.sql)与本机业务变更同事务记录。包括项目与 Topic 的创建、改名、归档和恢复，Task 的重要状态和公开问答，竞赛结果、跟进与管家会话。迁移到 SQLite v11 时回填已有 Session 事件，忽略私密问答。Mesh 按来源合并各主机的历史。
- [流式回复](../../../../../crates/cala-core/src/api/bot/stream.rs)通过现有鉴权链路按主机订阅。首段可立即发送，后续约每 40 毫秒合并一次。客户端收到连续更新时追加文字，错过更新时以快照恢复。完成时展示验证过的完整结果。订阅只在会话可见时续接，不涉及系统通知。
- [桌面入口](https://github.com/kafkalm/cala/blob/125f72da87f23c471a261d3007d0a620a3b960f6/desktop/src/desktop/bot/CalaBot.tsx)与[手机入口](../../../../../desktop/src/ios/bot/CalaBot.tsx)分别负责布局和导航，共用[会话组件](../../../../../desktop/src/shared/bot/BotSheet.tsx)和[组件渲染](../../../../../desktop/src/shared/bot/BotMessage.tsx)。导航只在发起指令的活动窗口自动执行。关窗不删除问题，重启不重放中断的写入。

## 实际接口

[并行任务、增量读取、交付物、定时执行](../../../../api.md#cala-bot) 的请求参数与返回值见 API 文档。

| 接口 | 内容 |
| --- | --- |
| `POST /v1/bot/send` | 指令、消息 UUID、空间、可选项目、Agent 配置、客户端能力 `client`、历史引用或会话 ID |
| `GET /v1/workspace/activity` | `tab=chat` 返回消息、任务、活跃项和版本。支持 `flow`、`project`、`q`、`anchor`、`before`、`after`、`limit` |
| `POST /v1/bot/actions` | 用 `id` 和 `reply` 回答，或用 `id` 和 `cancel: true` 取消 |
| `POST /v1/bot/question` | 管家提交一个或多个问题 |
| `POST /v1/bot/link` | 管家引用已有的项目、Topic、Session 或请求 |
| `GET /v1/bot/watches` | 查询跟进状态和待答问题数。执行中的窗口操作不计入提醒 |
| `POST /v1/bot/watches` | 传 `topic` 开始跟进，`enabled:false` 取消，`read:true` 已读。Topic 进入需要处理或完成时写入记录 |
| `GET /v1/bot/capabilities` | 按 `group` 发现工作区、任务、记忆、设置、连接和 Radar 操作。与执行时校验共用[同一张表](../../../../../crates/cala-core/src/api/bot/capabilities.rs) |
| `GET /v1/bot/attention?space=ID` | 可加 `project`，返回待办分类、动作建议和不可用设备 |
| `GET /v1/bot/memory` | 可用 `space`、`project`、`q`、`before`、`limit` 指定范围、搜索和分页 |
| `PUT /v1/bot/memory` | 传 `scope`、`owner`（全局省略）、`key`、`kind` 和 `value`。更新另传 `expected` 为原版本号 |
| `DELETE /v1/bot/memory/{revision}` | 删除指定版本，旧请求不会删除新值 |
| `GET /v1/bot/operations?flow=ID` | 按 `before` 翻页，返回操作键、路径、时间、依据和 HTTP 结果。已受理的任务还需查实际进度 |
| `GET /v1/bot/client-actions?client_id=UUID&wait=true` | 原窗口读取待执行操作。活跃且没有操作时最多等 5 秒。省略 `wait` 立即返回 |
| `POST /v1/bot/client-actions/{id}` | 传 `client_id` 和 `status`。成功传 `applied` 与 `actual`，失败传 `failed` 与 `error`，取消传 `cancelled` |

## 验证范围

[入口回归](../../../../../scripts/smoke_workspace_ui.cjs)检查桌面窗口缩小后仍显示桌面工作区，iOS 包内页面展开后仍保持 iOS 导航。[iOS 测试](../../../../../ios/UITests/WorkspaceTests.swift)在模拟器内验证对话、概览、交付物、逐级返回、关闭与手势下拉。

[Core 集成测试](../../../../../scripts/smoke_bot_core.py)使用临时数据目录，覆盖重启后召回、作用域隔离、更正与忘记、代答和拒绝越权、配置写入、确认与拒绝、重复请求、错误窗口和回执校验。连接器未连通时，即使客户端报告成功，Core 仍会将失败结果送回原线程。

[原生客户端实测](../../../../../scripts/smoke_bot_native.py)覆盖 Codex、Claude Code、OpenCode、Pi、DSH 和 Antigravity。每个客户端通过原生 Shell 列出项目，再调前端工具改主题。第二轮由另一窗口恢复原线程，列出空间并改回浅色。测试模拟窗口应答，使用本地模型响应，逐轮检查 CLI 输出和回执是否进入下一次模型请求。可按需运行 `python3 scripts/smoke_bot_native.py codex`，也可追加其他已安装的客户端名称。

另用原生 Codex 和 Electron 跑通选登录方式、创建草稿、切换深色、打开 Radar。这次测试使用本地模型响应，界面回执由真实工作区产生。

[SSH 集成测试](../../../../../scripts/smoke_ssh.py)验证新主机会安装同版本 Core 和 CLI，任一校验失败时均不发布新二进制。只有当前 `cala-core` 的离线主机通过临时链接提供同一套命令。

```sh
cargo build --bins
python3 scripts/smoke_bot_core.py
npm --prefix desktop run build:ios
node scripts/smoke_cala_bot.cjs
node scripts/smoke_cala_bot.cjs --parallel
node scripts/smoke_cala_bot.cjs --schedules
node scripts/smoke_cala_bot.cjs --unread
```

[iOS 测试](../../../../../scripts/smoke_cala_bot.cjs)使用临时数据和真实 Core，经[测试驱动](../../../../../scripts/fixtures/ios.cjs)加载包内页面。iOS 的配色、键盘和手势在 Xcode 模拟器中验收。GPUI 的用例见[桌面测试说明](../../../../../scripts/desktop/README.md#日常开发)。

以下保留原 Electron 客户端的跨端验收记录。

1. 保留 ⌘K，⇧⌘K 输入指令，创建项目并生成问题。
2. 拒绝无效选项，强制重启 Core，验证问题 ID 保持一致。
3. 手机答复，原线程执行 CLI，较晚的另一次答复不会重复开工。
4. 在桌面查看原选项和采用结果，跟进 Topic。验证复合表单、取消和导航。
5. 检查创建 Topic 并启动 Session 后只有一个对应入口，历史回复仍能打开原目标。
6. 桌面与手机分别改主题，核对设置隔离。打开指定项目的 Radar。验证未安装时的连接入口、首次授权取消后的清理和同轮连接回执。
7. 在同一轮中创建新项目并立即进入 Radar，再定位已有 Task 的会话，修改后续独立委托的 Agent 设置。

并行测试覆盖同一消息拆分、20 项同时执行、单项停止、跨设备回答、阅读锚点、66 份离线交付补齐、指定文件版本、定时任务、主会话工具优先、两侧草稿和依赖项目 ID 的跳转。工作流测试使用真实 Core 的待审批记录，并验证两个跳转逆序到达、展开进度和单独停止后仍能找到原任务。语音测试用临时音频流和本地转写结果验证录音、静音检测、边缘光、失焦与取消。

**边界**　以上测试使用模拟模型和临时数据，未覆盖真实账号、真人语音和物理手机。
