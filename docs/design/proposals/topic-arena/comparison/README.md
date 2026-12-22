# 竞赛会话对比

| | 2–3 项 | 20 项 |
| --- | --- | --- |
| 桌面 App 与 Web | [实时会话](live/desktop.png) · [采用后](live/adopted.png) | [固定一项，切换另一项](many-desktop.png) |
| iOS App | [左右切换](ios.png) · [上下对比与采用](live/ios.png) | [所有方案](many-ios.png) |

## 入口

- 桌面点未决竞赛方案，2–3 项默认并排，4 项起显示可搜索的名单和两栏会话。3 项时固定其中一项也能进入双栏对照。顶部「会话」打开当前栏的完整会话。
- iOS 点方案进入对应会话，点字母或在消息区左右滑动切换。「对比」把两栏会话上下排列。软键盘弹出时显示正在输入的一栏，收起后恢复对比。
- 每个可见栏独立跟随消息和工具进度，向上滚动可停留在历史消息。草稿、附件、发送、排队、停止和审批都只作用于所在会话。
- 「需要你」中的审批、提问仍直达发出请求的会话。进行中的方案可以查看过程，存在未结束的会话或未决子竞赛时不能采用。历史记录仍按会话回看。

## 采用

「采用」固定在输入框上方，桌面各栏按行对齐。点击「采用 B 并继续」，原处显示「正在采用 B」，其他方案暂时不可选。原工作区有新改动时先确认。采用成功后，B 在原位置展开为单会话，保留草稿，显示自动续跑消息。失败时保留选择并可重试。保留原方案和子竞赛沿用原流程。

## 实测

[工作中](live/verified/desktop.png) · [采用后](live/verified/adopted.png) · [Web 深色模式](live/verified/web.png) · [20 组协作](live/verified/teams.png) · [iOS 对比](live/verified/ios.png) · [iOS 输入](live/verified/keyboard.png)

使用隔离 Core 和仓库内的 Codex 协议测试程序，未调用付费模型。

- `python3 scripts/smoke_races.py` 验证顶层竞赛续跑沿用原会话，重复采用只续跑一次，子竞赛和保留原方案不续跑。
- `node scripts/smoke_race_ui.cjs --progress` 验证三栏、固定双栏、完成与工作中混排、多行输入、单独补充指令及追问。
- `node scripts/smoke_race_ui.cjs --compare` 覆盖 2、3、20 组，检查草稿、阅读位置、同名图片、网络失败重试、筛选、固定和采用。
- `node scripts/smoke_race_ui.cjs` 回归会话目录、键盘、减少动效、历史只读和 27 组中的执行会话审批。
- `CalaUITests/WorkspaceTests/testRaceComparison` 在 iOS App 里从 A 滑到 B，上下对比并在 B 输入，采用后检查原会话收到自动续跑消息且草稿保留。

[多会话 ImageGen 设计提示词](live/prompts.md) · [初版设计提示词](prompts.md) · [API](../../../../api.md#topic-竞赛)
