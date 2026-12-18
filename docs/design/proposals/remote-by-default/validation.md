# 现状实测、迁移与验收

[提案总览](README.md) · [Mesh 与失败语义](protocol.md) · [Bot 同步规则](bot.md)

## 升级前的基线

升级后的结果见[运行与验收记录](implementation.md)。

基线为 `6d4f3c7`。离线构建调试版 `cala-core` 和 `cala`，使用[现有多机测试工具](../../../../scripts/smoke_peers.py)启动本机回环上的独立 Core。各自有独立数据目录、端口、身份和数据库。手机使用与 iOS 同类的配对凭据。Bot 由[测试用 Agent](../../../../scripts/fixtures/codex.py)驱动，执行 Core 注入的真实 CLI。未操作实际手机、远程电脑或生产服务。以下结果只验证现有版本。

### 两台 Core

令 A 为 MacBook，B 为 mini。在 B 生成邀请，通过 A 的 `POST /v1/peers` 配对。再从 A 生成另一份邀请，用 `POST /v1/pairing/claim` 取得手机凭据 P。两机都有原生 ID 为 `inspiration` 的默认项目。

| 用哪个身份做什么 | 结果 |
|---|---|
| P 请求 A 的 `GET /v1/workspace/spaces/personal/snapshot` | 200，看到两条 Inspiration，其中一条的 hostId 指向 B |
| P 经 A 请求 `POST /v1/hosts/<B>/topics/start`，带 UUID 和 B 的原生项目 ID | 403，返回 `Manage devices on the host` |
| 换成 A 的管理凭据，原请求连续提交两次 | 200，两次结果相同。A 上 0 条 Task，B 上 1 条 |
| 另取 B 签发的手机凭据，直接请求 B 的 `POST /v1/topics/start` | 200，B 上新增 1 条 |
| P 调 A 的 `POST /v1/bot/send`，给定 B 的 host 和项目。当轮执行 `cala --json bot attention --space personal` | CLI 成功退出 |
| 同一轮执行 `cala --json --host <B> topic start inspiration via-bot` | CLI 退出码 1，HTTP 401。B 仍只有前两条 |

由此可以定位到**入口授权和 Bot 动作范围**。同一对 Core 的线路、目标机启动和重复创建保护都能工作。原始 401 来自这次 Bot 命令，不能据此判定手机已失去配对。

### Bot 对话和记忆的边界

在两台新启动、已配对的 Core 上各创建一段独立委托，使用测试 Agent 生成一条追问和一条普通回复。P 配对 A。A 的个人看板同时显示 A、B 的项目。

| 当前读取 | MacBook A | Mac mini B | 手机凭据 P 经 A |
|---|---|---|---|
| `GET /v1/workspace/activity?tab=chat` | 只见 A 的委托 | 只见 B 的委托 | 只见 A 的委托 |
| 两条消息的本地序号 | 1、2 | 1、2 | 1、2 |
| 在 A 存入一条 global 偏好，再读 `GET /v1/bot/memory` | 1 条 | 0 条 | 1 条 |

P 经 `POST /v1/bot/actions` 回答 A 的追问，重复提交拿到相同回执。A 上同一条消息的 pending 从 true 变为 false，序号仍为 2。用 `after=2` 查不到这条已变更的旧消息。**仅按序号合并会混淆来源，仅追新增行又会漏掉原地修改。** 这是对接口的验证，未据此断言现有界面一定丢失更新。

### 二十台 Core

A 连接 19 台执行机。只在其中一台创建额外的 Space `Remote-only`。个人看板共返回 20 个同名项目，能区分 20 个键。手机直读 A 的 `GET /v1/spaces` 找不到这个额外的 Space。停止一台执行机后，第一次刷新保留 20 条项目并报告 1 台不可用。

| 无业务负载的回环请求 | 观测值 |
|---|---|
| 首次读个人看板 | 19.7 ms |
| 后续 20 次读取 | 中位数 10.52 ms，P95 11.24 ms |
| 停掉一台后的首次读取 | 9.82 ms |

仅用来检查目录完整性、去重和缓存路径。数据量很小，无法据此推断真实手机、广域网或大量 Session 的性能。

## 具体改动落点

| 现有边界 | 建议改动 |
|---|---|
| [认证](../../../../crates/cala-core/src/api/mod.rs#L397)对设备只取布尔值，[配对](../../../../crates/cala-core/src/api/pairing.rs#L327)会保存 device_id 和可选的主机标记 | 返回可验证的主体和授权范围。旧的 host_id 标记不足以证明允许代办。保持[通用代理](../../../../crates/cala-core/src/api/peers.rs#L10)的管理限制 |
| [配对码](../../../../crates/cala-core/src/api/pair_code.rs#L146)共享本机当前码，[Cala Pair](../../../../infra/cloudflare/pair.mjs#L22)只接收 v1/v2 | 个人邀请带固定授权策略。用新版本传独立的证书和可选公网配置。先让现有 Pair 支持新格式，再开放个人码。普通码仍可用 |
| [iOS](../../../../ios/Cala/MobileHost.swift#L25)只保存单份配对，[直连通道](../../../../crates/cala-core/src/api/pairing.rs#L157)依赖 Relay 配置，[托管 Tunnel](../../../../infra/cloudflare/worker.mjs#L22)只转发 channel | 复用[现有加密通道](../../../../crates/cala-core/src/relay/mod.rs#L63)和[线路探测](../../../../crates/cala-core/src/peers/route.rs#L61)，拆出无需公网注册的 LAN 能力。先单入口多种信道，再多入口 |
| [聚合读](../../../../crates/cala-core/src/api/federation.rs#L242)会对本机省略 host，按一个原生 space_id 汇总 | 目录先枚举各机 Space 和 Project。新响应始终保留归属，单机原生 API 仍接收原生 ID |
| [iOS 会话](../../../../desktop/src/ios/session/SessionPage.tsx#L22)对远端设置 snapshotOnly，[共享会话](../../../../desktop/src/shared/session/SessionFrame.tsx#L504)同时关掉事件追赶 | 用目标实际能力分别决定历史、刷新、回复、审批和停止。补齐发送前的目标模型、附件及创建后导航。更改 UI 开关前先打通真实动作 |
| [项目上下文](../../../../desktop/src/shared/spaces/useWorkspace.tsx#L856)过滤远端项目，[Bot](../../../../crates/cala-core/src/api/bot/mod.rs#L301)接受 host 提示 | 传完整项目引用，保持当前窗口、显式点名和消歧选择一致。同步修改[客户端跳转](../../../../crates/cala-core/src/api/bot/client.rs#L345)和[卡片](../../../../crates/cala-core/src/api/bot/surface.rs) |
| [CLI](../../../../crates/cala-core/src/lib.rs#L161)把 --host 映射到通用代理，[Bot 能力](../../../../crates/cala-core/src/api/bot/capabilities.rs#L30)只有部分聚合读与本机写 | 业务命令转成工作区动作，保留[当轮检查](../../../../crates/cala-core/src/api/bot/operations.rs#L9)和[目标问答检查](../../../../crates/cala-core/src/api/tasks.rs#L248)。目标只接受具体动作 |
| [代理](../../../../crates/cala-core/src/api/peers.rs#L396)可能返回下游 401。[iOS 原生层](../../../../ios/Cala/MobileHost.swift#L188)和[Web 适配层](../../../../desktop/src/api/host.ts#L78)会处理首跳失效 | 入口映射下游错误，保留目标与失败段。撤销 B 不得清除 P → A 的配对 |
| [离线历史](../../../../desktop/src/api/offline.ts#L293)使用 task 比较事件及保存分页 | API 比较用原生 task，缓存按授权域、owner、task 分开。草稿、上传、在途请求、阅读位置和通知跳转使用同一归属 |
| [会话合并](../../../../desktop/src/shared/bot/useConversation.ts#L9)按 id 合并、seq 排序，[未读](../../../../desktop/src/shared/bot/Conversation.tsx#L450)比较单个序号 | 按来源和记录引用去重。历史翻页、变化和已读分开维护，跟进指向原 FlowRef。单个活跃窗口继续只挂一个工作区更新等待 |
| [历史查询](../../../../crates/cala-core/src/api/bot/history.rs#L17)读取本机表，[回答](../../../../crates/cala-core/src/api/bot/mod.rs#L151)更新旧行，[唤醒版本](../../../../crates/cala-core/src/api/bot/jobs.rs#L7)在内存里 | 增加随事务提交的本机变更序号，覆盖旧消息、已读、决定、Flow 状态和删除。长轮询唤醒后按各来源水位补差 |
| [消息登记](../../../../crates/cala-core/src/api/bot/mod.rs#L222)比较完整请求体，当轮上下文含客户端状态 | 新契约按稳定业务输入、归属和主体核对消息。仅路径与临时窗口变化不能导致重复创建或覆盖已受理的窗口操作 |
| [记忆](../../../../crates/cala-core/src/api/bot/memory.rs#L103)按本机 revision 删除，[调度器](../../../../crates/cala-core/src/api/bot/schedules.rs#L222)在本机事务中推进计划 | 明确保存的记忆同步来源版本和删除记录。计划索引可以分发，调度器只消费本机拥有的计划 |

### 旧设备怎样加入

1. 选一台电脑开启「我的设备」，生成 Mesh 身份。原来每台机器已有的凭据仍单独有效，不推断互相授权。
2. 主人一次确认要加入的个人电脑、手机、共享对话和记忆范围。已允许引荐的设备可自动受理。无权限、离线或不支持的目标分别标出。未确认的记录留在原机。
3. 现有 Flow、子任务、交付和计划用本机 host_id 补齐归属。按各来源的一致快照建立首屏和增量起点，分批补历史。原线程、凭据和历史主键都保留。导入不调用 Agent，不重发通知，不触发历史计划。
4. 两机原有同名偏好按作用域和内容核对，冲突先由主人决定。两条同名计划保留各自的编号与调度机，显示来源，合并视图不会自动停掉或复制任何计划。

### 持久化和恢复

- **运行数据。** [主库](../../../../crates/cala-core/src/sqlite.rs#L44)当前上限为 13。实施时按实际版本追加一次事务迁移。增加授权范围、主体映射与撤销记录。原授权显式标记旧范围，禁止因为升级自动签发新权限。主机身份沿用 pairing_host。
- **连接数据。** [peers/directory.sqlite](../../../../crates/cala-core/src/peers/mod.rs#L163)独立存储连接资料。兼容读取旧 profile，增加可选通道信息。目标侧的授权决定保存在目标主库，目录缓存随时可重建。跨库断电用现有待释放流程和重新查询恢复。设备移除后清除对应凭据和缓存。
- **iOS。** 第二阶段将旧钥匙串条目导入为第一条独立授权，读回验证后完成迁移。中断可重复。最初只知道 A 的地址时只显示 A 已确认的路径。旧离线记录仅在能确认原配对与归属时迁移，未发出的内容保留为草稿，不自动发送。
- **共享视图。** 每个来源保留可按序号增量查询的变更记录，引用本机权威对象。其他端按 Mesh、可见范围、来源和记录引用保存投影，严禁直接导入会启动执行、关注触发器或定时调度的本机业务表。归属机恢复备份导致水位回退时只重建该来源。回填与在线更新重叠时，较旧版本不能覆盖新版本。
- **目标回执。** [原启动恢复](../../../../crates/cala-core/src/api/receipts.rs#L15)会清除本机未提交的创建记录。[创建事务](../../../../crates/cala-core/src/topic/repository.rs#L144)只在 B 执行。A 不能把转发中的创建记成本机 creates_task。旧回执按旧摘要读取，新动作带规范化版本。B 的 Task 和成功回执同事务提交。若受理后进程未启动，B 恢复时核对启动意图和真实会话状态，不能再次创建 Task。
- **Bot 步骤。** 扩展 H 的 [bot_operations](../../../../crates/cala-core/src/api/bot/memory.sql#L12)，持久化发起主体、目标、步骤、动作摘要和最近核实的结果引用。统一供[操作列表](../../../../crates/cala-core/src/api/bot/operations.rs)、[依赖等待](../../../../crates/cala-core/src/api/bot/wait.rs#L32)与[重试上下文](../../../../crates/cala-core/src/api/bot/agent.rs#L61)读取。旧记录默认本机。新远端步骤向 B 查证，收到 202、超时或 delivery_unknown 都不能释放依赖。
- **Bot 内容。** [关注](../../../../crates/cala-core/src/api/bot/history.sql#L19)的本机外键与触发器保留。远端关注按 TopicRef 和游标补增量，不制造本地影子任务。[交付文件](../../../../crates/cala-core/src/api/bot/jobs.sql#L21)保留 H 的不可变版本，读取 B 的文件时保存来源和版本。跨机项目记忆、卡片和计划保留原生历史指向。无法还原的旧链接提示重新定位，不能匹配本机同名对象。

## 发布顺序与回退

| 顺序 | 交付线 | 放行条件 |
|---|---|---|
| 1a | Core 支持目标动作、持久授权、加密 LAN 和回执。先实现单一闭环 | 真实 P 身份经 A 创建 B 的任务。断开回包后按原编号找回。旧代理仍拒绝 P |
| 1b | 统一目录、手动任务闭环、Bot 步骤、加密首跳与单入口公网 | 真实 iOS、桌面 App、浏览器与 CLI 完成下列第一阶段用例。局域网无需配置 Relay。蜂窝网络只需 A 已开放可达入口 |
| 2 | 引荐、钥匙串多授权、自动切路、多来源 Bot 时间线与跨端续聊 | P 换入口仍能打开两台电脑的原对话。A 断电后 P 能冷启动并在获准且可达的 B 上继续操作任务、另开新委托 |
| 3 | 管家身份、长期记忆、跨机关注、计划、交付和消息渠道 | 不同电脑受理的委托能用到同一份已同步偏好。多端可见的计划只由指定电脑触发，重启不重复派工 |

1a 是开发检查点。1b 完成后再对外开放新个人邀请。服务端先支持新旧两套请求，再升级入口、CLI 和客户端。目标旧版继续提供原先允许的读取或桌面操作。入口旧版则沿用单机配对。新身份不能通过旧路由绕过范围，也不能用管理身份兼容缺失的动作。

出现问题时，在读取新数据格式的版本关闭新邀请和新委托，保留已受理操作的核对与撤销。旧二进制无法打开更高版本主库。升级前备份用于隔离验证，已有新任务时采用向前修复，避免覆盖运行数据。

## 完整验收清单

下表列出设计目标。已验证的场景和剩余范围见[本轮实测](implementation.md)。

| 场景 | 通过条件 |
|---|---|
| 第一阶段 · 最小路径 | 一台 Core 时所有操作仍可本机完成。P 只配一次 A。A 获准代办 B 后，在 B 项目发送、查看流式进度、带附件跟进、审批、停止。0 次额外选设备，任务只在 B 出现一次 |
| 第一阶段 · Bot | P 说「让 mini 跑回归，再看 Linux 部署」。一个 Flow 两个独立目标。断开 Linux 后仍能打开 mini 会话。只重试失败步骤。公开问题按委托答，审批和私密输入由本人处理 |
| 第一阶段 · 选错目标 | 两机同名时点名优先。无上下文只消歧一次。B 未绑定项目、目标能力缺失、同名设备、20 个不同工作目录、远端独有 Space 都能定位。绝不落到同名本机项目 |
| 第一阶段 · 多人和撤销 | 添加第二台手机和一个单机访客。访客不能读其他机器、取得个人邀请或经 Bot 越权。撤销 P 不影响第二台手机。中途撤销 B 只影响 B。停止中的 Bot 不能派下一步 |
| 第一阶段 · 断线与重复 | 分别在转发前、B 提交后返回前、Agent 收到消息后、H 登记步骤后断网或重启。相同 key 同一结果，变更参数返回 409。两端同时审批只有一个裁决。未知投递不自动重发 |
| 第一阶段 · 网络 | 单独验证纯 LAN、已配置的 Relay、托管 Tunnel、完整 HTTPS 和 A 经 SSH 到 Linux。Wi-Fi 切蜂窝后不丢草稿。无公网入口时如实显示离线。记录首跳和第二跳实际采用的信道 |
| 第一阶段 · 规模和交互 | 用 1、3、20 个真实 Core，加入不同语言和长度的项目、长会话、积压事件及慢机。比较首屏、点击到反馈、会话追赶的 P50/P95 和传输量。单台慢机不能阻塞另一台的发送。卡片一次点击打开正确会话，旧响应不抢焦点 |
| 第二阶段 · 多路径 | P → A → B、P → B 和备用入口同时可用时只出现一个 B。拔掉 A 后按原 key 查回执、原游标追赶。没有其他获准线路时只读缓存。A → B → A 不递归。B 拒绝 P 后所有同主体路径失效 |
| 第二阶段 · 常驻 Topic | 按[双端改稿](bot-topic.md)检查首次打开、全部完成、切项目、归档关联 Topic、重启和入口切换。始终只有一个海鹦入口，项目看板不多卡，原记录可定位，打开历史不触发 Agent |
| 第二阶段 · 三端同看 | 按上方 Bot 基线重测，A、B、P 都看到两段获准对话。本机相同序号不冲突。20 台 Core 各有同名项目和并行委托，过滤、冷页和搜索都能点回正确目标 |
| 第二阶段 · 原消息变化 | P 答复 A 的追问，B 已翻到旧消息，A 同时尝试答复。只续办一次。各端更新同一行，未读、旧页锚点和草稿正确。中断增量提交后重读无漏项 |
| 第二阶段 · 入口、对话、任务分离 | P 经入口 A 回复 H 的旧消息，H 操作 B。依次断开入口、H、B，核对每次只能影响相关操作。H 掉线不影响 B 的任务。恢复后原消息不会在其他 Core 重建 |
| 第二阶段 · 权限变化 | 私有对话未选入 Mesh、目标收窄范围、共享服务器加入、丢失手机与撤销后重新配对。历史、搜索、缓存、记忆召回与文件链接按新范围隔离，旧引用不授权 |
| 第三阶段 · 多端记忆 | A 保存中文偏好，B 同步后新委托沿用。两个同名项目分别覆盖。离线改同一键后重连，冲突只确认一次。删除后旧设备上线不会恢复原值 |
| 第三阶段 · 长期任务 | 两条计划分属 A 和 B，三端均可见。关闭 A，只有 B 的计划继续触发。A 恢复按原漏跑策略至多补一次，原 Flow、交付文件和渠道消息均不复制 |

优先扩展[多机](../../../../scripts/smoke_peers.py)、[Relay](../../../../scripts/smoke_relay.py)、[Bot Core](../../../../scripts/smoke_bot_core.py)、[远端界面](../../../../scripts/smoke_remote_ui.cjs)、[Bot 界面](../../../../scripts/smoke_cala_bot.cjs)及 [MobileHost](../../../../ios/Tests/MobileHostTests.swift) 回归。诊断按操作编号关联入口、对话归属机与执行机，分别记录线路、阶段、耗时和错误。只记录核对所需的标识，不记录令牌或提示词。
