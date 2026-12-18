# Cala Bot · 接口与数据契约草案

[总览](README.md) · [交互设计](behavior.md) · [架构](architecture.md) · [CLI 命令](cli.md) · [验收](acceptance.md)

下列 Bot 接口与数据表均为**拟议新增**。现有调用以 [API Contract](../../../api.md) 为准。此稿不改变线上协议。

## 1　标识与归属

| 名称 | 生命周期与用途 |
| --- | --- |
| `host_id + seq` | 一条已提交的历史记录，属于保存它的 Core。跨端引用不靠标题 |
| `target_host + space_id + project_id + topic_id + task_id + request_id` | 业务对象，在需要的层级截断。配合事件 ID 定位原文。来源 Core 与目标机可能不同 |
| `race_id + root_task_id` | 与执行机和 Topic 一起指向一轮竞赛内的候选。候选字母只是 `roots` 顺序上的显示标签。子会话另存自己的 `task_id` 和 `request_id` |
| `flow_id` | 一次委托或独立操作的 UUID。各步骤及其后续事件共用。新指令开新 flow，`parent_ref` 关联原记录 |
| `operation_id` | 一步实际写入对应的 UUID。网络重传不换键，业务上新的尝试另开键 |
| `surfaceId + revision` | 客户端临时界面与版本。每批修改递增。切换入口可以复用，关闭后失效 |
| `ref` | 当前界面内的短引用。Core 映射到完整对象，客户端或模型不能把字符串拼成请求地址 |

设备名称来自认证信息。客户端可声明 `origin`，用于区分 `quick.voice`、`quick.text`（均为管家浮层）、`bot`（面板）、`goto`、`cli`（终端直接发起）、`board`、`session.mobile`、`session.desktop` 等入口。Core 认定 `actor` 为 user、agent、rule、system、external 或 unknown。管家调用 CLI 仍保留管家来源，不能重复记一条终端动作。设备不等于独立账户。转发时只携带有权传递的来源和关联 ID。

## 2　HTTP、Cala CLI 与 A2UI 分工

以下为扩展协议草案。首版已实现的路由和消息请以[实现记录](implementation/README.md)为准。

桌面、Web 和手机的管家页面只发送 A2UI 动作、查询委托进度和回报界面结果。Bot 通过[真实 Cala CLI](cli.md)读取、改变工作区。界面动作直达管家会话。CLI 只处理业务数据。Go To 的输入不创建 surface 或 flow。

| 方法与拟议路由 | 语义 |
| --- | --- |
| `POST /v1/bot/actions` | 接收一次已提交的 A2UI 动作或宿主回执。返回有序的 A2UI 消息和新版本。打开历史、翻页与筛选由 Bot 执行对应 CLI 读取，不生成操作历史 |
| `GET /v1/bot/flows/{flow_id}` | 取已接受的动作、待补项、步骤、结果引用。慢调用或断线后按需恢复，按当前目录重建 UI |
| `POST /v1/bot/send` | 发送管家指令。Agent 的界面描述随会话回复返回，详见[选择与续办](a2ui.md) |
| `GET /v1/activity`、`GET /v1/activity/{seq}` | 本机历史摘要和单条详情。允许的一跳代理只访问执行机本地的可共享业务记录 |
| `GET /v1/workspace/activity`、`GET /v1/workspace/activity/{host_id}/{seq}` | 工作区合并列表和详情，权限和设备状态沿用 [统一读取](../../../api.md#unified-workspace-reads) |
| `POST /v1/activity` | 只补报程序无法看到的已完成客户端行为，例如成功到达、设备本地偏好变化。不能写入决策、批准、任务成功等业务事实 |
| `GET /v1/bot/watches` | 当前连接的跟进和未读结果 |
| `POST /v1/bot/watches`、`PATCH /v1/bot/watches/{id}` | `watch` / `read` 经 CLI 创建、修改、停止、标已读。只返回真实跟进状态，不转回管家动作入口 |

新增路由复用现有鉴权。语义指令和写动作带 `Idempotency-Key`。新路径需显式接入去重逻辑，当前 [receipts 中间件](../../../../crates/cala-core/src/api/receipts.rs) 只覆盖特定代理路径。动作接收键与实际执行步骤键分开。客户端生成动作键，服务端按键与请求指纹保存接收结果和 `flow_id`。同键同内容返回同一 flow。同键不同动作或参数返回 409。指纹不含随重连变化的时间和界面版本。密钥不进历史。

### 一次新指令

下例的 `message` 才是 A2UI 上行消息。外层是 Cala 会话上下文。记录、Task、请求短引用沿用[消息示例](history.jsonl)。示例 ID 在正文中缩写。

```json
{
  "revision": 3,
  "catalogId": "urn:cala:workspace:v1",
  "origin": "bot",
  "message": {
    "version":"1.0",
    "action":{
      "surfaceId":"bot-42",
      "sourceComponentId":"reply",
      "name":"command",
      "timestamp":"2026-12-16T14:37:08+08:00",
      "context":{"text":"再加一种手机号登录","contextRef":"mini:423"}
    }
  }
}
```

- 首次请求随预置首帧的版本、当前页面引用和终端能力一起送达。Core 根据同版初始声明建立绑定。后续动作只传变更和所需引用。涉及写入时以服务端最近一次下发的组件、有效动作与最新目标状态为准。
- 快速完成用 200 返回 `{flow_id,base_revision,revision,messages[]}`。慢路径先持久化指令，202 返回同结构与当前等待状态。客户端在此 flow 未结时短轮询，关闭后停止轮询，Core 继续处理。已受理的原始文本只归入一个命令。
- 同一 surface 串行应用消息批次。接收端校验基础版本并一次提交界面。发现缺口用最新 flow 重建。过期或已关闭 surface 的结果照常记录但不抢焦点。新的设备打开同一条记录会获得新 surface。
- 新提交遇到版本冲突返回 409 和当前对象引用。请求已回答或过期时收为只读。422 返回需修正的字段，无法访问执行机沿用 503，结果不明沿用 `delivery_unknown`。失败不清空输入。
- 在决定详情里继续时，Core 解析 `mini:423` → 原问题 → 原 Task。先拉取当前目标并校验归档、竞赛状态和会话可写性。只读时原位显示可选目标，用户选定前不发送。原会话可写且已空闲时经 `cala task reply` 提交 并设 `expected_idle:true`。若已转入运行，明确需要追加到当前轮次才按能力携带 `expected_turn_id` 使用 `steer`。冲突时让用户选择现有可用方式，不偷偷改成新一轮。

## 3　历史读写

### 一条历史记录怎么形成

[建表草案](activity.sql) 只新增三个表。历史表 `activity` 保存紧凑的事实和来源。管家步骤表 `bot_step` 支撑断线恢复，一次性提醒表 `bot_watch` 负责消费游标和已读。原项目、Task、Session、requests、events 与 peer_operations 仍各自持有权威状态。

| 事实 | 唯一 `source_key` 示例 | 正确的记录点 |
| --- | --- | --- |
| 接受管家指令 | `command:<action-uuid>` | 连接 Core 接受最终文本时。进度查询附上当时的范围、时间与结论，必要时保存可见摘要 |
| 真实创建、改名、归档、设置变更 | `op:<operation-uuid>:<effect>` | 执行机对应业务事务内。对未经管家的写入也分配操作 ID，同一 API 批量改变多个对象时加稳定对象标识 |
| 待回答与已回答、委派、关键生命周期 | `event:<native-event-id>` | 执行机写原事件的同一事务内。已有事件的业务变化只按这一种键记录。回填使用完全相同的键 |
| 设备实际到达、已提交的本地更改 | `client:<device-scope>:<action-uuid>` | 到达或保存成功后，客户端异步提交。离线时在原连接下暂存最小待报项，重用相同键 |
| 核对、失败与明确后续 | `step:<operation-uuid>:<transition>` | 连接 Core 写步骤状态变化。成功有原生事实时归为该步骤的技术回执，不在时间线上重复展示 |
| 管家提问与选择 | `ui:<questionId>:asked`、`ui:<questionId>:resolved` | 管家问题归属委托。回答、取消、过期共享唯一终态。有效回答写入决定和续办步骤。原生 Task 请求仍走 `event:` |
| 提醒触发 | `watch:<watch-uuid>:fired` | 连接 Core 更新跟进行并写通知的同一事务，`fired_ref` 指向触发事件 |

被服务器接受的取消、报错、超时、补偿和纠正可回看。无用户意图的 GET、遥测和临时渲染没有活动记录。原生 Task 事件能关联时，按执行轮次关联到 flow。跨请求通过 `operation_id`、原请求 ID、明确的 run/turn 关系传播。无法还原时保留独立记录，不能按相近时间猜测因果。

**跨入口例子**

| 时间 | 事实 | 用户看到 |
| --- | --- | --- |
| 14:18 | 看板提交 `topic.renamed` | 「Cala / PDF 导出」已改名。展开可看旧名 → 新名 |
| 14:30 | `command.submitted`、`project.created`、`topic.started` 及任务开始证据 | 同一个委托下的项目与 Topic 两个结果。只有受理没开始时写「已提交」 |
| 14:32 | 手机原会话提交 `request.answered` | 选中「邮箱验证码」。历史行与「决策」结果引用同一条记录 |
| 14:33–14:36 | 恢复执行和该轮完成 | 在决定下显示后续。只有收到继续的证据才显示「继续执行」 |
| 14:37 | 从详情发送下一条 `command.submitted` | 新 flow，`parent_ref=mini:423`，原决定仍可查看 |

### 决策的证据

- 原题使用 `(target_host,task_id,request_id)` 关联 `request.pending.payload.interaction` 与 `request.answered.payload.reply`。按问题和选项原始 ID 映射标题、顺序、选中项和授权范围。公开的选择摘要写进可检索字段，完整原文按需读。以原始请求成功回答为准，`expired`、`answering`、失败或悬而未决不算已作决策。
- 对有选项的普通决策，新增**可选**的附言入口，默认收在更多操作。只在本人明确附理由时，随同动作传给 Core，存入对应历史记录的 `data.reason` 与 `source_ref`。不修改提供方原回答格式。语音里附带理由也须与原话逐字对得上。补充说明另存后续记录。后端需要把来源、操作 ID 和可选附言沿提交链传到最终成功写入点，跨重启在确认交付前不发布。
- 任一问题标为 `secret` 时沿用[原始请求脱敏规则](../../../api.md#approvals-and-questions)，整组不写题目、答案、理由或可反推内容，只保留「已私密回答」及必要时间与定位信息。管家不接收该类输入。审批详情以允许展示的原始范围为限，审批受理与实际执行分开。
- 对无原题的明确选择，例如「在两个项目中指定 Studio 的 Atlas」，保存当时向用户展示的候选、用户选择及确认动作。默认项目匹配只记录使用的默认值及来源。显式规则选择附规则版本和公开依据。没有证据的模型解释不能成为历史理由。
- 只读列表基于 `is_decision=1`。详情返回 `{ref,at,actor,origin,target,question,options,selected,reason?,outcomes[],current,sourceRef?,related[]}`。展示当时的事实。`current` 标记新鲜度，`related` 区分补充、继续和明确替代。

### 竞赛与会话

采用[原生竞赛接口](../../../api.md#topic-竞赛)。不新增竞赛写接口或通用执行按钮。

| 需求 | 数据源与约束 |
| --- | --- |
| 找到本轮、B 或 Q | 目标机快照 `topic.races[]` 的 id、kind、roots、commander、decision，以及会话的 `race_state`。只在同一轮内按 roots 顺序换算字母，协作组用子会话实际 ID 定位提问。跨轮、跨机同名时先限定范围 |
| 查看结果 | `GET /v1/races/{id}` 只给候选状态和摘要。选中项取自同次刷新后的 `races[].decision`。详情用 DecisionDetail、ObjectLink、CommandInput 组合，打开「全部会话」复用目录。历史页没有采用动作 |
| 采用或保留原方案 | 管家定位原[竞赛控件](../../../../desktop/src/shared/topics/RaceRound.tsx)，由原控件向 `POST /v1/races/{id}/adopt` 提交原生根任务 ID 或 `original`。遇到 `changed:true` 就停在原确认界面。仅用户明确确认后带 `confirm:true`，参数已改变，分配新的操作键。仍有活动任务或未决子赛时不采用 |
| 继续 | `inactive` 拒绝发消息、恢复、提交旧问题。已采用顶层候选按当前快照判断可写性。执行组竞赛采用后候选全部只读，若要继续则让用户选原指挥会话。未采用的 `candidate` 必须明确指向该候选，不能替代主工作区 |

**记录采用**　在 [decide](../../../../crates/cala-core/src/api/races.rs) 的业务校验、必要的改动应用成功之后，紧邻事务提交前写 `activity`。本机唯一键 `race:<id>:decided`，`is_decision=1`。复用 `data` 保存当时范围和顺序、方案引用、采用值、来源和明确的理由引用。重试同一结果不重复记录。确认提示、被拒绝或事务回滚均无成功决定。选择者由实际调用来源认定，不能只看 automatic 标志。

**旧数据**　[竞赛表](../../../../crates/cala-core/src/api/races.sql) 没有决定时间和操作者。已知选择按 Topic、轮次在历史竞赛里读取。缺时间的旧记录不强塞进要求 `happened_ms` 的新表，也不纳入「昨天」等时间过滤。选择证据和当前状态分开。成员模型如缺历史快照就不当作当时配置显示。

**状态**　Topic 取执行机 `topic_states`。单个竞赛结束、全部候选执行完、已采用、Topic 完成、Git 已合入是不同事实。只有已完成且符合原生 `mergeQueue` 判定的 Topic 进入待合入，候选和只读会话不能当作合入目标。Git 的 checking 与 unknown 各自显示。待采用不会凭空增加顶栏请求数，自动选择时先显示等待指挥。

### 分页与同步

`GET /v1/workspace/activity?tab=decisions&q=登录&limit=40` 可带 `host_id,space_id,project_id,from_ms,to_ms,origin,flow_id`。返回 `items,older_cursor,after_cursor,coverage[]`。每台设备报告 online、stale 或 unavailable，以及已知的同步时间。跟进分段直接取 watches。

1. 初次读取为每个可用执行机记 `ceiling=max(seq)`。原生查询按 `seq <= ceiling`，再按 `(happened_ms,seq)` 严格向前翻页。全局按 `(happened_ms,host_id,seq)` 倒序合并。只推进各主机**实际消费**的末行，不能跳过已取但未展示的项。时间线客户端反转后显示。
2. 新增读取另用每主机 `seq > after` 按写入次序追赶，收到后按记录引用去重。补录的旧记录进入历史位置，用锚点维持视区。若补录在已加载范围之前，合并进后续冷页或刷新该查询的高水位，以免旧页永久遗漏。跨机时钟不同，因果顺序用引用和步骤号。
3. 过滤、连接或可见范围变化重建游标。执行机缺失时不越过它的未读位置。首次接入新主机、游标回退或恢复备份时重新取该主机首屏。所有查询走单跳，本地与对端不会互相递归。
4. 首版在限定的时间、项目或决策范围内先筛索引，再对已脱敏的标题、原题、选择、理由等摘要做标准化包含匹配。搜索防抖，取消过时结果。按批扫描避免长时间持有数据库锁。实测有瓶颈再考虑 SQLite 检索扩展。

## 4　执行与恢复

**执行边界**　Agent 对工作区的业务操作通过 CLI 完成。表单和导航由会话与前端接收。表中 HTTP 路径用于核对 CLI 最终访问的原生路由。用户在原会话、卡片或竞赛界面接管后，按该页面的原有路径操作。两类入口在业务事务内统一记录。

- 自然语言委托由当前配置的外部 Agent 执行 `cala --json`。已绑定操作由宿主直接运行同一 CLI。两者互斥。调用身份绑定发起设备与 `flow_id`。参数和业务正文的形状见[命令映射](cli.md#命令映射)。`--host` 是目标执行机，`--key` 对应步骤的 `operation_id`。命令行显示与 stderr 不参与状态判断。
- CLI 的 `--json` 模式提供机器可读的 HTTP 错误状态、响应正文和传输错误。保留业务错误码及待核对状态。Bot 不直接访问业务路由或业务表。重连后不使用当前搜索目标重建已发命令。
- 同机历史依据步骤键关联。跨机时沿转发路径传递同一操作键，使用 `target_host + operation_id` 关联原生事件与委托。CLI 自身不额外写一条成功历史。

| 动作 | CLI 对应的业务路径 | 判断成功的依据 |
| --- | --- | --- |
| 新建项目 | `POST /v1/projects`，显式 Space，默认省略 workdir | 目标机项目 ID 与实际归属 |
| 创建并开工 | `POST /v1/topics/start`。草稿用 `POST /v1/topics` | 返回 Topic 和入口 Task 表示受理，实际开工看 Task / 事件 |
| 已有 Topic 加会话或竞赛 | 复用当前卡片「＋」和协作表单。已有 Topic 竞赛使用 `POST /v1/topics/{id}/races` | 保留原 Topic ID。创建新 Topic 同时竞赛才用 `POST /v1/topics/start` 加 `race` |
| 查进度 | `GET /v1/workspace/spaces/{id}/snapshot`，必要时取 `GET /v1/events?task_id=…&tail=true` | 快照 + 可核对的运行、问题、失败、终态摘要。看板 working 可能含草稿 |
| 回答 / 审批 | `GET /v1/tasks/{id}/requests`，`POST /v1/tasks/{id}/requests/{request-id}/respond` | 同一条请求已回答。审批和私密内容始终由原会话操作 |
| 核对与继续 | `GET /v1/operations/{id}`、原 Task、原请求、`reply` / `steer` / `resume` | 恢复前先核对意图、提交回执和当前轮次。能代理的调用使用同一目标机前缀 |

**状态**　按实际收到的命令逐步登记。Core 从管家上下文取得原授权和委托，写入前要求稳定的 `--key`。同一委托出现待核对的写入时，先核对该步，不能用新键绕开。Agent 的回复和组件建议均不触发第二次分派。`ready → sending → accepted`。明确失败为 `failed`，无法确定为 `unknown`。未派发步骤可取消。下游步骤依赖上一步的真实结果。写事务不跨网络。原始意图与可重试参数分离，保存恢复所需最小参数，结算后清掉步骤参数。原设备权限或执行机连接失效时暂停，不能用更高权限代为执行。

- 收到超时或 502 时，查询同一主机的 `operation_id`。finished 按原 status 和 result 结算，pending 继续查询，delivery_unknown 及 404 结合真实对象检查。只读核对和明确重试是两个动作。不可确定的外部副作用留在「待核对」，不承诺跨网络恰好一次。
- 新建项目在准备托管目录前使用该步的 UUID，项目与 Space 关系、活动条目、成功回执同事务提交。对已经提供原子回执的 Topic 启动不再额外调用 run。已存在 Task 时只操作原 Task。
- 用户指定一次性提醒时，同一目标与同一条件只保留一条活动规则。先读执行机水位，再核对任务状态并消费之后的事件。目标已满足时直接给结果。改条件时关闭原规则并以新水位注册，关闭不终止任务。命中和取消用条件更新竞争。通知与游标同事务。重连跳过回填产生的旧事实，需覆盖断线期间真实发生的事件。
- Task 跟进用 `turn_ref` 绑定指定执行轮次。未拿到提供方轮次号时可用本轮启动事件引用。尚未开始的任务绑定下一次启动。相同任务的不同轮次各自处理。Topic 跟进使用真实聚合状态。归档终止跟进。中断与失败按条件匹配，不能显示完成。需等待用户操作时优先回到原请求。

## 5　组件目录与消息

[目录草案](catalog.json) 遵循 [A2UI 1.0 Catalog Definition](https://a2ui.org/specification/v1_0/catalog_definition.json)。目录在客户端与 Core 一同发布，协议兼容版本内只增可选字段。破坏性变化使用新目录 ID。构建时固定协议定义，运行不依赖访问文档站。

| 组件 | 绑定与允许的操作 |
| --- | --- |
| Column、Row、Text、Button | 组合与文字。按钮只分派已知界面操作，不能直接调用任意 API |
| CommandInput | 管家浮层、面板、继续三种呈现，共用 command。Go To 独立。本地实际收音状态覆盖装饰 |
| HistoryFilter、ActivityList | 过滤、搜索、滚动续载、按引用打开记录 |
| DecisionCard、DecisionDetail | 只读，分别允许 openRecord、reveal。继续使用独立 CommandInput |
| ProjectPicker、TopicCard、TaskProgress | 选定真实项目、打开 Topic 或 Task。变化只更新绑定数据 |
| RequestForm | 只接受活跃、可公开的普通问题。临时选择留在本机，明确提交才发 answer。按服务端绑定分发给原管家或原 Task，两条路径互斥 |
| ReminderSelect、OperationRow | 设置条件，核对、查看、重试或回原对象。根据实际步骤状态只暴露适用动作 |
| ObjectLink、Feedback | 导航、等待、空态、失败、陈旧与旧版本降级 |

[choice.jsonl](choice.jsonl) 展示一次管家追问、选择回传和只读决定。短示例中的 `q7` 代表唯一问题 ID，与界面 ID 和 Task 原生请求 ID 各自独立。

[history.jsonl](history.jsonl) 是独立的 16 条双向协议示例。第 1–5 行从时间线筛选并打开登录决策，第 6–7 行组装只读详情，第 8–12 行新增一条继续指令和回执，第 13–16 行定位原题后关闭。为便于检查，仅保留 Tide 一组数据。绑定编辑先在本机完成，示例省略 HTTP 外层和逐字输入。

目录定义控件的消息结构和允许的事件名，领域对象与动作参数由 Core 的类型校验和状态判断约束。只依赖 JSON Schema 不能证明目标仍有效。旧版 [surface.jsonl](surface.jsonl) 是第二版基础控件拆解，使用不同目录，保留作成本对照。
