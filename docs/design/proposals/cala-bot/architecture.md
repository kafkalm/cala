# 技术方案 · Cala CLI、A2UI 与历史

[产品总览](README.md) · [交互](behavior.md) · [CLI 命令](cli.md) · [接口与数据](contracts.md) · [交付与测试](acceptance.md)

已对照 `origin/main` 的 `2a6ee7e` 复核。[评审结论](main-review.md)列出相对 `8cb4ad0` 的差异。现有能力附源码链接，其余为拟议设计。沿用 Rust Core、SQLite、现有 Agent 连接和同一份工作区前端。无需新服务。

**实施更新**　当前可运行路径与范围见[实现记录](implementation/README.md)。多机聚合、跨端对话和回执的最新范围见 [Cala Mesh 实现记录](../remote-by-default/implementation.md)。

> [Cala Mesh 设计](../remote-by-default/bot.md) 将同一用户在个人网络中授权共享的对话汇入统一时间线。下文的单机历史隔离仍适用于独立 Core、普通配对与未共享的记录。

## 1　职责

```mermaid
flowchart TB
  G["⌘K · 原 Go To"] --> W["现有工作区"]
  K["⇧⌘K · 管家语音 / 键盘"] --> R["Bot A2UI 渲染器"]
  B["点头像 · 历史 / 继续"] --> R
  R -->|自然语言| M["管家 Agent · 例如 Codex"]
  M -->|执行| C["cala --json · 独立 CLI"]
  C -->|命令结果| M
  R -->|已绑定的界面操作| I["Core 管家会话"]
  C -->|CoreClient| X["Core 原生接口 · 本机或指定执行机"]
  W --> X
  X --> D["业务表、任务事件、操作回执与历史"]
  X -->|JSON 结果与状态| C
  M -->|会话回复中的 Express| I
  M <-->|Frontend Tools| I
  I <-->|窗口操作与实际结果| W
  I -->|管家问题的已提交答案| M
  I -->|A2UI 消息| R
```

**管家由配置的 Agent 驱动。** [Codex 适配器](../../../../crates/cala-core/src/agents/adapters/codex.rs)使用独立的 `codex app-server` 进程。它可以在获得命令执行能力时自主调用 [Cala CLI](cli.md)，根据每一步的真实结果决定下一步。宿主负责输入、会话生命周期、回执核对和 A2UI 渲染。界面上的历史筛选、查看详情和表单提交通过已有的前端与 Core 连接完成。管家自身的 [A2UI 追问](a2ui.md)在用户提交后交回原 Agent 继续。每个动作只执行一次。

**部署**　[管家会话](../../../../crates/cala-core/src/api/bot/agent.rs)启动时自动注入 CLI、身份与 Skill，Agent 在原生 Shell 执行 `cala`。macOS 和 Linux 使用本轮专属的命名管道。窗口能力经[前端工具](implementation/README.md#frontend-tools)提供，Codex 新线程使用原生动态工具，其他 Agent 使用随会话启停的 MCP。无需用户额外安装服务。普通 Go To、看板与原会话保留现有路径，在相同的业务提交处留痕。

## 2　从现有代码接入

| 现有路径 | 可以沿用 | 所需改动 |
| --- | --- | --- |
| [SpaceWorkspace](../../../../desktop/src/shared/spaces/SpaceWorkspace.tsx)、[GoTo](../../../../desktop/src/shared/navigation/useGoTo.tsx) | 当前 `Board` 按 Space 重建，已有快捷键、最近访问、项目 / Topic / Task 路由 | 在 `Board key={space.id}` 之外、工作区连接之内保留一个 Bot 控制器。Go To 保持独立。管家注册自己的快捷浮层与历史面板。切换 Space 后等对应快照就绪再定位 |
| [手机导航](../../../../desktop/src/ios/spaces/WorkspaceTabs.tsx)、[移动缓存](../../../../desktop/src/api/offline.ts) | 现有导航和设备范围 | 从页头头像、Duo 和会话菜单接入同一面板。保留三项底栏与独立的 Go To / 新建按钮。只缓存已看历史的精简内容，按连接隔离 |
| [SessionPage](../../../../desktop/src/shared/session/SessionFrame.tsx)、[SessionRequest](../../../../desktop/src/shared/session/SessionRequest.tsx) | 现有请求或回执定位、选项校验、提交 | 复用真实问答，拆出只读选项展示。补按事件 ID 加载较早原文的能力，过期请求不能被送到其他问题 |
| [任务请求](../../../../crates/cala-core/src/task/request.rs)、[任务生命周期](../../../../crates/cala-core/src/task/repository.rs) | 原题在 `request.pending`，回答在 `request.answered`。任务还有过期、失败和完成事件 | 写入精选事件时同事务补一条轻量历史索引。带入操作来源、关联意图和当时名称。避免以当前配置猜测历史 |
| [项目](../../../../crates/cala-core/src/project/repository.rs)、[Topic](../../../../crates/cala-core/src/topic/repository.rs)、[回执](../../../../crates/cala-core/src/api/receipts.rs) | 项目与 Space 关系、Topic 启动和入口 Task。后者能同事务落成功回执 | 补项目回执原子性、改名和归档等写入的历史。保证面板、原入口和 CLI/API 路径共用领域方法 |
| [聚合读取](../../../../crates/cala-core/src/api/federation.rs)、[代理](../../../../crates/cala-core/src/api/peers.rs) | 一跳合并和执行机身份 | 增加原生历史读取与多机合并。写入仍走原授权路径。旧执行机按能力降级 |
| [Agent 适配器](../../../../crates/cala-core/src/agents/mod.rs)、[Radar 分析](../../../../crates/cala-core/src/radar/analyze.rs) | 可以按配置选连接并独立启动 Agent | 管家单独维护会话与 CLI 环境，不占用项目会话。避免为一次唤起创建项目、Topic、看板任务或 Radar 条目 |

建议目录为 `desktop/src/shared/bot/`（入口协调、目录注册、渲染）、`crates/cala-core/src/bot/`（指令、组件消息、跟进）、`queries/activity.rs`（历史读取）、`api/bot.rs`（HTTP）。把写历史的小函数放在 Core 的共享持久化层，让业务仓库只接收事务和动作上下文。避免把所有入口迁到一个新的 Bot 服务。

### 与主线共用的边界

- **入口**　保留 [GoTo](../../../../desktop/src/shared/navigation/useGoTo.tsx) 的最近访问、搜索、`>`、快速创建和键盘行为。Bot 有独立输入、候选与提交事件。禁止把语音或 Bot 文本交给 `GoTo.activate()`。两者可以复用结果行、虚拟列表和目标路由。
- **快捷键**　[现有监听器](../../../../desktop/src/desktop/spaces/Workspace.tsx) 对 K 只检查 Meta 或 Ctrl，有 Shift 也会匹配。改为同一工作区监听器按平台精确分支，主修饰键单独加 K 打开搜索，加 Shift 和 K 唤起管家。排除 Alt、额外修饰键、长按重复、组词、已处理事件、编辑器和其他模态占用。尊重[终端](../../../../desktop/src/desktop/session/SessionTerminal.tsx)的冒泡边界。只在匹配成功后阻止默认行为。单次事件只触发一条路径。
- **路由**　用 [sessionTree / raceBoard](../../../../desktop/src/shared/topics/raceBoard.ts) 关联父子会话和竞赛。复用[全部会话](../../../../desktop/src/shared/topics/SessionDirectory.tsx)的标题、Agent、模型、分组、状态和检索字段，保留业务 ID 和可见顺序。命中真实请求就调用现有 openPending 路径，普通会话用 openTask。现有 visit 对归档项只定位卡片，补回执锚点前不保证跳入更深层。
- **复用范围**　[Space 通知](../../../../desktop/src/desktop/monitor/WorkspaceNotifications.tsx) 管理待合入和需要你。[看板模型](../../../../desktop/src/shared/spaces/boardModel.ts) 管理分组、筛选、Git 队列。管家「跟进」只管显式委托。多 Space 查询逐个取可见范围并显示来源，不能写回当前 Space 的数字。
- **双端与语言**　所有界面用[七套语言目录](../language-map/README.md)，用户内容、外部选项原文保留。UI 统一用「会话 / Session」，Task 仅在内部 API 和数据库出现。历史保存结构化事件与参数，界面语言可切换。旧名称与用户原话保留。
- **卡片**　[卡片扩展](../../../api.md#card-extensions)的有效配置和可见结果由目标 Core 决定。Bot 摘要可引用已返回的事实。详情回到原 Topic 卡，不能另起扩展进程、重复请求或改变项目的显示设置。

## 3　从一句话到动作

### 不必每次找模型

| 层 | 示例 | 代价 |
| --- | --- | --- |
| 设备内 | Go To 的最近访问与标题、方向键、已显示选项、波形和文字编辑 | 本地处理，选定后才记录到达 |
| 工作区界面 | 列出等待项、打开原记录、按状态过滤、回答和跟进 | 复用 Core 的查询和会话协议，浏览时不调用模型 |
| 语义理解 | 「刚才问字体的地方」「这俩放一起」「从上次的决定继续」 | 交给已配置的 Agent。按需调用 CLI，歧义返回选择器。仅传相关组件和候选 |

假设当前有左栏 `font`，右侧目标已解析为 `t2`。用户说「右边放订单回归，失败了叫我」。Agent 通过 CLI 登记提醒，得到引用 `w1` 后在会话回复中给出展示建议。以下是后续多栏布局的概念示例。

```json
{
  "view": {"appendTo":"layout","items":[
    {"use":"TaskProgress","ref":"t2"},
    {"use":"ReminderSelect","ref":"w1"}
  ]}
}
```

只有「失败了叫我」授权设置提醒。宿主核对 `w1` 的真实条件，仅展示当前状态。组件建议没有再执行一次命令的含义。若提醒写入失败，仍可展示右侧进度并在原处显示失败。

### 上下文与对象解析

1. 唤起时取当前连接、页面对象、引用的历史记录。每句话开始时记住可见组件、顺序和选择，给候选分配短引用。一个短引用只在该次交互和版本内有效。
2. 优先明确指定的对象，再看显式引用、正在操作的控件和页面、上次明确对象。用 CLI 取得的快照和历史按标题、原题、近期访问、项目和时间检索。跨 Space 查可见范围，已归档默认从工作列表排除，在历史检索中保留。
3. 候选足够少时只发标题、状态、来源短句和短引用，首轮上限建议 8 项。此限制只用于模型上下文。先在完整目录上解析明确的竞赛轮次、字母、会话和请求，Q 等排在第八位之后的目标也能直达。复杂历史问题按匹配项展开必要原文。命中低或同名时生成选择器。没有证据就说明已知范围。
4. 展示建议只能引用本轮可见对象、已核对的命令结果与允许的组件。缺失的必填参数变成对应控件。动作一旦发送便有固定目标。后来切换页面只影响下一次指令。过期更新放到原历史，不抢新页面焦点。

管家单独选择 Agent、连接和模型。举例来说，Codex 可以担任管家，目标项目仍用自己的默认 Agent 和工作目录执行登录页任务。切换管家 Agent 时，从 Cala 的事实与未结委托恢复必要上下文，不跨提供方复用原生会话 ID。没有配置时沿用现有连接选择器。Agent 不可用时，保留已绑定的查询和控件，不自动切换到其他 Agent。

## 4　完全 A2UI，控制成本

按 [A2UI 消息](https://a2ui.org/concepts/messages/) 和 [自定义组件目录](https://a2ui.org/guides/defining-a-catalog/) 设计。协议版本 `1.0`，Cala 目录 `urn:cala:workspace:v1`。官方协议、Cala 目录、模型建议是三个不同层次。

- **固定在客户端**　目录对应的 React / Base UI 实现，语音、键盘、路由桥接和主题。随构建产物携带首帧声明。输入、历史筛选、占位、失败、选择与业务内容均可由目录表达。模型无法远程开启麦克风。
- **固定在 Core**　A2UI 消息构建、绑定与动作映射。带问题的界面会持久化等待状态，展示组件可以独立返回。模型只选可组合的业务组件，Core 填入控件状态、原始内容和合法操作。按任务只给模型与之相关的名称、简述、参数类型及少量引用。完整目录留在程序侧。
- **可变化**　组件顺序、行列、目标、过滤、显示内容和追问。普通状态只发 `updateDataModel`。重排改父节点的孩子 ID，保留其他控件实例。听到「只留进度」时，直接卸下其他可见项，已设提醒保持生效。
- **生命周期**　一个活动交互对应一个 surface，快捷浮层和管家面板接管同一个编辑状态，Go To 独立。面板背景历史可有独立只读 surface。预置首帧和 Core 确认只触发一次创建。回看历史以事实和当前目录重新组装，旧的 surface、动作参数和原始模型输出均不重放。
- **协议边界**　会话层持有 `surfaceId + revision`、绑定和动作。客户端先检查目录及组件，再按批次检查树、引用、允许动作和目标。对于未支持的组件，优先降到通用状态与原对象链接，不显示假成功。冻结的决定详情没有回答动作。

**Token 核算**　目标是减少 Bot 规划调用和每次的输入输出。A2UI 的传输字节与模型 Token 单独计量。语音转写耗时和实际业务 Agent 的 Token 另计。对照方案见[验收](acceptance.md)。

## 5　语音与响应时间

从 [VoiceInput](../../../../desktop/src/shared/session/VoiceInput.tsx) 抽出共享录音控制，保留 Session 原本的手动录音流程。[speechWorker](../../../../desktop/src/shared/session/speechWorker.ts) 现有路径是本地模型、录完再识别。自动断句、首句缓冲和临时结果需新增。

```mermaid
stateDiagram-v2
  [*] --> 就绪
  就绪 --> 收音: ⇧⌘K 且已配置或手动点麦克风
  就绪 --> 键入: 打字或语音未就绪
  收音 --> 键入: 开始组词或粘贴
  收音 --> 识别: 句尾或点击结束
  识别 --> 收音: 继续补充
  识别 --> 解析: 最终文本
  键入 --> 解析: 确认
  解析 --> 结果: 补选或执行
  结果 --> 收音: 短时续说
  结果 --> 就绪: 到达目标或超时
  收音 --> 就绪: 取消或静音超时
```

发起设备采集时并行准备已安装的识别模型。音轨可用后先缓冲 PCM，再等模型就绪。权限弹窗前无法采集，未开麦时波形保持静止。用现有音量分析加环境底噪与停顿检测判断句尾。以最终转写为准。首版先保证首句和自动执行。临时转写仅在本机负载允许时对最近的短音频分段识别，过慢就只显示波形与最终结果。限定一个在途预览，最终识别优先。

每次开麦或打断递增本地代次。过时结果在发动作前丢弃，不能取消已经成功写入的业务。与 Session 共用一个麦克风占用状态。音轨、计时器和音频缓存在停麦时释放。已安装的识别模型可短时复用，移动设备后台立即释放。

## 6　历史在哪里产生

```mermaid
sequenceDiagram
  participant U as ⇧⌘K / 管家面板
  participant C as Cala 宿主
  participant A as 管家 Agent
  participant L as Cala CLI
  participant H as 执行机
  participant P as 手机 Session
  U->>C: 提交 Tide 登录页委托
  C->>C: 保存指令与委托 ID
  C->>A: 在管家会话提交指令
  A->>L: project create，键 K1
  L->>H: 创建项目
  H-->>L: 项目 ID
  L-->>A: 项目 ID
  A->>L: topic start，键 K2 和项目 ID
  L->>H: 启动 Topic
  H->>H: 业务提交、回执和活动记录
  H-->>L: Topic、Task 引用
  L-->>A: 受理结果
  A-->>C: 结果引用与展示建议
  H->>H: request.pending 原问题
  P->>H: 直接向有权访问的原任务提交选项
  H->>H: request.answered 和决策记录
  H->>H: 继续执行、完成事件
  C->>L: 查询工作区历史
  L->>H: 由工作区接口聚合原生历史
  H-->>L: 决定与后续事件
  L-->>C: 按引用归组
  C-->>U: 同一件事的指令、选择和结果
```

图中两台 Core 可以是同一进程。手机只向已连接且允许写入的执行机提交。跨主机可读的对象并不自动可写。

**写入点**　执行机的业务事务同时写 `activity`。已有任务事件只记录可检索摘要和来源 ID，详情从原事件取证。没有对应事件的改名、创建、访问、查询、配置差异，由负责该行为的程序记录。Bot 对话和命令在连接的 Core 保存。客户端只为实际到达、设备本地设置等 Core 看不到的已完成操作补报。UI 点击与服务端事实不各记一次成功。

**跨端**　当前是[单用户 Host 和配对设备](../../../api.md#设备配对)。连接同一 Core 的设备共享一份管家记录。授权设备信息由认证层传递，具体入口另记。远端只返回允许查看的业务历史，默认不把远端的其他私人管家对话、查询和访问记录带到本机。直接设备能看到同一任务的业务决策。更换独立 Core 不合并私人历史。

**回填**　竞赛采用由 [races::decide](../../../../crates/cala-core/src/api/races.rs) 直接写入 `races.decision`，只扫描请求事件会漏掉。新决定在同一事务写一次活动。旧决定缺时间时在所属 Topic 的历史中按轮次显示「时间未知」，不伪造时间线，详见[竞赛契约](contracts.md#竞赛与会话)。首次升级按执行机事件 ID 分批读取有证据的提问、回答、过期和关键执行结果，与实时写入用同一个去重键。按当时时间展示，来源未知就标未知。历史缺原题则显示仅有的回执。不能还原的操作、操作者、理由、原始配置和旧搜索一律不补猜。回填不触发新提醒。

## 7　执行一致性

- **分步**　管家在接收指令时持久化委托。Agent 执行 CLI 时每步带独立 UUID，Core 在转发或提交前登记操作键。项目创建成功后用回执中的项目 ID 继续。只有用户要求时才建 Topic、启动、跟进。步骤受理和任务完成分别记录。
- **原子性**　当前 Topic 启动能和回执同事务提交。[项目创建](../../../../crates/cala-core/src/api/workspace.rs) 先准备目录，当前 HTTP 回执可能晚于项目提交。将成功回执和活动引用带入项目事务。目录准备按稳定操作 ID 认领同一路径。仅恢复本次操作创建的托管目录，用户提供的目录不清理。落库前崩溃先核对该步与目录，再继续。
- **断线**　同一请求重传沿用原键。结果未知先查目标主机回执与实际对象。已知失败、确认未产生副作用后，用户明确重试才生成下一尝试。已有任务启动失败走其恢复路径。
- **审批与回答**　原请求第一份有效提交获采纳。私密组整组隐去，审批保留原动作 ID 与实际范围。授权写给 Agent 后等待执行事件。交付不明的审批绝不自动重放。后续变更交给新的操作。
- **跟进**　Topic 的状态受竞赛结果影响。只在执行机的 `topic_states` 成为 `done` 时发送 Topic 完成提醒。会话按本轮事件判断，不能把一个候选完成当成整个 Topic 完成。竞赛采用也触发聚合状态复核。由连接的 Core 持久化一次性条件和目标执行机游标。注册时取高水位、复核当前状态、追赶水位之后的事件。按目标分组读取，命中后条件更新和通知写入同一事务。用同一条提醒记录同步已读。离线期间不保证实时，重连后补查。外部通知服务不在方案内。

## 8　存储、演进与故障

[SQLite 现有结构](../../../../crates/cala-core/src/sqlite/schema.sql) 里 `events.task_id` 可为空。仍建议将活动索引单独存放，避免每次检索、访问和临时管理动作进入所有现有任务事件消费者，也便于按时间、项目、决策分页。只加三张表，详见 [DDL 草案](activity.sql)。不新增聊天数据库、向量库、消息总线或常驻模型服务。

应用 [Db::open](../../../../crates/cala-core/src/sqlite.rs) 的现有迁移策略，当前版本 10 已用于 `topics.worktree_path` 及唯一索引。若无并行迁移，拟用 11 并同步更新版本上限。还须保留启动时独立加载的 `api/races.sql` 视图。新库和旧库都走同一段增量建表，避免在初始 schema 与迁移重复创建。先升级 Core 的读取与记录能力，再开前端。Go To 独立可用，不受 Bot 开关影响。旧程序不能直接打开更高版本库，回退程序前使用升级前备份并核对增量写入。

主库是单连接互斥。不得持锁等待模型、网络、文件系统或生成组件。分页、逐批回填、按需加载详细证据。决策、授权与重要写入默认随工作区保留。普通查询和访问也保留并按组折叠。撤销设备访问后失去读取能力，客户端清理该连接的缓存。删除原数据时同步清理相应可识别摘要、检索内容和从属缓存，不能靠旧历史恢复被删内容。
