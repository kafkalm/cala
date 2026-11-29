# 飞书 Connector 设计草案

目标是让用户在飞书里完成「提出 Topic → 派生 Task → 看进度 → 做决定 → 收结果」，官方 App 同时显示同一份进度。以下都是拟议行为，尚未接通真实租户。

群与 Base 是飞书的推荐组合，两者可独立绑定。下述目录和配置流程为候选实现，待[跨平台模型](model.md)评审后再定。

## 一个项目在飞书里长什么样

| Cala 对象 | 飞书多维表格 | 项目群 |
| --- | --- | --- |
| Space | 一个专属 Base，含 Topics、Tasks 两张关联表 | — |
| Project | Topics 表中的 Project 字段 | 绑定一个已有群，机器人发项目入口卡，链接到看板 |
| Topic | Topics 表的一条记录，默认看板的一张卡 | 一条讨论根消息，承载目标、阶段、关联任务与新增 Task 入口 |
| Task | Tasks 表的一条记录，关联一个 Topic | Topic 讨论下的一张任务卡，显示 Agent、当前动作、最近结果 |
| Session | 随 Task 展示结果摘要，无需单独建表 | 在任务卡上点「继续」向指定 Task 的同一 Session 发消息 |
| 待审批 / 提问 | Task 行标出待处理，Topic 卡汇总数量 | 一次请求一张操作卡，携带具体动作、影响范围和可选回答 |

首版绑定已有群与用户拥有的专用 Base。用户选择 Project，在 Cala 获取短期一次性绑定码，在群里 @机器人完成绑定，并授权机器人编辑指定 Base。绑定预检覆盖租户和群身份、Base 读写权限、所选表结构及文件事件订阅；先检查群成员和 Base 协作者的可见范围，再首次发布。按 group、Base 唯一绑定，重复配置复用已有表和字段 ID。可用预配置看板模板保留关联字段和分组；仅使用独立空表或模板副本。飞书以应用身份新建 Base 时，用户的初始权限可能只有阅读。[创建 Base](https://open.feishu.cn/document/introduction-2?lang=zh-CN)

## 看板的读写语义

Topics 首版字段为标题、阶段、待处理数、完成数/总数、群讨论入口。Tasks 首版字段为标题、所属 Topic、Agent、执行状态、结果摘要。阶段是共享查询规则，官方 App 与飞书都用同一份计算结果。建议优先级如下：

1. 任一 Task 等待审批或回答 → 待我处理。
2. 否则有运行中的 Task → 进行中。
3. 否则有失败或中断 → 待跟进。
4. 全部 Task 已完成且至少有一个 → 已完成。
5. 其余 → 待开始。

用户在 Topics 表新增有标题的记录即创建 Topic，改标题即重命名。用户自建的标签、排序和视图归飞书管理。拖动按「阶段」分组的卡片会改写派生值，Connector 恢复实际阶段并提示如何推进任务。需要手动排优先级时可另建按优先级分组的视图。删除外部记录仅移除飞书侧展示，可从 Cala 修复绑定；不会隐式删除 Topic 或停止 Task。首版 Tasks 表展示执行事实，创建、启动、回复、停止和审批从群卡进入。这样表内编辑不会无意启动 CLI。[多维表格记录](https://open.feishu.cn/document/server-docs/docs/bitable-v1/app-table-record/create) · [视图](https://open.feishu.cn/document/server-docs/docs/bitable-v1/app-table-view/create)

## 一次完整操作

在项目群发「@Cala 调查登录超时」。机器人建 Topic 并回讨论入口，同时 Topics 表新增一张卡。用户在讨论里选「新任务」，给出「复现问题」和「分析日志」两个 Task。两张卡各自指向确定的 Task 和 Session；实际并行仍遵守 Host 的工作目录互斥。群里普通聊天不触发执行。有多个 Task 时，自由文本带 @ 但未指定任务，机器人展示任务选择器。任务运行中只有支持 steering 的 Agent 显示「追加」；其他 Agent 在本轮结束后可继续。

当某个 Task 需要决定时，只推该请求的操作卡。按钮由实际请求选项生成，复杂问题使用表单。用户从飞书或 App 应答后，更新原卡并刷新表格。完成时发送摘要与产物入口。流式 token 留在 Session 详情。同一个讨论有多个 Task，消息路由始终以任务卡绑定为准。[飞书交互卡片](https://open.feishu.cn/document/common-capabilities/message-card/introduction-of-message-cards?lang=zh-CN)

## 代码边界

Connector 负责双向翻译。入站把飞书操作翻译为 Cala 用例，出站把 Cala 查询结果翻译为表格记录和卡片。Project、Topic、Task 无需知道 chat_id、record_id 或群卡协议。首版直接实现飞书模块，等第二个 Connector 出现再提取确实重复的接口。

    cala-server/src/
      commands.rs                  App 与 Connector 共用的创建、改名、执行、应答用例
      queries/board.rs             项目看板与 Topic 阶段
      connectors/feishu/
        mod.rs                     配置、连接生命周期
        bindings.rs                项目、租户、群、Base 和对象 ID 映射
        chat.rs                    消息、讨论路由与卡片交互
        base.rs                    字段映射、记录读写和差异比较
        sync.rs                    入站去重、待投递更新、重试与对账

现有创建入口还在 HTTP handlers，需先抽成共享用例。新增 Topic 改名与版本校验；Project、Topic、Task 创建及相关变更需与同步意图在同一 SQLite 事务中持久化。仅消费目前的 Task 运行事件会漏掉新建 Topic。配置、凭据与租户绑定归 Connector，飞书侧只传作用域受限的操作标识，Host bearer token 留在主机。

- **身份。** 首版按 Cala 单用户模型，将项目所有者配对到租户内的飞书 open_id。群成员可查看已发布内容。创建、执行、回复、停止、审批均校验操作者、租户、项目绑定和目标对象。表格变更无法确认操作者时只提示授权用户确认。
- **入站。** 收到回调快速确认并持久化；用租户、事件 ID 或操作标识去重。新增行用 record_id 绑定 Topic，重复投递只创建一次。审批检查实时 request ID 及状态，过期卡显示「已处理」。
- **出站。** 按对象合并快照，成功才记投递进度。幂等键或外部映射避免超时后重复建行；投递结果不明时先查回。比较受管字段与已同步版本，忽略自身回写。并发改名发生冲突时展示当前标题并要求确认，保留飞书自定义列。
- **离线。** Mac mini 优先尝试企业自建应用出站长连接。联调时分别验证消息事件、卡片回传及 Base 文件订阅的交付能力。表格事件漏收可用按记录对账补读；无法确认编辑身份的补读只修复展示，不触发用户命令。卡片接收通道要在真实租户验证后定型。[回调概述](https://open.feishu.cn/document/event-subscription-guide/callback-subscription/callback-overview)

## 首个可验收切片

在一个测试群、一份专用 Base 跑通：两端各建一个 Topic → 双端看到同一张卡 → 群里启动 Task → 飞书应答 → App 看见结果。在 App 先行审批再点旧群卡，只执行一次。断开 Host 后表格改标题，恢复后收敛或显示待确认冲突。重复回调、运行中误拖阶段、未配对成员点击审批都应覆盖。首轮租户试验同时确认 Base 字段权限、记录变更订阅、群回复可见性与卡片回调时限。
