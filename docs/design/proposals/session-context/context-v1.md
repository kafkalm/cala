# Context Window — 待确认

点击输入区剩余比例，向上弹出右对齐的 304px Base UI Popover。沿用现有柔和玻璃材质，Escape / 点击外部关闭，焦点归还触发器。不改变现有 composer 顺序。

内容：当前生效模型、API remaining_percent、used_tokens、limit_tokens。未知项显示 —，不拿累计消耗代替上下文。百分比依照 Core 原值，不自行根据原始 token 重算；不同 Agent 的容量口径不同。图中的数值仅为动线示例。

Compact 单击请求一次；处理中禁止重复提交，可关闭弹层；成功等待新 context_usage 测量，不伪造降低值；失败原位显示错误和重试。主按钮根据后端能力和当前运行状态启用，不擅自打断正在执行的任务。

本地 docs/api.md 和 crates 查询代码仅提供 context_usage 与原生 compaction 事件清空旧测量，尚未找到手动 Compact 公共接口。实现前需后端提供能力、触发接口、可调用状态、运行任务处理语义及完成/失败信号。

生成图存在两处示意偏差：底部输入区顺序须保持当前实现；Updated 状态触发器也必须更新到 96%，不能仍显示 84%。不照搬这两处。
