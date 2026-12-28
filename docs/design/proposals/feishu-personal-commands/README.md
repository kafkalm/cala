# 飞书 / Lark · Cala Bot 与项目 Bot

**只有本人能用 Cala Bot。** 桌面、iOS 和飞书共用个人主会话。团队成员通过项目 Bot 协作。

```mermaid
flowchart TB
  settings["设置 → 连接<br/>Bot 视角"]
  channels["项目设置 → Channels<br/>项目视角"]
  settings --> app["Cala Bot（仅 1 个）<br/>关联飞书应用"]
  settings --> m2n["Bot ↔ 项目（多对多）<br/>双向同步"]
  channels --> m2n
  channels --> groups["项目 ↔ 群（多对多）<br/>挂在对应 Bot 下"]

  app --> oauth["本人 OAuth<br/>轮询 OpenAPI"]
  app --> bot["机器人身份<br/>接收群消息"]
  oauth --> cmd["本人 /ai 请求<br/>无需 Bot 进群"]
  bot --> mention["本人<br/>@Cala Bot"]
  cmd & mention --> home["个人主会话<br/>回答、续聊<br/>或自动委派"]
  home --> review["回复范围"]
  review -->|默认仅自己| draft["私密卡片<br/>或 Bot 私聊"]
  review -->|回原会话| send["本人确认<br/>目标和正文<br/>再回帖"]

  m2n & groups --> project["团队成员<br/>@项目 Bot"]
  project --> scope["确定候选项目<br/>群有绑定 → 仅看群绑定项目<br/>群未绑定 → 看 Bot 全部项目"]
  scope -->|仅 1 个项目| task["直接新建任务<br/>免判断"]
  scope -->|多个项目| match["在候选项目中<br/>由 Agent 判断"]
  match -->|明确| task
  match -->|不确定| pick["发起人点卡片<br/>选本次项目"]
  pick --> task
  task --> card["在原群更新<br/>进度和结果"]
  card -->|回复任务卡| follow["继续原任务"]

  classDef personalRoute stroke:#8b80c4,stroke-width:1.5px
  classDef projectRoute stroke:#4a9986,stroke-width:1.5px
  class app,oauth,bot,cmd,mention,home,review,draft,send personalRoute
  class channels,m2n,groups,project,scope,match,pick,task,card,follow projectRoute
```

飞书通道统一核对身份、去重，按需读取请求引用的消息、来源聊天或话题。无发送权限或取消时保留草稿。

## 前端双视角交互

```mermaid
flowchart LR
  subgraph conn["设置 → 连接（Bot 视角）"]
    c1["顶部面板：Cala Bot（仅本人）<br/>回复范围 · /ai 行内扫码与补签"]
    c2["项目 Bot 列表（≥6 项出现筛选）<br/>行内多选：首项 +N"]
    c3["多选浮层：搜索 · Space 分组<br/>仅看已选 · 🔗 N个群<br/>取消已绑群项目时原地确认解绑"]
    c2 --> c3
  end

  subgraph proj["项目设置 → Channels（项目视角）"]
    p1["+ 添加项目 Bot（自动排除 Cala Bot）"]
    p2["每个已启用 Bot 为一行<br/>下挂 0..N 个绑定群（原地添加/解绑）"]
    p3["新增绑群自动启用该 Bot<br/>移除已绑群 Bot 时原地确认解绑"]
    p1 --> p2 --> p3
  end

  conn <-->|"同一份 Bot ↔ 项目与群绑定数据"| proj
```

| 触点 | 交互要点 |
| --- | --- |
| 设置 → 连接 | 仅保留 `Cala Bot` 与 `项目 Bot` 两种身份。项目选择器单行等高展示 `选择项目` / `北极星` / `北极星 +2`；取消勾选已绑群的项目时原地确认并连带解绑。 |
| 项目设置 → Channels | 以 Bot 为行、群挂在对应 Bot 下；项目与群支持多对多（一项目可绑多群，一群也可绑多项目）。移除已绑群的 Bot 时原地确认一并解绑。 |
| iOS 只读态 | 展示 Cala Bot 授权状态与项目 Bot 多项目摘要（如 `北极星 等 3 个项目`），点按可原地展开全部项目与绑定群。 |
| 飞书群内选项目卡 | 候选项目有多个且上下文不确定时发给发起人点选（≤4 项按钮，>4 项下拉）；仅对本次任务生效，点选后原地转为任务进度卡，不改群绑定。 |

## 运行规则

| 场景 | 处理方式 |
| --- | --- |
| 群绑定（多对多，可选） | 仅用于固定场景下缩小范围、省去判断：群绑了 1 个项目直接创建；绑了多个项目则由 Agent 在这几个项目中判断，不确定再由发起人点选。Radar 项目群读取该项目下的全部绑定群。 |
| 未绑定群 | 候选范围为该 Bot 全部可用项目：1 个直接创建，多个则由 Agent 判断，不确定再由发起人点选。判断和点选都只对本次生效。 |
| 取消关联 | 在连接页取消已绑群的项目，或在项目 Channels 移除已绑群的 Bot 时，原地确认并连带解除对应群绑定，不留越界状态。 |
| 本人用 `/ai` | 仅限内部私聊和项目群。以本人身份回帖，授权失效时暂停 `/ai`。 |
| 本人 @Cala Bot | 机器人回帖。回复范围不改变谁能使用个人助手。 |
| 他人 @Cala Bot | 忽略。只有本人能跟进、中断和审批个人任务。`/ai stop` 只停对应任务。 |
| 多条请求排队、合并或逆序完成 | SQLite 按请求 ID 记录去重、来源、回帖目标、执行、确认和回执。只认最终答复，发送状态未知时不自动重发。 |
