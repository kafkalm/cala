# 会话转发与引用

设计提案 · [桌面转发弹窗](desktop-forward.png) · [桌面目标引用与草稿](desktop-target.png) · [iOS 转发抽屉](ios-forward.png)。底图取自 `cbf7fc2` 当前版本实跑截屏（桌面 Electron 1440×900、iOS 打包视图 393×852）。

> 注：出稿时 imagegen 服务返回容量不可用（HTTP 503），以上三张设计稿在真实截屏底图上按 Cala 桌面色板与[移动端色板](../../mobile-palette.md)等比合成；定稿确认后直接进入原型与精修实现。

## 定位与与 Fork 的边界

- **Fork**（见 [session-fork](../session-fork/README.md)）：同一 Topic 下继承截至分叉点的完整对话上下文与独立 Git worktree，用于继续探索或对比方案。
- **转发 / 引用**：把某条消息或划选片段送到任意已有会话（同 Topic、跨 Topic、跨项目、跨设备）或新建会话，不复制完整历史，不创建 worktree。

## 统一模型：文本快照 + 来源锚点

不拆分「纯复制」和「活引用」两种操作，单次转发同时携带不可变正文快照与来源元数据：

```json
{
  "source_task_id": "task_xxx",
  "source_topic_id": "topic_xxx",
  "source_host_id": "",
  "source_event_id": 142,
  "source_title": "OAuth 登录态异常排查",
  "source_topic_title": "OAuth 登录态异常排查",
  "source_role": "assistant",
  "excerpt": true,
  "text": "1. Token 刷新竞态：auth/refresh.ts 在并发 401 时没有复用同一个 in-flight Promise..."
}
```

- **对目标 Agent**：正文快照直接进入本轮输入，无需额外调用即可开工；若源与目标在同一 Core 主机，Core 自动附带来源 `task_id` 与 `event_id` 提示，Agent 需要查看完整日志、前后对话或改动时可按需调用 `cala task read <id> --before <event_id+1>` 或 `cala task changes <id>`。跨主机时仅传递来源标题与快照正文。
- **对用户阅读**：目标会话气泡内渲染紧凑的引用卡片（来源标题 + 2~3 行截断预览，点击展开全文）；点来源标题直接跳转回源会话并定位到 `source_event_id`（复用 `SessionFrame` 搜索锚点）。原会话改名、归档、删除或设备离线后快照仍可读，跳转入口降级为只读标识。
- **发送前裁剪与多段收集**：转发面板支持点击「编辑 / 裁剪」删改快照正文；选择「放入草稿」时以引用芯片追加到目标草稿，不覆盖已有草稿，可跨多条消息或多会话连续收集再统一发出。

## 入口与交互动线

### 桌面端

| 入口 | 触发方式 | 说明 |
| --- | --- | --- |
| 整条消息 | `.message-actions` 中「复制」旁新增「转发」图标按钮 | 用户与助手消息均支持；hover 出现，键盘聚焦可达 |
| 局部片段 | 消息正文划选非空文字后浮出轻量「转发」按钮，右键菜单同步提供「转发选中内容」 | 沿用 `FileAnnotations` 选区交互，不干扰普通复制 |

- **转发弹窗**：Base UI `Dialog`，无辅助说明文案。自上而下依次为：引用预览（带「编辑」入口，整条带附件且同机时自动带入附件并允许移除）→ 搜索框与项目筛选 → 目标列表 → **直接复用 `CreationAttachments` + `ComposerInput` 的输入区**（支持回形针传附件、粘贴图片、缩略图预览、多行输入及目标会话的 `@文件` / `/技能` 补全）→ 底栏「放入草稿」与主提交按钮。
- **目标列表排序**：复用 `useGoTo` 检索与虚拟滚动；默认置顶「同 Topic」下的其他会话，其次「最近会话」，底部固定「＋ 新建会话或 Topic…」。切换到新建时在同一弹窗内过渡到 `TopicCreateDialog` 的项目 / Agent / 协作 / 分支选项，**完整保留已裁剪的引用、已写附言与已贴附件**；点击「放入草稿」同样将引用芯片、附言与附件一并追加到目标会话草稿箱。排除当前会话、已归档 Topic 和竞赛淘汰分支（`race_state === 'inactive'`）。
- **键盘与焦点**：打开即聚焦搜索框，方向键切换目标，`Tab` 切到附言，`⌘↵` 发送，`Esc` 取消并把焦点归还原触发按钮。
- **就地反馈**：发送中按钮原位显示加载态，失败保留目标与附言原地重试；成功后关闭弹窗并**留在当前会话**，在原消息操作栏就地显示 `已转发至「目标名」 · 前往 ↗`，便于连续将排查出的多个问题分派给不同会话。

### iOS 端

- **入口**：助手消息下方 44pt 操作栏中「复制」旁加「转发」；用户消息长按 `ContextMenu` 中「复制」下方加「转发」。避免与系统原生选区菜单冲突，局部裁剪放在抽屉预览区点「裁剪」完成。
- **转发抽屉**：原生风格底部 Sheet，严格沿用[移动端色板](../../mobile-palette.md)（`#FFFFFF` 面板、`#F2F2F7` 分组输入、`#007AFF` 主操作、`#FF9500` 待处理、`#34C759` 已完成），列表行高 ≥ 48pt，底部双按钮 44pt 等高并排，配合 `useKeyboard.ts` 随软键盘抬起。

## 目标会话状态与极端场景

| 目标状态 | 行为 |
| --- | --- |
| 空闲（`completed` / `failed` / `interrupted`） | 主按钮「发送」，直接调用 `reply` |
| 工作中（`running`） | 跟随全局「运行中发送方式」配置（`useSendMode`：`queue` 显示「加入队列」，`steer` 且目标支持时显示「立即补充」）；另可点「放入草稿」 |
| 待审批 / 待回答（`waiting_for_approval` / `needs_input`） | 行内标暖橙状态，不打断当前请求，主按钮「加入队列」，另可点「放入草稿」 |
| 离线设备 / 只读会话 | 行内标明离线，禁用直发，支持「放入草稿」待连网后发出 |
| 50+ 会话 / 超长引用 | 列表虚拟化 + 搜索防抖 + 项目筛选；引用预览与已发引用卡片默认折叠 2~3 行可展开；多条收集按芯片横向排列可逐项移除 |

## Core 与前端接口改动

无需新建数据库表，沿用现有事件流与附件存储：

1. **Core（`crates/cala-core`）**：
   - `POST /v1/tasks/{id}/reply`、`POST /v1/tasks/{id}/steer`、`POST /v1/tasks` 接受可选字段 `references: Vec<MessageReference>`（单条上限 8 个，单条正文上限合理限制避免异常体积）。
   - `started` 与 `message.steered` 事件 payload 保持纯净的 `prompt`，并保存 `references` 数组；看板预览 `queries/cards/preview.rs` 在 `prompt` 为空时回退展示首条引用摘要。
   - 组装发给 Agent 的实际 turn 文本时，在用户附言前注入结构化引用块（含快照正文；同机附带 `source_task_id` / `source_event_id` 与 `cala task read` / `cala task changes` 按需回查提示），所有 6 个 Agent 适配器与 `steer` 自动生效；`task/handoff.rs` 交接与 Fork 时保留 `references`。
   - 同机转发整条带附件消息时，直接复用现有 `Attachment { id, name }`（SHA-256 内容寻址，零拷贝）。
2. **Frontend（`desktop/src`）**：
   - `transcript.ts` 解析 `payload.references` 到 `ChatEntry.references`。
   - `SessionMessaging.tsx` 队列与 `SessionFrame.tsx` 草稿支持 `references` 持久化；输入框上方展示引用芯片条（可展开查看/删除）。
   - 新增共享 `ForwardDialog` / `ForwardSheet` 与 `QuotedReferences` 组件，复用 `useGoTo` 目标索引与 `TopicCreateDialog` 新建路径。

## 实现验收清单

- 桌面端与 iOS 浅/深色主题下验证：整条转发、桌面划选片段转发、编辑裁剪后转发、转发到同 Topic / 跨项目 / 离线会话、转发并新建会话。
- 目标会话空闲直发、运行中跟随全局 `sendMode`（Queue / Steer）、待审批 Queue、放入草稿追加不覆盖原有草稿与多段收集。
- 目标会话点击引用卡片展开全文、点击来源链接回跳并定位到原消息 `source_event_id`；源会话归档后快照仍可读。
- 同机 Agent 实测收到引用快照并能通过 `cala task read` 读取源会话补充上下文；跨主机场景不注入无效本地任务 ID。
