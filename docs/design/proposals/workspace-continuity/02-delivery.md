# 02　断网后自动核对消息

[六项总览](README.md)　/　[前次丢响应实验](../../alma-research.md)

**[本分支实现](implementation/README.md)**　回复、插话和排队均复用操作回执。桌面已测带附件丢响应、重开会话和同文新草稿。

**回执保留 7 天**　从执行机确认普通消息已受理或明确拒绝开始计时。到期只清回执和去重键，聊天记录保留。超过 7 天后查不到回执，仍按待确认处理，不自动重发。Bot、未决、结果未知和旧版无日期记录保留。见[数据库清理方案与实测](07-retention.md)。

**你发了「继续」，地铁里断网。重开时和会话一起核对，已收到就消掉待确认，下一条草稿还在。** 正常发送不多一次请求。桌面和 iOS 都沿用输入区，用户不用记编号、开新页面或手动刷新。

```mermaid
flowchart LR
    A[照常发消息] -->|成功| B[更新原会话]
    A -->|响应丢失| C[重连时同步会话]
    C --> D[只查那次发送的已有回执]
    D -->|已受理| B
    D -->|明确未执行| E[原处可重试]
    D -->|仍不确定| F[保留原文和查看记录]
```

## 正文能帮到哪一步

[会话原本就会刷新](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/desktop/src/shared/session/SessionFrame.tsx#L674-L762)。继续用它恢复用户看见的消息和位置。判断某次发送是否成功时，远端正文有个缺口。

| 实际顺序 | 远端记录 | 能从正文判断哪次已收到吗 |
| --- | --- | --- |
| 上午已发「继续」，下午再发「继续」后掉线 | 只有一条「继续」 | 可能只是上午那条 |
| 同一回合插话，随后又普通回复「继续」 | 两条文字相同，事件类型不同 | 能看出有两条，无法把某次点击与事件一一对应 |

在真实 Core 上分别发送插话和回复，两次均不读取 POST 响应。事件里分别有 `prompt, turn_id` 和 `prompt, resumed`，都没有这次请求的键。[现有回执](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/crates/cala-core/src/api/receipts.rs#L78-L122)能分别查到两次成功，重启 Core 后仍能查到。测试中使用原键重放，事件仍只有两条。另一次过早断开只查到 404，无法据此断定未送达。

## 最少改动

1. **记住自己已发出的操作。** [立即发送](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/desktop/src/shared/session/SessionFrame.tsx#L874-L908)现在只记待确认标记，[排队发送](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/desktop/src/shared/session/SessionMessaging.tsx#L50-L87)已经有本地条目 ID。立即发送沿用[新建话题的做法](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/desktop/src/shared/topics/TopicCreateDialog.tsx#L149-L162)，在原待确认位置保存这次实际写入的键，关联原草稿及已上传附件。排队首次出队直接复用[条目的 UUID](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/desktop/src/ui/newId.ts)。落盘失败保留输入并就地重试。沿用原配对、主机和任务范围。
2. **沿用一个通用能力。** 用现有 `idempotencyKey` 传给 [Web](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/desktop/src/api/host.ts#L142-L154)、[桌面](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/desktop/feishu-menu.cjs#L64-L75)及 [iOS](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/ios/Cala/MobileHost.swift#L108-L115)。[跨机请求](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/desktop/remote-operation.cjs#L7-L45)已经会核对一次，但临时映射重启后会丢，直连也不会自动补键。只有待确认项在恢复时随原刷新查一次目标主机的 [已有回执路由](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/desktop/workspace-routes.cjs#L116)。已在查询就合并，仍处理中等下一次正常同步。省掉新消息编号、专用接口和独立轮询。
3. **复用原发送分支。** 一次实际写入用同一键。只有 [明确的 409](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/desktop/src/shared/session/sendTurn.ts) 表示未插入才能切到回复，明确忙碌才回队列。改路径或在明确拒绝后重新提交时换键，避免取回上次的拒绝。结果未知只查询，不自动补发。只暂停该会话的后续出队。

| 回执 | 原位置怎么变 |
| --- | --- |
| 已结束且业务确认受理 | 只清掉对应发送，沿用刷新回来的正文。下一条即使同文也保留。受理与 Agent 完成分开 |
| 仍在处理或暂时离线 | 保留原状态。查询接口的 200 或处理中 202 都不能判成功 |
| 明确拒绝且未执行 | 原因和重试留在输入区或队列行，旧消息不覆盖新草稿 |
| 结果未知、404、超时、旧版没有键 | 沿用[查看记录与人工核对](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/desktop/src/shared/session/SessionFrame.tsx#L1350-L1379)，不猜测。配对变更后不向新主机查旧记录 |

**范围**　先覆盖回复、插话和排队。审批、Bot 维持原流程。服务端不建表，不为每个 Agent 解析专属正文。

**验收清单**　带附件丢响应后杀掉 iOS App 再打开，两端只见一次发送。覆盖直连、跨机、相同文字连发、插话转回复、忙碌转排队、20 个会话恢复和换配对。分别核对未知不重发、回执迟到不删新草稿、正常成功不补查。新客户端已测桌面重新加载，iOS 真机杀进程和切网仍待验证。
