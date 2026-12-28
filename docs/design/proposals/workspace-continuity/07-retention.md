# Cala 数据清理

[消息回执](02-delivery.md) · [接口约定](../../../api.md#recovering-a-pending-send) · [完整表清单](#主库逐表策略)

**已实现**　普通消息的最终回执保留 7 天。新增的流式输出共用重复标识，已完成任务的大段命令记录在后台无损压缩。普通聊天不会因闲置而消失。

## 会话回收站

- 普通会话和子会话删除后隐藏，默认 30 天可恢复。桌面端在设置 → 设备、iOS 在设置 → 通用 → 高级调整保留时间。修改影响已有条目，按删除时间计算。主动永久删除、清空和到期后由 Core 分批清理。已开始清理的会话不会因延长期限而恢复。
- 保留 Topic、原生 Agent 历史和仍被引用的文件。每日检查无引用的上传附件，连续 30 天未引用后回收。仅检查已移除会话的工作树快照，仍有目录、使用者或分支的恢复点保留。
- 新库分批回收空闲页。旧库有至少 16 MiB 空闲页、磁盘余量足够且执行机空闲时，一次性整理后转为增量回收。

## 现在会清什么

[执行机 Core](../../../../crates/cala-core/src/api/receipts.rs) 在启动时检查一次，运行中每小时检查一次。无需设置新开关。

| 回执 | 处理 |
| --- | --- |
| 普通回复、插话、实际发出的排队消息 | 执行机明确受理或拒绝后开始计时。满 7 天进入下一轮清理 |
| 仍在处理、202、执行结果未知、5xx | 保留，不能根据时间推断是否送达 |
| 本机或跨机 Bot 操作、任务创建、审批及其他操作 | 保留原有去重和恢复机制 |
| 升级前的回执 | 旧表缺少路径和完成时间，保持原样 |

执行机以秒为单位记录 `message_finished_at`。只有普通消息的 2xx（排除 202）和 4xx 写时间。其余记录留空，跳过[时间索引](../../../../crates/cala-core/src/sqlite.rs)。每批最多删除 128 条，满批后释放数据库写锁，间隔 100 ms 继续。启动时原有的未提交创建恢复规则独立执行。

**超过 7 天再上线**　若回执已过期，查询只会得到 404。客户端保留待确认状态，可打开原会话[核对消息](../../../../desktop/src/shared/session/delivery.ts)。清理同时会移除去重键。调用方不能用旧键重新提交来试探结果，否则可能再次执行。查询失败不会触发自动重发。

## 会话历史怎么减小

| 情况 | Core 自动处理 |
| --- | --- |
| 正在输出 | 同一条文字或命令输出只在第一段写完整标识。每段保留各自的内容、时间和事件编号 |
| 已完成且归档 | 归档时即可后台压缩。先归档、后结束的任务也会在结束后重新检查 |
| 已完成且未归档 | 最后一条事件距今满 7 天后可压缩 |
| 还在运行、排队、等审批、等回复、等待额度、切换 Agent、整理上下文、竞赛未决或委派未完成 | 跳过整个话题，后续重新检查 |
| 回看、恢复归档或继续对话 | 只还原本次读取的记录。后续消息照常追加 |

### 完成后清理

只处理已完成、无活跃依赖的会话。以线程、轮次和条目标识匹配流式输出，拼接内容与最终快照完全一致时才删除片段。保留最终消息及原事件编号。Fork 仍在引用的来源跳过。

普通会话闲置 30 天、子会话闲置 2 天后，命令、MCP 和动态工具中至少 4 KiB 的输出保留前 256 个字符并标记截断，保留工具名、命令和执行状态。该规则独立于回收站期限。

### 写入时减少重复

[写入端](../../../../crates/cala-core/src/task/repository.rs)在执行中保留每段文字和命令输出，支持中断、断线重连和分页。原始样本一条文字增量平均 254 字节，其中新增文字平均仅 4 字节。

`item/agentMessage/delta` 和 `item/commandExecution/outputDelta` 在同一会话中遇到相同的 `threadId`、`turnId` 和 `itemId` 时，后续片段用 `frame_base` 直接指向第一条完整记录。标识变化、会话重启或参数格式不匹配时写入完整记录。既有增量不批量改写。

### 结束后压缩大记录

[后台任务](../../../../crates/cala-core/src/sqlite/frames.rs)启动和归档时检查，运行中每 5 分钟复查。候选[索引](../../../../crates/cala-core/src/sqlite/frames.sql)只收录至少 4 KiB 的 `commandExecution` 开始与完成事件，新旧记录都能处理。

1. 按任务读取，每批最多 64 条，累计达到 1 MiB 就停，单条记录不拆分。
2. 在写锁外用 gzip 默认级别逐条压缩、解压并逐字节核对。压缩包和保留字段加起来更小时才写回。
3. 写入前复查任务状态和原文，短事务提交。任务重新运行就停止，未提交的批次仍保留原文，重启后可以接着处理。

数据库升级到 v19。`events.payload` 保持有效 JSON。压缩后的记录在这里保留方法、类型和原始字节数，`frame_gzip` 保存完整原文的压缩包。[看板预览](../../../../crates/cala-core/src/queries/cards/preview.rs)可以直接跳过超过 256 KiB 的日志。读取正文使用 `expanded_events`，包括[事件分页](../../../../crates/cala-core/src/queries/events.rs)和[会话交接](../../../../crates/cala-core/src/task/handoff.rs)。客户端无需更新游标或解压。旧版 Core 无法直接打开 v19 数据库。

### 只读抽样

2026-12-27 在本机只读抽样，内存中还原后逐字节比对。增量按每条引用预留 4 字节估算。命令样本只按类型、大小和已完成状态筛选，包含仍在 7 天等待期内的记录。

| 样本 | 原始大小 | 新格式大小 | 减少 |
| --- | ---: | ---: | ---: |
| 81,343 条文字增量 | 19.68 MiB | 7.42 MiB | 62.3% |
| 8,378 条命令输出增量 | 4.30 MiB | 3.48 MiB | 19.1% |
| 1,149 条大命令记录 | 10.11 MiB | 3.54 MiB | 64.9% |

以上只统计事件内容和还原所需的字段。SQLite 会复用空闲页面，旧库完成一次性转换后分批回收，磁盘文件可能暂时保持原大小。[早期占用分布图](implementation/db-retention.png)涵盖更多事件类型，采用不同的压缩范围。

## 主库逐表策略

按本分支在独立数据目录初始化的 `cala.sqlite` 核对。表中「随对象」指对象真正删除或显式解绑时，按依赖处理引用。话题归档、断网、进程退出均保留用户内容。以下除已标明的现有行为外，均为设计建议。

| 范围 | 业务表 | 规则 |
| --- | --- | --- |
| 操作回执 | `peer_operations` | 已按上方 7 天规则实施 |
| 临时配对 | `pairing_invites`、`mesh_invites`、`pairing_short_code` | 主邀请已有到期校验和清理，Mesh 邀请随主邀请级联。建议将过期邀请并入小时检查。短码仅一行，保留过期状态用于显示，重新生成或取消时替换 |
| 会话记录 | `events`、`requests` | 已实现无损压缩、完成后去重和过期工具输出截断。保留最终消息、审批和原事件编号 |
| 会话清理 | `session_retention`、`session_trash`、`session_maintenance` | 保存回收站期限，删除标记和清理进度随会话移除 |
| 文件回收 | `unreferenced_attachments`、`retired_snapshots` | 追踪附件和快照的回收候选，重新引用时保留原文件 |
| 工作区 | `spaces`、`space_projects`、`projects`、`topics`、`tasks`、`sessions` | 保留，只有明确删除才处理。工作目录回收独立于历史保留 |
| 会话关联 | `topic_links`、`topic_git_base`、`session_forks`、`task_execution`、`task_accounts`、`session_switches` | 随对象。保留恢复分支、父会话截止位置、账号切换和重试所需的信息 |
| 委派和竞赛 | `orchestration_roots`、`delegations`、`races`、`racers`、`race_acceptance`、`race_checks` | 采用后保留结果和依据。续跑已使对应候选的旧验收失效。未决竞赛与委派不回收 |
| Bot 会话和交付 | `bot_flows`、`bot_items`、`bot_homes`、`bot_files`、`bot_operations`、`mesh_flows` | 保留版本、附件、决策链和去重依据。用户仅删除某个交付版本时须同时核对引用 |
| Bot 通知和同步 | `bot_changes`、`bot_watches`、`bot_unread` | 已读清未读标识，取消关注清订阅。每条消息的最新变更游标含删除记录，离线客户端仍需补同步 |
| 记忆 | `bot_memory`、`mesh_memory` | 按用户更正或遗忘处理。保留同步所需的删除标识与冲突版本，防止旧设备带回已删记忆 |
| 定时任务 | `bot_schedules`、`mesh_schedules` | 由用户停止或删除。删除计划保留历史运行和交付 |
| Radar | `project_radars`、`radar_sources`、`radar_findings`、`radar_evidence`、`radar_scanners` | 保留来源游标、外部消息去重键、搜索和证据链。关闭来源、归档发现都不删原文。未来可单独测量大正文的无损压缩收益 |
| 用量与定价 | `token_usage_history`、`price_history`、`price_sources` | 保留每日聚合和价格变更点。历史费用按当时价格计算 |
| 等待额度 | `quota_wait` | 跟随任务状态和账号切换。重置时间用于触发恢复，不能到点直接丢弃 |
| 设备和授权 | `paired_devices`、`paired_device_hosts`、`pairing_host`、`mesh_grants`、`mesh_identity`、`mesh_revoked`、`revoked_pairing_grants` | 保留设备身份、撤销记录和待对端确认的解除配对凭证。由解绑协议完成清理 |
| 模型和账号 | `model_connections`、`model_successes`、`source_api_fallbacks`、`source_policies`、`subscription_accounts`、`subscription_types`、`acp_agents`、`agent_defaults`、`bot_agent`、`project_accounts`、`project_orchestrators` | 配置保留。删除连接或账号时先处理依赖。模型成功记录按连接、Agent 和模型去重 |
| 展示和工作目录设置 | `card_extension_defaults`、`card_extension_settings`、`worktree_settings` | 保留用户设置。项目级配置随项目 |
| 外部渠道 | `feishu_bindings`、`feishu_accounts`、`feishu_binding_accounts`、`feishu_space_bases`、`slack_bindings`、`remote_channels`、`external_channels` | 按明确的解绑和账户移除处理，离线保留映射 |

## 其他数据库

| 数据库 | 建议 |
| --- | --- |
| [设备目录](../../../../crates/cala-core/src/peers/mod.rs) 的 `peers` 和 [`pending_releases`](../../../../crates/cala-core/src/peers/release.rs) | 每个设备保留最新快照。只有对方确认解绑才清除待交付记录，离线仍可查看最近看板 |
| [飞书与 Slack](../../../../connectors/feishu/state.js) 的 `inbox`、`cache` | 已完成的收件记录已清空正文，保留防重编号。排队、处理中或未知状态保留。缓存中包含消息卡、来源及记录映射，按解绑关系清理 |
| 外部 Agent 的本机会话库 | 由对应应用管理。Cala 的维护任务不触碰这些文件 |

## 本轮验证

- [存储测试](../../../../crates/cala-core/src/sqlite/frames/tests.rs)覆盖中途分页、重启、压缩前后原文一致、7 天边界、未决状态、压缩中重新开始和数据损坏报错。[归档测试](../../../../scripts/smoke_reclamation.py)核对大段命令输出、恢复后原会话续聊。
- 隔离 Core 从 v18 升级后，原会话正反向分页、历史、搜索、统计结果一致。恢复后分叉和续聊成功。重启后分 16 页读回 1,536 个片段，编号、内容和顺序匹配。SQLite 完整性和外键检查通过。
- 调试版 Core 下，运行中归档后继续等待任务结束。1,024 条合成命令日志共 32.11 MiB，压缩后 17.50 MiB，约 19.4 秒。期间 731 次本地看板快照请求的 P95 为 9.26 ms。仅代表本机单次样本。
- [迁移和边界测试](../../../../crates/cala-core/src/api/receipts.rs)覆盖旧表升级、刚满 7 天、未到期、未决记录、多批次与重复运行。[重启测试](../../../../scripts/smoke_reclamation.py)核对过期回执消失、近期拒绝仍可查、原会话开始事件数不变。
- 隔离 Core 的 20,000 条合成回执中，2,048 条已过期，17,952 条保留。每条响应 1 KiB，清理约 1.61 秒，期间 57 次本机快照请求的 P95 约 6.1 ms。查询计划命中时间索引，SQLite 完整性与外键检查通过。仅代表本机单次样本。
