# 竞赛验收

[六项总览](README.md) · [桌面定稿](drafts/discussion-desktop.png) · [iOS 定稿](drafts/discussion-ios.png) · [实测截图](implementation/README.md) · [接口](../../../api.md#topic-竞赛)

**每场默认直接开赛。** 选「先讨论验收」后，独立的验收 Agent 才会介入。个人赛也能用，无需额外设置指挥。

![新建话题的两个开赛入口](implementation/discussion-entry.png)

## 赛前讨论

例如要求给订单列表增加 CSV 导出。Agent 会先问「只导出当前页，还是全部符合筛选条件的订单？」。回答后，右侧列出本场标准。再说「别忘了中文在 Excel 里要能正常显示」，Agent 会在原有标准里补上这一项。

![桌面左侧讨论，右侧同时显示标准和参赛方](implementation/discussion.png)

| iOS 讨论 | 点开底部标准后确认 |
| --- | --- |
| <img src="implementation/ios-light-discussion.png" width="295" alt="在会话里补充要求"> | <img src="implementation/ios-light-standards.png" width="295" alt="底部面板显示三条标准和开赛按钮"> |

- 只需要描述期望结果。所有标准共用一份清单，用户无需写脚本、选择检查方式或逐项打勾。
- 只有最新回复给出完整标准，且输入框没有待发送的补充时，才可点「确认并开赛」。键盘发送消息不会开赛。
- 关闭后，同一设备可以从原入口继续讨论。可返回修改参赛方，或关闭验收直接开赛。目标、附件或起点变化时重新核对标准。

## 从确认到采用

```mermaid
flowchart TD
  A[选好参赛方] -->|开始竞赛| B[按原流程执行]
  A -->|先讨论验收| C[独立 Agent 追问或提出标准]
  C -->|继续补充| C
  C -->|确认并开赛| D[所有参赛方收到同一版标准]
  D --> E[每一路完成后分别验收]
  E --> F[查看逐条结论和依据]
  F -->|发回某一路并发送| G[仅该路继续执行]
  G --> E
  F --> H[沿用原有决定者]
  B --> H
  H --> I[采用结果或放弃]
```

![候选 B 的导出范围不符合标准，展开可查看依据并发回](implementation/evidence.png)

**验收和选胜者分开。** 验收 Agent 读取候选答复、变更概览和独立的文件副本，按每条标准给出结论与依据。无法核实的行为标为证据不足。「发回 B」把问题填进 B 的输入框，由用户决定是否发送。

个人赛、协作赛仍由用户决定。执行者竞赛勾选「指挥来选」后，只把全部通过的候选交给指挥。没有合格候选时交回用户。采用前再次核对候选版本，过期的结论不能用于自动采用。

## 验证范围

- [Core 回归](../../../../scripts/smoke_acceptance.py)覆盖追问、补充、确认前没有参赛任务、过期结果、单路重验、协作、自动选择和 20 路竞赛。[普通竞赛](../../../../scripts/smoke_races.py)保留直接开赛流程。
- Electron 验证回到草稿、键盘发送、查看依据和[20 路滚动](implementation/discussion-20.png)。[iOS 自动测试](../../../../ios/UITests/WorkspaceTests.swift)覆盖补充标准、底部确认和查看 20 路竞赛的验收详情。
- 当前由支持独立只读调用的 Codex 担任验收 Agent。双方连接真实 Core，测试使用本地 Agent 协议夹具。模型判断质量和 iOS 真机体验仍需单独验证。
