# Cala Server 后端规划

一个 Rust crate，一个常驻服务，一份 SQLite 数据库。以下为模块结构，channels 和 sources 随后续功能接入。当前实现见 [architecture.md](architecture.md)。

## 聚合边界

| 聚合根 | 自己负责的状态 | 对其他聚合的引用 |
| --- | --- | --- |
| Project | 名称、工作目录。Inspiration 是默认 Project | 无 |
| Topic | 标题、所属项目 | ProjectId |
| Task | 提示词、执行策略、状态、唯一 Session、活动轮次、待处理审批与提问 | TopicId |

Topic 下的多个 Task 可以同时运行。完成其中一个 Task 只更新它自己的状态，项目和 Topic 的进度由看板查询汇总。ProjectId、TopicId、TaskId 分别由对应聚合定义并导出。类型依赖单向流动：

```text
task → topic::TopicId → project::ProjectId
```

这里的箭头表示模块可引用的上游。Project 和 Topic 的写模型均无需持有子聚合集合。Session 随 Task 创建，跨进程重启保持逻辑身份。客户端对 Session 发消息或应答审批，写入入口始终是所属 Task。

## 文件目录

```text
crates/cala-server/
  Cargo.toml
  migrations/               # 有序 SQL 迁移，保留已有 Session 和游标
  src/
    main.rs                 # 组装服务、监听和退出
    config.rs               # 地址、数据目录、令牌、CLI 路径
    project/
      mod.rs                # Project、ProjectId、公开操作
      repository.rs         # 创建、加载项目
    topic/
      mod.rs                # Topic、TopicId、公开操作
      repository.rs         # 创建、加载 Topic
    task/
      mod.rs                # Task、TaskId、生命周期与写入规则
      session.rs            # 持久 Session 身份、Provider、活动轮次
      request.rs            # 审批与提问的状态和归属
      repository.rs         # Task、Session、请求及对应事件的事务写入
    commands.rs             # 协调用例、查找上级聚合、调度运行时
    queries/
      mod.rs                # 只读查询入口
      board.rs              # 项目总览、Topic 看板、Task 详情和快照
      events.rs             # 事件游标与分页
    api/
      mod.rs                # Axum 路由、鉴权、错误映射
      workspace.rs          # 项目、Topic、看板
      tasks.rs              # Task 控制与审批
      events.rs             # 事件订阅端的轮询接口
    runtime/
      mod.rs                # 活动 actor 注册与关闭
      session.rs            # CLI 连接、命令串行化、中断和超时
    providers/
      mod.rs                # 执行接口、能力、协议事件
      codex.rs              # app-server
      claude.rs             # stream-json
      acp.rs                # OpenCode / Gemini 共用 ACP
      stdio.rs              # 子进程与帧传输
    sqlite.rs               # 连接、事务设施、迁移
    channels/               # 接入消息平台时增加，例如 feishu.rs
    sources/                # 接入反馈源时增加，例如 email.rs
```

## 写入与读取

- **一次审批。** App 或飞书提交 TaskId 和请求 ID。运行时把操作交给同一 Task 串行处理。Task 校验请求归属及有效状态，先记录应答中，再向 CLI 写入；写入成功后，用一次事务结算请求、Task 状态与事件。进程中断导致送达结果不明时，让旧请求失效。
- **跨 Task 的工作目录互斥。** 启动用例解析 Project 的工作目录，在同一次 SQLite 写事务中检查重叠占用并认领 Task，事务提交后再启动 CLI。两个项目指向重叠路径时也适用。
- **看板与事件。** queries 可跨聚合读取 SQLite，直接生成客户端视图。看板统计、流式输出和历史事件按需查询，处理一次 Task 命令只加载相关状态。
- **依赖约束。** 聚合状态转换只处理业务值。接口层调用用例或查询，运行时把 CLI 回调映射成 Task 操作。协议帧和数据库行在各自边界转换。Provider 和 repository 均无需回调 HTTP 或引用 commands。

## 验证

运行 Cargo 单元测试检查旧库升级、工作目录互斥、审批与 Session 恢复。构建 cala-server 后运行 scripts/smoke.py 和 scripts/smoke_agents.py，通过 v1 HTTP 接口验证四种 CLI 的协议模拟场景。
