# Cala Bot 如何调用 Cala CLI

[总览](README.md) · [交互](behavior.md) · [架构](architecture.md) · [协议](contracts.md) · [验收](acceptance.md)

**CLI 专注工作区数据。** 下面的示例描述 Agent 如何操作 Core。窗口动作使用 [Frontend Tools](implementation/README.md#frontend-tools)，用户决策使用 原生提问或 `cala bot question`。当前真实路由和限制见[实现记录](implementation/README.md)。

```mermaid
flowchart LR
  U["桌面 / 手机"] <-->|指令与动作| B["管家会话"]
  B <-->|上下文、Frontend Tools 与提问| A["外部 Agent"]
  B -->|注入命令、角色和内置 Skill| A
  A <-->|原生 Shell| C["cala --json"]
  C <-->|业务请求与回执| R["Core"]
```

Agent 通过原生 Shell 执行 [Cala CLI](../../../cli.md)。Core 随进程提供临时命令环境，将业务写入关联到当前委托。读历史、派工和竞赛都使用 CLI。CLI 不接收界面描述，也不挂起等待用户操作。页面和问题仍由管家会话交给发起窗口。

## 当前 Bot 能力

使用 `cala bot capabilities` 获取分组，用 `cala bot capabilities settings` 等命令读取具体路由。客户端导航、设备设置及授权通过管家会话下发，执行窗口直接将结果送回 Core。CLI 无需依赖桌面端。

## 命令映射

下表每行省略 `cala --json` 前缀。大写名称为参数，`-` 表示从标准输入读取一个 JSON 对象。写入另带 `--key UUID --reason '操作依据'`。只读命令不传写入键。

| 用户意图 | 命令 | 消费结果 |
| --- | --- | --- |
| 看各设备待办 | `bot attention --space SPACE` | 按设备注明未处理事项和不可用状态 |
| 看当前 Space | `api GET /v1/workspace/spaces/SPACE/snapshot` | 读合并的项目、Topic、会话、请求和设备。保留宿主标识 |
| 定位 Topic 或会话 | `topic list PROJECT`、`task list TOPIC`、`task get TASK` | 先复用本次已读快照。跨设备的单对象查询固定目标主机 |
| 新建项目 | `project create -` | 输入 `name, space_id`，取结果 `id`，归属用对应 Space 快照核实 |
| 开 Topic / 仅存草稿 | `topic start -` / `topic create -` | 前者返回 `topic, task`，后者只存 Topic。不要先 create 再 start |
| 在已有 Topic 加会话 | `task create -`，需要立即执行时再 `task run TASK` | 分步核对真实 Task ID 和状态 |
| 找到原问题或结果 | `task requests TASK`、`task read TASK`、`api GET /v1/events?task_id=TASK&tail=true` | 以请求、轮次和事件 ID 定位。更早事件按游标读取 |
| 提交普通问答 | `task respond TASK REQUEST -` | 读取同一请求的回答证据。审批和私密问题只在原会话提交 |
| 从决策继续 | `task send TASK --if-idle TEXT` / `api POST /v1/tasks/TASK/steer -` | 明确向当轮追加才传 `expected_turn_id` |
| 核对写入 | `operation get UUID` | 在原主机查同一键。已结束时再看原状态与结果 |
| 查竞赛 | `race get RACE` 和 `task get TASK` | 精确定位轮次、候选、子会话。采用、冲突确认留在原竞赛界面 |

**已实现的管家接口**

| 动作 | 对应的 CLI 调用 |
| --- | --- |
| 浏览、搜索、查看决定 | `bot activity --tab decisions --limit 40` |
| 查询、登记、停止跟进和标记已读 | `bot watches`、`bot watch TOPIC`、`bot watch TOPIC --stop`、`bot watch TOPIC --read` |
| 汇总待办 | `bot attention --space personal` |
| 读取和更新记忆 | `memory list --project ID`、`memory set KEY VALUE --project ID --expected REVISION`、`memory forget REVISION` |
| 查询管家写操作 | `bot operations ID` |

这些路由返回数据，不能递归调用 `/v1/bot/actions`。新写入路径须实现同键去重。新增能力先保证命令能独立跑通，再展示回执。缺能力时原位保留输入和原对象入口。

## 一句话，两次写入

> 新建 Tide 项目，开个 Topic 做登录页。

| 步骤 | CLI 参数 | JSON 输入与判断 |
| --- | --- | --- |
| 1 | `cala --json --key K1 project create -` | `{"name":"Tide","space_id":"personal"}` → 得到项目 `id=P` |
| 2 | `cala --json --key K2 topic start -` | `{"project_id":"P","title":"登录页","prompt":"做登录页"}` → 得到 Topic 与入口 Task |
| 核对 | `cala --json operation get K2` | 若第二步超时，只查 K2。第一步保持成功 |
| 展示 | `cala --json task get TASK` | 按原 Task 和执行事件区分「已提交」「执行中」「已完成」 |

K1、K2 代表不同的 UUID。P 和 TASK 只取自上一步的真实结果。首次确定执行机后，两步和核对都锁定同一台。每个写命令携带稳定的键，Core 在分派业务前保存该步的键和必要输入。成功后只保存结果引用。用户看到一条委托下的两个结果，展开可查各步状态、目标与操作 ID，无需展示整段命令或原始输出。

## 失败与恢复

[CLI](../../../../crates/cala-core/src/cli/mod.rs) 在 `--json` 模式下把失败写入标准错误，包含 `error`、可用的 HTTP 状态 `status`、响应体 `body` 和操作键 `operation_id`。`202`、`pending`、`delivery_unknown` 不能按退出成功结算。

同键同内容取原结果，换内容须新键。超时先查 [原操作回执](../../../../crates/cala-core/src/api/receipts.rs)，未知时不盲重试。结果不足以确认就停在「核对结果」。命令不支持、版本不匹配、原设备失权也不切换为直连。CLI 发送的业务请求落在现有 Core 路由，执行过程不能持有数据库锁、会话锁或等待自身的 Bot 请求。

## 主线验证

在 `2a6ee7e` 离线编译 `cala` 和 `cala-core`，用空的临时数据目录与随机本地端口测试。查询与变更均使用真实 CLI。

- `board` 返回 `hosts`，指定 Space 的聚合快照直接返回 `projects/topics/tasks/requests/devices`。两种结构分别处理。
- 新建 Tide、同键重发、换名复用旧键。只出现一个 Tide，换名返回 HTTP 409，原回执可查。
- 新建含引号和换行输入的 Topic 草稿并同键重发。只有一条 Topic，零个 Task。快照可查，归档、恢复后仍唯一。

上述记录来自早期主线验证。当前 Core、CLI 与客户端的集成测试见[实现记录](implementation/README.md#验证范围)。
