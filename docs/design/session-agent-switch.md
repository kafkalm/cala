# 同一 Session 切换 Agent

```text
Topic
├─ Task A → Cala Session A → Codex 原生会话 1 → Claude 会话 2 → Codex 会话 3
└─ Task B → Cala Session B
```

Core 保存 Task 的会话时间线。继续使用当前 Agent 时恢复当前原生会话。切换 Agent 时，Core 关闭旧 CLI，在原工作目录新建目标会话，传入历史和本次请求。旧审批随交接过期，已派出的其他 Task 继续运行。

支持历史注入的 Codex 直接接收角色消息；其他 CLI 通过带角色标记的文本接手。各 Agent 可以按事件游标回读同一 Task 的记录。

[切换接口、交接回执及失败恢复](../api.md#switching-the-agent)
