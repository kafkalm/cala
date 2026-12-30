# Cala CLI

终端、脚本和 Cala 启动的 Agent 使用同一套 `cala` 命令。Core 决定权限与业务结果，CLI 负责输入、等待与输出，[Skill](../skills/cala/SKILL.md) 提供按角色裁剪的使用指引。

```mermaid
flowchart LR
  C[Core 启动或恢复会话] -->|临时 PATH、身份、目标、Skill| A[Agent]
  A -->|原生 Shell| CLI[cala]
  T[终端或脚本] --> CLI
  CLI -->|同一套 HTTP 路由| S[执行机 Core]
  A -->|MCP| P[文件和浏览器预览]
  A <-->|Frontend Tools| U[客户端导航、设置和授权]
  A <-->|原生提问| Q[问题与决策]
```

## 从哪里开始

| 目的 | 命令 |
| --- | --- |
| 查看当前角色与目标 | `cala context` |
| 查看内置指引 | `cala skill` |
| 逐层查看用法 | `cala --help` → `cala task --help` → `cala task dispatch --help` |
| 回看会话 | `cala task read --limit 20`，下一页用 `--after CURSOR` |
| 查找和比较会话 | `cala task search 关键词` → `cala task read ID --last` → `cala task changes ID` |
| 查看或切换模型、推理强度、速度和上下文窗口 | `cala task config ID`，按需加 `--provider ID`、`--model MODEL`、`--effort high`、`--service-tier ID`、`--context-window 272k` |
| 查看与切换账号 | `cala provider accounts chatgpt` → `cala task account ID ACCOUNT`，自动切换用 `--auto-switch true` |
| 设定 Agent 默认值 | `cala agent set-defaults codex PROVIDER --model MODEL --effort high`，可用 `agent defaults` 查看或 `agent reset-defaults` 清除 |
| 在终端创建子会话 | `cala task create TOPIC TITLE --parent TASK`，在会话内可用 `--child` 挂到当前会话下 |
| 标记已读或已处理 | `cala task mark-read ID`、`cala task handled ID`。用 `handled ID --undo` 恢复提醒 |
| 查看上下文和进程 | `cala task context ID`、`cala task processes ID`，停止进程用 `cala task stop-process ID PID TARGET` |
| 查找并读取文件 | `cala task files ID --content TEXT` → `cala task file ID PATH`。原始内容可重定向，JSON 返回 `text` 或 `base64` |
| 修改 Topic 与查看变更 | `cala topic rename TOPIC TITLE`、`cala topic changes TOPIC --path FILE` |
| 管理关联来源 | `cala topic add-source TOPIC URL [LABEL]` → `cala topic sources TOPIC` → `cala topic remove-source TOPIC MANUAL_ID` |
| [管理定时任务](#定时任务) | `cala schedule list`、`cala schedule create --help` |
| 管理本机 Agent | `cala agent installations`、`versions AGENT`、`update AGENT`、`install-log AGENT`、`executable AGENT PATH`、`launch AGENT JSON` |
| 查看或调整回收站保留时间 | `cala task retention`，修改加 `--days 7`（1–3650 天，适用于本机回收站已有会话） |
| 永久删除回收站中的会话 | `cala task purge ID --yes`，清空用 `cala task purge --all --yes` |
| 将单个会话移入回收站 | `cala task delete ID` |
| 预览含多级子会话和 Fork 的范围与阻塞原因 | `cala task delete ID --dry-run` |
| 确认整组移入回收站 | `cala task delete ID --cascade`，可加 `--expected REVISION` 锁定预览范围 |
| 查看和恢复已删会话 | `cala task list TOPIC --deleted` → `cala task restore ID` |
| 追问并取回本轮结果 | `cala task send ID --if-idle --wait '补充测试结果'` |
| 从会话交给 Bot 代办 | `cala bot ask --wait '请启动登录页草稿，并告诉我任务 ID'` |
| 让 Claude 在子会话里复核 | `cala task create --child '{"topic_id":"TOPIC","agent":"claude","title":"检查兼容性","prompt":"检查登录兼容性，只反馈问题"}'`，再用 `cala task run ID --wait` |
| 单路 Fork | `cala task create '{"topic_id":"TOPIC","fork_from":"TASK","agent":"claude","title":"验证方案","prompt":"验证调研结论"}'`，再用 `cala task run CHILD --wait` |
| 从调研会话分两路对比 | `cala race start --fork-from TASK --agent claude --agent pi --branch '前缀索引' --branch '全文索引' --wait '对比查询耗时'` |
| 在当前 Topic 开竞赛 | `cala race start --agent codex --agent claude --wait '分别出一版方案'` |
| 定位项目与进度 | `cala project list` → `cala topic list PROJECT` → `cala task list TOPIC` |
| 查原生 Agent 会话 ID 和工作目录 | 在原项目目录运行 `cala project sessions`，或从任意目录运行 `cala project sessions PROJECT`。[各客户端的打开方式](agents.md#find-a-task-in-its-native-client) |
| 保存草稿 | `cala topic create PROJECT '登录页'` |
| 创建并立即执行 | `cala topic start PROJECT '登录页' --prompt '核对登录流程'` |
| 查待办和历史决定 | `cala bot attention`、`cala bot activity --tab decisions` |
| 查项目记忆 | `cala memory list --project PROJECT` |
| 查询 Bot 可用操作 | `cala bot capabilities` → `cala bot capabilities settings` |
| 查看并行进度 | `cala bot jobs` |
| 在飞书或 Lark 的 Bot 任务中回看原聊天 | `cala bot context`，用 `--cursor NEXT` 继续往前翻，用 `--scope ambient` 查看话题开始前的同群消息，用 `--attachment ID` 读取列出的附件 |
| 等上个委托创建项目 | `cala --json bot wait FLOW --until project` |
| 交付物与版本 | `cala bot files`、`cala bot files --series ID`、`cala bot file ID` |
| 定时任务和运行记录 | `cala schedule list`、`cala schedule runs ID` |
| 查看命令与 API 的对应关系 | `cala help api` |
| 调用其他 Core 接口 | `cala api METHOD /v1/… [JSON\|-]` |

大写名称表示要替换的参数。`--json` 让标准输出可解析。错误写入标准错误并返回非零退出码。HTTP 错误包含 `status`、`body`，带操作键时还会返回 `operation_id`。复杂参数可用内联 JSON。长文本和 JSON 可用 `-` 从标准输入读取。

在管家委托里，Agent 用 `cala bot progress TITLE STEP` 报告进度。只有知道真实总数时才传 `--completed N --total N`。同一句话里的独立工作用 `cala bot delegate TITLE PROMPT` 启动，补充要求用 `cala bot forward FLOW` 转交一次，明确要求停止时用 `cala bot stop FLOW`。依赖另一项的结果时，`wait` 支持 `project`、`topic`、`task`、`file`、`done`，按 `ready` 和 `objects` 取已创建对象的 ID。仅当 `pending` 为真时继续等待。

用 `cala bot deliver NAME --text -` 从标准输入交付文本，或用 `--task TASK --path PATH` 保存工作目录下的文件。修订需传 `--previous FILE_ID`。窗口导航、外观和授权由发起设备提供的 Frontend Tools 执行。

```sh
cala --json project create Tide --space personal
cala --json topic start - <<'JSON'
{"project_id":"PROJECT","title":"登录页","prompt":"检查空密码、取消和重试","agent":"codex"}
JSON
```

独立终端默认连 `http://127.0.0.1:4318`，从 `CALA_DATA_DIR` 或 `~/.cala` 读取本机凭据。可用 `CALA_URL` 和 `CALA_TOKEN` 选择其他 Core。独立终端需显式传 Task ID 或 `--commander ID`。终端使用 `--host ID` 访问已配对执行机时，命令不会沿用本地会话目标。凭据管理和跨主机代理仍由主机控制。

## 定时任务

Core 按归属和执行方式运行计划。项目或 Topic 下可选两种方式，频率由你决定。

| 执行方式 | 首次运行 | 之后每次 |
| --- | --- | --- |
| `new_session` | 使用所属 Topic 或指定的 `--target-topic ID`，缺少时创建 Topic | 在同一工作树新建 Session |
| `continue_session` | 使用指定的 `--target-session ID`，缺少时创建 Session 和所需的 Topic | 在同一 Session 继续一轮 |

会话内默认跟随当前 Session，也可用 `--session ID` 指定归属。这种计划只允许继续本会话。终端和 Cala Bot 无归属参数时保留原先的独立 Bot 提醒。

```sh
cala schedule create 每日评审 --project PROJECT_ID --execution new_session --time 09:30 --prompt '评审最近的变更'
cala schedule create 持续巡查 --topic TOPIC_ID --execution continue_session --every 10 --prompt '检查进度并记录变化'
cala schedule create 日报 --time 09:30 --days weekdays --prompt '汇总今天的待办'
cala schedule create 巡查 --every 5 --prompt '检查三组任务的进度'
cala schedule create 周中巡查 --cron '*/15 9-17 * * MON-FRI' --prompt '检查发布进度'
cala schedule create 月末 --cron '0 18 L * *' --prompt '汇总本月进展'
cala schedule create 提醒 --at 2030-05-02T10:30 --prompt '提醒我复核结果'
cala schedule list
cala schedule list --project PROJECT_ID
cala schedule list --topic TOPIC_ID
cala schedule list --session SESSION_ID
cala schedule list --all
cala schedule get ID
cala schedule update ID --time 10:00
cala schedule pause ID
cala schedule run ID --wait
cala schedule runs ID
cala schedule history --project PROJECT_ID --state error
cala schedule result RUN_ID
cala schedule resume ID
cala schedule delete ID
```

- 创建和修改都可选一种时间规则。`--every N` 从保存或恢复起每隔 N 分钟运行，修改名称或指令不重置间隔。用 `--cron '*/5 * * * *'` 可对齐到每小时的第 0、5、10 … 分钟。五段依次是分钟、小时、日、月、星期，周日可用 0 或 7。工作日每天两次可写 `0 9,18 * * MON-FRI`。
- `--at` 指定一次性任务，启动后关闭开关，保留历史。设备重新上线时，过期任务至多触发一次。
- `--time` 默认每天按执行设备的时区运行。可指定 `--zone Asia/Shanghai`，用 `--days weekdays` 选工作日、`--days weekends` 选周末，或用 `--days 1,3,5` 指定星期（周一为 1）。用 `--prompt -` 从标准输入读取指令。
- 会话内 `list` 默认只列本会话。新建 Session 默认使用项目 Agent，可通过 `--agent`、`--provider` 和 `--model` 指定。已有 Session 沿用自身配置。复用目标不可用时计划保留，恢复目标或通过 `update` 改选目标后继续。旧版独立 Bot 提醒可用 `--independent` 创建。
- 会话须完成首轮。到点时如果会话占用、等待审批或输入，任务显示原因和「待补跑」。恢复空闲后合并补跑一次。定时执行期间通过会话输入框发送的新消息排到下一轮，原轮次无权修改定时任务。Topic 归档或会话进回收站后停跑，两者均恢复时保留原开关，从下次计划时间继续。永久删除会话会清理归属于它的计划和该会话内的运行记录。
- 创建时可加 `--paused`。手动运行一次不会解除暂停。删除后仍可按原 ID 查询运行记录，已交付的文件也会保留。

## 注册 ACP Agent

在终端运行 `cala agent list`。来源分为内置预设 `builtin`、注册表 `registry` 和本地命令 `local`。最后看会话协议，Hermes Agent 等 19 个预设使用 ACP，Codex 用 app-server，Claude Code 用 stream-json。

| 操作 | 命令 |
| --- | --- |
| 浏览执行机可安装的条目 | `cala agent registry` |
| 安装注册表中的最新版或指定版本 | `cala agent install ID`、`cala agent install ID VERSION` |
| 注册已有的可执行文件 | `cala agent register "My Agent" /path/to/my-agent "acp"` |
| 检查模型 | `cala agent models acp-local-my-agent` |
| 移除注册 | `cala agent remove acp-local-my-agent` |

选注册表或本地命令其中一种即可。命令最后的参数串可省略，按引号拆分，不执行 Shell 展开。注册会启动程序并检查 ACP 握手，不发送任务。需要登录时在执行机上完成。注册成功后，用返回的 ID 创建任务，或在桌面和 iOS 新会话里直接选择。移除会保留任务历史和已有的本地程序。

## 会话协作

用户明确指定协作方式时，按指定方式执行。只说「并行」时，看是否需要单独的会话、由谁交付。

| 用户的要求 | 方式 | 结果 |
| --- | --- | --- |
| 「用 sub-agent 查一下登录调用链」 | 当前 Agent 的原生 sub-agent | 当前会话汇总，不创建 Cala 任务 |
| 「让 Claude 交叉评审登录改动，你来汇总」 | Cala 子会话（sub-session），`task create --child` | 当前会话汇总，用户也能点进子会话追问 |
| 「另开会话写登录文档，这里继续修登录」 | 同级会话，`task create` | 新会话直接交付文档 |

`task config` 在会话内默认指向当前会话，也接受 Task ID 或 Cala Session ID。`selected` 是下一轮的选择，`effective` 是 Agent 上报的实际配置。用 `cala agent models AGENT --provider ID` 查看可选模型及推理强度。只改强度会沿用已选模型，切换模型时会重置推理强度和速度档位。`--effort auto`、`--service-tier auto` 和 `--model auto` 分别恢复默认值。改动从下一轮生效，不打断当前回答。切换供应商时会重置模型和强度，可在同一条命令中指定新值。

Codex 会话默认使用 Auto。可在 `task config`、`task create` 或 `topic start` 中传入 `--context-window`，单位为原始 token 数，`1k` 等于 1000，`1M` 等于 1000000。只有已知窗口的模型可手动收小。

```sh
cala task config ID --context-window 272k
cala task config ID --context-window auto
```

例如模型有效比例为 95% 时，选择 272k 可用 258.4k。如果 API 已将输入限制为 922k，Auto 保留这 922k。切换到更小的模型会按实际能力收小，切回后恢复已选值。切换供应商时默认恢复 Auto，可在同一条命令指定新窗口。

已有会话下一轮生效。已用量超出新窗口时先让 Codex 压缩原线程，再发送新消息。失败时可调大窗口或恢复 Auto 后重试。原会话记录保留，已经生成的摘要不会自动展开。

`task delete ID` 会立即隐藏会话。默认 30 天内可以恢复，期限按删除时间算，父子会话都被删除时先恢复父会话。恢复不会自动运行会话，也不会替换后来新建的入口会话。到期后 Core 在后台分批清除会话和消息事件。归档不会触发删除。Topic、工作目录和原生客户端历史会保留。Topic 和带 `--key` 的创建回执可能仍包含初始提示词。删除最后一个会话后仍可在原 Topic 新建会话。必须明确指定 Task ID 或 Cala Session ID。默认只删除没有下级的会话。级联只沿子会话和 Fork 关系向下查找，同级接续会话不受影响。任一成员仍在运行、等待输入或审批、压缩、切换 Agent，或属于受保护的竞赛、指挥或执行会话，整组都保留。

在会话或本机 Cala Bot 中，Agent 可执行 `cala provider add custom "Gravity Claude" --protocol messages --base-url https://gateway.example`。用户核对地址，在密码框里输入密钥。Core 保存密钥，Agent 只收到连接信息。终端里仍由 CLI 提示输入。

同一网关切换协议时，先用 `cala provider list` 找到原连接，再用 `cala provider add custom "Gravity Claude" --protocol messages --reuse-key-from ID` 新建独立连接。Core 在本机复制密钥，保留原连接和默认设置。此后两个连接的密钥各自更新。用 `cala agent models claude --provider NEW_ID` 核对网关提供的模型。新建连接不会让网关自动支持这个协议。

普通会话里，`topic list` 默认查当前项目，`task list` 默认查当前 Topic。搜索会匹配标题、提问和最终答复，可用 `--project ID` 或 `--topic ID` 缩小范围。查看历史、取结果、追问时可以用 Task ID 或 Cala Session ID。原生客户端的会话 ID 另见 `project sessions`。

`task read ID --last` 返回最新一轮的状态和答复。新一轮还在运行时不会带出上一轮答复。`task wait ID --start EVENT` 可以继续等指定轮次。需要输入、审批或执行结束时返回。任务失败或中断时退出码为 1，标准输出仍保留结果。`task compact ID --wait` 和 `task send ID /compact --wait` 等待本次压缩完成。用 `task interrupt ID` 取消压缩后，等待命令返回 1。已归档的 Topic 先用 `topic restore TOPIC` 恢复再启动新一轮。`task send` 默认可补充正在执行的指令，加 `--if-idle` 可以避免打断当前轮。

`bot ask` 会附上来源会话和 Topic。`bot wait FLOW --until done` 等 Bot 回复，Bot 启动的任务另用 `task wait ID` 等结果。

普通会话可直接发起 Topic 竞赛。Bot 和独立终端用 `--topic ID` 选目标。各方案在独立工作目录中执行，结果出现在同一张看板卡片上，由用户选择。Commander 默认发起 Worker 竞赛，也可用 `--topic ID` 发起 Topic 竞赛。

## 指挥与执行

```sh
cala task dispatch --request inspect --wait '检查导入逻辑，给出复现步骤'
cala task result inspect
cala task rework WORKER --request retry --wait '加上空文件用例'
cala race start --request alternatives --agent codex --agent claude --wait '实现同一个修复'
cala race get RACE
cala race choose RACE WORKER
```

- 用 `cala task read TASK --turns` 查看已完成的回复。行首数字是事件 ID。例如 `cala task create TOPIC TITLE --fork-from TASK --fork-at 42` 继承到第 42 号事件（含该回复），再用 `cala task run CHILD` 启动。竞赛同样支持 `--fork-at`，JSON 对应 `fork_at`。文件复制创建时的工作区，选旧回复不会回滚文件。
- `--fork-from` 使用同一 Topic 的父任务 ID。终端调用另传 `--topic TOPIC`。省略 `--branch` 时各路执行同一要求，提供时按 Agent 顺序每路一项。当前会话可以在运行中 Fork 自己，尚未写入会话的结论应放在共用要求里。通过 `cala race get RACE`、`cala task read CHILD --last` 和 `cala task changes CHILD` 对比回复和代码，采用操作留给用户。
- `cala task read PARENT --before EVENT --limit 20` 只返回截止事件之前的原文。分叉时以历史提示中给出的命令为准，翻页时保留 `--before`。
- `task create` 创建普通任务。Commander 用 `task dispatch` 按执行配置派工，`task rework` 继续同一个 Worker 和 Session。竞赛用多个 `--agent AGENT[:MODEL]`，候选各有独立工作区。指挥只能为自己的自动评选竞赛选结果。保留原方案用 `race choose RACE original`。
- 也可以用 JSON 指定每位选手。例如 `--agent '{"agent":"codex","provider_id":"native-codex","model":"MODEL","reasoning_effort":"high","worker":{"agent":"claude"}}'`。团队竞赛需传 `--topic TOPIC` 或使用当前 Topic，每组选手都要指定 `worker`，外层 Agent 负责指挥。所有未结束选手都在等用户操作时，`--wait` 返回当前进度。
- 默认提交后返回回执。加 `--wait` 等到结束，`--timeout 30` 限制本次等待。超时、关终端都不会取消已提交的任务。按报错中的命令查询原回执，或用 `task result REQUEST --wait`、`race get RACE --wait` 继续等待。审批和私密问题留在原会话。
- `--request ID` 标识一次派工、返工或竞赛。同一指挥重试时复用原编号和内容，下一次独立委派用新编号。未提供时 CLI 取 `--key` 的值或生成 UUID。
- `--key UUID` 是一个 HTTP 写操作的幂等键。本机 Cloud 连接管理和 `peer ssh` 不支持此选项。Bot 的每步写入应附带稳定的键和 `--reason '操作依据'`。结果不明时查 `cala operation get UUID`。HTTP 428 表示等待用户确认，只有批准后才能重发原请求。受理和执行完成分开判断。

## 自动注入

| 进程 | 自动获得的范围 |
| --- | --- |
| Task、Worker | 默认定位当前任务。可在本机 Core 跨会话读取、追问、启动、停止和恢复任务，发起 Topic 竞赛，委托 Bot 或使用连接向导 |
| Commander | 额外提供派工、返工、查委派和发起竞赛的指引。Core 检查指挥和竞赛归属 |
| Cala Bot | 当前委托、空间和可选项目。按 [Bot 能力表](../crates/cala-core/src/api/bot/capabilities.rs) 操作工作区，保留确认与决策记录 |
| 模型探测、登录、后台只读分析 | 不注入交互会话身份 |

[启动器](../crates/cala-core/src/agent_cli.rs)按身份选取内置 Skill。普通会话、Commander、Worker、Bot 和侧聊共用[指令传递逻辑](../crates/cala-core/src/agents/instructions.rs)。用户正文保留原文和首尾空白。角色说明、交接历史、重启决策和侧聊背景不写入正文。附件仍按原协议提供文件路径和图片。

| 客户端 | 指令和上下文 |
| --- | --- |
| Codex | `developerInstructions` 提供角色说明。`additionalContext` 把窗口、记忆和引用等分别标为 `untrusted`。交接时优先用 `thread/inject_items` 保留真实的用户和助手角色 |
| Claude Code | `--append-system-prompt`，交接历史时用 `--append-system-prompt-file` 传入临时文件，避免超过系统启动参数长度 |
| Antigravity | ACP 协商 `_meta.antigravity.systemPrompt.append`。Bot 每轮刷新独立委托目录下的窗口数据 |
| OpenCode、Pi | 临时配置目录保留原有指令，分别使用 `AGENTS.md` 和 `AGENTS.override.md`。Bot 的窗口数据放入独立委托目录，项目内文件不变 |
| DSH | 进程专用的 `--patch` 注册系统指令段，每次组装时读取当前会话的数据 |

[普通会话](../crates/cala-core/src/runtime/session.rs)各自独占一个 Agent 进程。同一 Topic 下的两个 Session 也各用一个进程。切换页面或打开其他会话时保留原进程，续聊直接复用。切换 Agent、账号、运行配置或重启 Core 时，按客户端能力恢复原生会话或交接历史。

普通会话在 macOS、Linux 默认[空闲 10 分钟后释放进程](../crates/cala-core/src/runtime/idle.rs)。Core 保留原生会话记录，释放空队列和后台任务。下一条消息或手动压缩会按原生会话 ID 恢复。读取历史不唤醒进程。等待审批、仍有后台任务或检测到无法确认可释放的子进程时保留进程。客户端不支持恢复、无法检查进程或运行在 Windows 上时保持常驻。可通过 `CALA_SESSION_IDLE_SECS` 调整秒数，设为 `0` 关闭普通会话的自动回收。运行中的任务、Cala Bot 和侧聊没有整轮时限。旧配置 `CALA_RUN_TIMEOUT_SECS` 不再生效。

只有 [Cala Bot](../crates/cala-core/src/agents/idle.rs) 使用进程池。主会话与后台委托分池。每个运行中的委托独占进程。成功结束后，每个池按客户端类型最多保留一个空闲进程，120 秒后释放。主会话的原生线程 ID 持久保留。取消或失败后直接丢弃进程。复用前核对启动配置、工作目录、权限、账号环境和工具列表。

| Bot 客户端 | 复用方式 |
| --- | --- |
| Codex | 独立委托新建线程，续聊按原线程 ID 恢复 |
| Claude Code | 一个 stream-json 进程绑定一段对话。同一委托且系统指令与工具配置不变时复用，配置变化时等待记录写完再恢复 |
| ACP | 独立委托使用 `session/new`，按协商结果使用 `session/close`、`session/resume` 或 `session/load`。未声明关闭能力的进程最多开 16 次会话 |

macOS、Linux 使用[会话专属命名管道](../crates/cala-core/src/session_pipe.rs)传输 HTTP 请求，复用原 Core 路由和授权。普通会话固定绑定自己的 CLI 身份与预览工具。Bot 每轮发送重新绑定 CLI 身份与 MCP 目标。已启动的 CLI 命令固定使用原通道。Windows 仅 Codex Bot 支持跨委托复用。临时 PATH 指向同版本的 `cala`。若执行机只部署了当前 `cala-core`，临时链接会进入同一份 CLI 实现。

## 迁移与验证

原生客户端验证后，历史读取、派工、返工、发起竞赛和选择结果统一走 CLI，已移除重复的 MCP 工具及 Bot 命令转发工具。Task 的文件和浏览器预览保留 MCP。Bot 的[前端工具](design/proposals/cala-bot/implementation/README.md#frontend-tools)由宿主注入，直接回传执行结果。需要人决定时使用原生提问，或运行 `cala bot question '{"questions":[{"text":"哪个项目？","picker":"project"}]}'`。引用其他已有对象时使用 `cala bot link '{"taskId":"ID"}'`。

| 验证层 | 范围 |
| --- | --- |
| 可重复的集成测试 | [CLI](../scripts/smoke_cli.py)、[会话](../scripts/smoke_agents.py)、[竞赛](../scripts/smoke_races.py)、[Bot](../scripts/smoke_bot_core.py)。六种适配器使用本地协议测试进程，实际启动 Core 和 CLI |
| [原生会话验收](../scripts/smoke_bot_native.py) | `python3 scripts/smoke_bot_native.py codex claude opencode pi dsh agy`。可只传已安装的客户端。使用隔离目录和本地模型响应，核对普通会话 A → A → B → A、空闲回收后原生恢复、消息角色、Bot 工具回执和跨窗口恢复。分别测量独立委托和续聊到首次本地模型请求的耗时 |
| 原生客户端实测 | macOS 下的 Codex、Claude Code、OpenCode、Pi、DSH 使用本地模型响应，各验证 Task 读历史、Commander 派工并收取结果、Bot 列项目。移除旧工具后，调试版与发布版各复验 15 组 |
| Antigravity 实测 | 经授权，在空白项目中用已登录的 `agy acp` 单次验证 `cala --json context` 和 `cala --json task read --limit 1`。移除旧工具后用隔离配置和本地模型响应实测 Bot 列项目与前端工具 |
| 部署与界面 | [SSH](../scripts/smoke_ssh.py) 覆盖双二进制和离线 Core 单文件部署。[双机测试](../scripts/smoke_peers.py) 覆盖指定主机派工、重试、返工、竞赛与选择。[iOS 测试](../scripts/smoke_cala_bot.cjs) 用包内页面连接隔离的真实 Core，桌面使用 [GPUI 测试](../scripts/desktop/README.md#日常开发) |

在仓库根目录运行 `cargo build --locked --bins`，再依次运行上表中的 Python 集成测试。CLI、会话、竞赛与 Bot 的协议测试无需模型账号。[发布工作流](../.github/workflows/release-core.yml) 使用优化构建的两个二进制重新跑 CLI 和 Bot 测试。
