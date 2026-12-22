# 竞赛结果对比

| | 2–3 项 | 20 项 |
| --- | --- | --- |
| 桌面 App 与 Web | [并排看结果](desktop.png) | [固定一项，切换另一项](many-desktop.png) |
| iOS App | [左右切换，上下对比](ios.png) | [所有方案](many-ios.png) |

## 入口

- 桌面点未决竞赛方案，默认在同一页并排看各方最后回复。点「查看会话」可看过程，顶部直接切换方案或返回「对比」。4 项起显示可搜索的名单和两份结果。3 项时固定其中一项也能进入双列对照。
- iOS 点方案进入对应会话，点字母或在消息区左右滑动切换。「对比」把两份结果上下排列。用图标打开全部方案，在同一层搜索模型、筛选状态。
- 「需要你」中的审批、提问仍直达发出请求的会话。进行中的方案可以查看过程，存在未结束的会话或未决子竞赛时不能采用。历史记录仍按会话回看。

## 采用

「采用 B 并继续」在 B 的原会话和工作区续跑一次。原工作区有新改动时先确认。保留原方案和子竞赛沿用原流程。

## 实测

[桌面](verified/desktop.png) · [Web 深色模式](verified/web.png) · [20 组协作](verified/teams.png) · [iPhone 16 Pro 模拟器](verified/ios.png)

使用隔离 Core 和仓库内的 Codex 协议测试程序，未调用付费模型。

- `python3 scripts/smoke_races.py` 验证顶层竞赛续跑沿用原会话，重复采用只续跑一次，子竞赛和保留原方案不续跑。
- `node scripts/smoke_race_ui.cjs --compare` 覆盖 2、3、20 组，检查草稿、阅读位置、同名图片、网络失败重试、筛选、固定和采用。
- `node scripts/smoke_race_ui.cjs` 回归会话目录、键盘、减少动效、历史只读和 27 组中的执行会话审批。
- `CalaUITests/WorkspaceTests/testRaceComparison` 在 iOS App 里从 A 滑到 B，上下对比后采用 B，检查原会话收到自动续跑消息。

[ImageGen 设计提示词](prompts.md) · [API](../../../../api.md#topic-竞赛)
