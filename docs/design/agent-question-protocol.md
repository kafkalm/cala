# Agent 提问和审批的跨端协议（设计建议）

**建议由 cala-core 翻译交互请求。** 桌面、Web、飞书共享题目、选择项和提交格式，各端自己决定用表单、卡片还是逐题对话。范围限于 Agent 已发出的提问和权限审批。正常编辑、测试继续遵循现有 Agent 配置。

## 核实的问题

基于 Cala 工作树 d136d2c 加本地修改。现有设计有意保留原生流事件，文档也公开了按 provider 区分的回答格式。没有查到另一个已归一化的提问接口。[适配器文档](../providers.md) · [API](../api.md)

| 入口 | 现在读到或提交的内容 |
| --- | --- |
| Claude | can_use_tool 中的 AskUserQuestion 被标成 claude/question。题目仍在 params.input.questions，回答按原题面取键，adapter 写回 updatedInput.answers。[Claude adapter](../../crates/cala-core/src/providers/claude.rs) |
| Codex | item/tool/requestUserInput 用 params.questions。按原生 question ID 提交，每题包含 answers 数组。[Codex adapter](../../crates/cala-core/src/providers/codex.rs) |
| ACP | 当前 Cala 将 session/request_permission 映射为审批，以 optionId 回传。其他回调标为 unsupported。当前适配器只接受一次性授权选项和取消。[ACP adapter](../../crates/cala-core/src/providers/acp.rs) |
| 桌面 / Web | Request 只读 params.questions，Claude 提问会显示成审批。datalist 只收一个值，也没有显示选项说明或掩码输入。[SessionPage](../../desktop/src/features/session/SessionPage.tsx) |
| 飞书 | 已自行识别两种路径，单题拼原生回答，多题要求用户手输 answers JSON。同一协议差异已经维护了两次。[飞书卡片](../../connectors/feishu/cards.js) |

## 三个项目的源码链路

- **Orca · 4f4bcfa**。Host 将 Claude 题组和 Codex 问题映射为 journal 里的 question，客户端回传稳定选项 ID。审批与提问分别走独立 RPC。Codex adapter 等齐一个原生请求内的所有回答再一次写回。ACP 有表单 elicitation，也单独识别 Qwen 以权限扩展承载的问题。[Claude 题组](https://github.com/stablyai/orca/blob/4f4bcfaa7b18761bd266988123561dd2da98ee4d/src/main/claude/structured/journal/claude-structured-prompt-items.ts#L76) · [Claude 回答](https://github.com/stablyai/orca/blob/4f4bcfaa7b18761bd266988123561dd2da98ee4d/src/main/claude/structured/journal/claude-structured-prompt-replies.ts#L127) · [Codex 题目](https://github.com/stablyai/orca/blob/4f4bcfaa7b18761bd266988123561dd2da98ee4d/src/main/codex/structured/prompts/codex-structured-prompt-items.ts#L160) · [Codex 合并回答](https://github.com/stablyai/orca/blob/4f4bcfaa7b18761bd266988123561dd2da98ee4d/src/main/codex/structured/prompts/codex-structured-prompt-replies.ts#L99) · [问题卡](https://github.com/stablyai/orca/blob/4f4bcfaa7b18761bd266988123561dd2da98ee4d/src/renderer/src/components/native-chat/prompts/NativeChatStructuredQuestionCard.tsx#L31) · [Host RPC](https://github.com/stablyai/orca/blob/4f4bcfaa7b18761bd266988123561dd2da98ee4d/src/main/runtime/rpc/methods/structured-sessions/conversation/structured-agent-session-prompt-response.ts#L17) · [ACP 表单](https://github.com/stablyai/orca/blob/4f4bcfaa7b18761bd266988123561dd2da98ee4d/src/main/acp/requests/acp-form-elicitation.ts#L101) · [Qwen 方言](https://github.com/stablyai/orca/blob/4f4bcfaa7b18761bd266988123561dd2da98ee4d/src/main/acp/acp-dialects/qwen-code-questions.ts#L31)
- **T3 Code · 7985efc**。Claude 和 Codex adapter 都产生 user_input，Web 共用一个答题面板和 respondToUserInput，再由各 adapter 转成 updatedInput 或原生 question ID 对应的答案数组。公共模型覆盖多选、说明、预览和自定义回答；所查 Codex 转换未完整传递 isSecret/isOther。ACP adapter 将可识别的 elicitation 表单映射到同一路径。[公共模型](https://github.com/pingdotgg/t3code/blob/7985efcbe7a7ec4b8823be257934037f5279c682/packages/contracts/src/orchestrationV2.ts#L1586) · [Claude](https://github.com/pingdotgg/t3code/blob/7985efcbe7a7ec4b8823be257934037f5279c682/apps/server/src/orchestration-v2/Adapters/ClaudeAdapterV2.ts#L13589) · [Codex](https://github.com/pingdotgg/t3code/blob/7985efcbe7a7ec4b8823be257934037f5279c682/apps/server/src/orchestration-v2/Adapters/CodexAdapterV2.ts#L6911) · [UI](https://github.com/pingdotgg/t3code/blob/7985efcbe7a7ec4b8823be257934037f5279c682/apps/web/src/components/chat/ComposerPendingUserInputPanel.tsx#L277) · [提交](https://github.com/pingdotgg/t3code/blob/7985efcbe7a7ec4b8823be257934037f5279c682/apps/web/src/components/chat/usePendingThreadRequests.ts#L393) · [ACP](https://github.com/pingdotgg/t3code/blob/7985efcbe7a7ec4b8823be257934037f5279c682/packages/provider-acp/src/server/adapter.ts#L8839)
- **Paseo · af36a85**。Claude 和 Codex 都发 permission_requested，其中 kind=question 选择共享表单。UI 用 header 作键、以字符串提交，Codex adapter 再找回原题 ID；重名 header 或多选标签中的逗号会产生歧义。所查共享表单也未消费 isSecret。通用 ACP adapter 可提交权限 optionId，未发现同样的 ACP 结构化问卷处理。[Claude](https://github.com/getpaseo/paseo/blob/af36a85a8f1a455659827f88356a0e70068809ed/packages/server/src/server/agent/providers/claude/agent.ts#L5920) · [Codex](https://github.com/getpaseo/paseo/blob/af36a85a8f1a455659827f88356a0e70068809ed/packages/server/src/server/agent/providers/codex-app-server-agent.ts#L8105) · [表单](https://github.com/getpaseo/paseo/blob/af36a85a8f1a455659827f88356a0e70068809ed/packages/app/src/components/question-form-card-core.ts#L26) · [UI 回传](https://github.com/getpaseo/paseo/blob/af36a85a8f1a455659827f88356a0e70068809ed/packages/app/src/agent-stream/view.tsx#L1601) · [Codex 回答映射](https://github.com/getpaseo/paseo/blob/af36a85a8f1a455659827f88356a0e70068809ed/packages/server/src/server/agent/providers/codex-app-server-agent.ts#L1459) · [ACP 权限](https://github.com/getpaseo/paseo/blob/af36a85a8f1a455659827f88356a0e70068809ed/packages/server/src/server/agent/providers/acp-agent.ts#L4732)

ACP v1 明确区分权限请求与 elicitation/create。结构化表单和外部 URL 要分别声明能力。未来接入时应保持 accept、decline、cancel 三种结果；表单只收非敏感数据。当前 Cala 仅实现前述权限回调。[ACP 官方规范](https://agentclientprotocol.com/protocol/v1/elicitation)

## API 对齐样例

保留 Task 下现有 requests 和 respond 路由。在查询和待处理事件上加同一个派生的 interaction，从已存的 method/params 生成，旧记录也能显示。迁移时原字段与原回答格式可继续服务旧客户端。以下仅列相关字段。

```json
{
  "id": "r1",
  "task_id": "t1",
  "status": "pending",
  "interaction": {
    "kind": "question",
    "questions": [{
      "id": "q0", "header": "适配渠道", "text": "第一版要支持哪些渠道？",
      "mode": "multiple", "allow_text": true, "secret": false,
      "options": [
        {"id":"o0","label":"飞书","description":"群里收取结果"},
        {"id":"o1","label":"Slack","description":"频道里收取结果"}
      ]
    }]
  }
}
```

同一路由 POST，服务端从请求记录识别 provider。选项与补充文字分别提交，标签本身可以包含逗号。

```json
{"response":{"kind":"question","answers":[{"question_id":"q0","option_ids":["o0","o1"]}]}}
```

纯文本题传 `{"question_id":"q0","text":"先做手机端"}`。审批采用 `interaction.kind="approval"`，附实际操作、影响范围和允许的 actions；提交 `{"response":{"kind":"approval","action_id":"a0"}}`。每个 action 对应这一次请求内的准确决定，包括拒绝、允许的范围或取消。Core 同时检查 provider 提供的选择与 Cala 已支持的范围；前端不生成审批政策。

## 映射与恢复

- ID 只在当前 request 内有效。按原始数组位置稳定生成，避免展示文本、翻译或重复标签参与客户端回传。Core 用原始参数查回 Codex ID、Claude 原题面和原始标签。Claude 原题面重复且无法无歧义编码时，明确返回错误，不覆盖前一道回答。
- 每题独立描述单选、多选、纯文本、可否补充、选项说明及 secret。Claude 读取 multiSelect；Codex 分开读取 options、isOther、isSecret，返回数组不代表 UI 必须多选。保留原生的请求级 isBlocking 标志，现有 waiting_state 会把提问统一记作 needs_input，应单测非阻塞请求。原生可见预览等有意义的可选字段按需透出。
- 一份投影、一份反向转换，覆盖 GET、实时通知、在线回答和重启后回答。客户端重连先读活动列表，以 request ID 合并事件；answering 显示处理中。另一个设备先回答或 provider 撤回后刷新状态，不重发。现有多机写入仍回到 Task 所属 Core。
- 复用 pending → answering → answered、expired 与现有会话事件。Core 重启后无法给旧 stdio 写 RPC，已有逻辑会先记下决定，待所有请求处理完后用原 Session 接续。发送结果不确定的 answering 会过期。历史卡按同一 ID 关联问题与结果。[请求存储](../../crates/cala-core/src/task/request.rs) · [恢复](../../crates/cala-core/src/task/recovery.rs) · [在线 RPC](../../crates/cala-core/src/runtime/session.rs)
- secret 需要贯穿落库和展示。当前 answered 事件会写入完整 response，恢复提示也会拼入历史答案。建议秘密只投递给在线 provider；事件和历史只记「已提供」，断线确需原值时重新向用户索取。群聊提示改在已配对的私密界面回答。不能只给输入框加掩码。
- 最小验收覆盖 Claude 单选/多选、Codex 自由输入和 secret、ACP 审批、旧请求重连、跨端重复回答和重启后回答。桌面与飞书对同一个 request 使用相同 POST；纯展示变化无需触碰其余 provider events。


## Session 配置的对照

| 项目与版本 | 模型与审批的生效方式 |
| --- | --- |
| Orca · 4f4bcfa | Codex 将模型和权限随下一轮 turn/start 提交。Auto 对应 workspace-write 和 auto_review，Full 对应 danger-full-access 和 never。[模式](https://github.com/stablyai/orca/blob/4f4bcfaa7b18761bd266988123561dd2da98ee4d/src/shared/agent-launch/permissions/codex-permission-policy.ts#L20-L45) · [下一轮参数](https://github.com/stablyai/orca/blob/4f4bcfaa7b18761bd266988123561dd2da98ee4d/src/main/codex/structured/turns/codex-structured-turn-start.ts#L141-L157) |
| T3 Code · 7985efc | 同实例先保存模型，跨实例等用户发消息再切。Codex 适配器将档位映射成 reviewer、审批策略和沙箱；Claude 对应自己的 permissionMode。[模型选择](https://github.com/pingdotgg/t3code/blob/7985efcbe7a7ec4b8823be257934037f5279c682/apps/web/src/components/chat/useApplyThreadModelPick.ts#L17-L39) · [Codex 档位](https://github.com/pingdotgg/t3code/blob/7985efcbe7a7ec4b8823be257934037f5279c682/apps/server/src/orchestration-v2/Adapters/CodexAdapterV2.ts#L861-L908) |
| Paseo · af36a85 | Codex 在下一轮应用模式和模型。Claude 直接调用活动 SDK 的 setModel/setPermissionMode。AgentManager 将生效配置发布给其他端。[Codex 映射](https://github.com/getpaseo/paseo/blob/af36a85a8f1a455659827f88356a0e70068809ed/packages/server/src/server/agent/providers/codex-app-server-agent.ts#L374-L402) · [Claude 切换](https://github.com/getpaseo/paseo/blob/af36a85a8f1a455659827f88356a0e70068809ed/packages/server/src/server/agent/providers/claude/agent.ts#L3102-L3143) |

Cala 的前端通过一个 PUT 保存下轮选择。Codex 单独配置 reviewer 与沙箱，Full Access 沿用 on-request；本机 app-server 的 ThreadStartParams 明确将 auto_review 定义为原生风险评审。已实现的契约和兼容边界见 [API](../api.md#session-configuration)。[Codex app-server](https://developers.openai.com/codex/app-server)
