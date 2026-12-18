# Cala Bot · main 设计评审

[当前方案](README.md) · 2026-12-16 · `8cb4ad0 → 2a6ee7e`，52 个提交

**第五版修订**　⌘K 保留 Go To。⇧⌘K 唤起管家，与历史面板共用 A2UI 和 [Cala CLI](cli.md)。主要修订集中在会话定位、竞赛决策和交付状态。以下结论已同步至[交互](behavior.md)、[架构](architecture.md)、[数据契约](contracts.md)和[验收](acceptance.md)。优先级表示沿用旧稿的影响，产品功能仍待实现。

## 先看入口

![独立搜索键与管家唤起键](quick-bot.png)

| 位置 | 本轮建议 |
| --- | --- |
| 桌面 | Go To 和 Cala Bot 相邻。右端仍是「待合入」「需要你」。指标跟随看板范围。桌面入口保留头像和名称，见[当前实现](implementation/first.png) |
| 手机 | 底部保留三个标签和独立搜索键，设置旁放管家头像。会话与紧凑布局从现有菜单进入。阅读历史不自动开麦 |
| 管家 | 「全部」看操作，「决策」看当时选了什么，「跟进」管理委托。取消重复铃铛，蓝点仅表示管家有未读结果 |

对照 [main 桌面实测](../monitor-notifications/implemented-toolbar.png) · [main 手机实测](../monitor-notifications/implemented-phone.png) · [第四版桌面](workspace-main.png) · [第三版桌面](workspace.png) · [第三版手机](phone.png)

## 关键问题

| 优先级 | 沿用旧稿会发生什么 | 修订与依据 |
| --- | --- | --- |
| P1 | **可能写到失效会话。** 用户从已淘汰的 B 继续，或把子赛赢家当成可写目标 | 先检查执行机、轮次、根会话和实际请求。只读时保留草稿，选定可写目标后再发。执行组采用后候选都只读。[竞赛视图](../../../../crates/cala-core/src/api/races.sql) · [会话限制](../../../../desktop/src/shared/session/SessionFrame.tsx) |
| P1 | **历史漏记采用。** 只读问答事件找不到用户或指挥选了哪个方案 | 采用在 [decide](../../../../crates/cala-core/src/api/races.rs) 的事务中落库。成功才新增一条决定。保留原方案也记。旧轮次不补猜时间、操作者或理由 |
| P1 | **说一句查询可能新建 Topic。** 桌面 Go To 对非精确匹配默认选中创建行 | Go To 保留原生回车行为。Bot 独立解析，不能模拟回车。只在明确指示创建时调用 CLI。[GoTo 的 quickIndex 与 activate](../../../../desktop/src/shared/navigation/useGoTo.tsx) |
| P1 | **会提前报告完成。** 候选全跑完还可能等待采用，会话完成也可能尚未合入 | Topic 按 Core 聚合状态判断，Git 复用 [mergeQueue](../../../../desktop/src/shared/spaces/boardModel.ts)。顶栏按请求和异常计数，列头数 Topic。待采用单列原因，不能伪造审批请求 |
| P1 | **已升级设备可能跳过建表。** 旧稿拟用数据库版本 10 | [Db::open](../../../../crates/cala-core/src/sqlite.rs) 已用 10 加入工作目录路径。下一空闲版本暂定 11，实施时复核 |
| P2 | 顶栏挤占现有通知，手机多一组导航，快捷键可能抢焦点 | 复用[通知与指标](../monitor-notifications/README.md)、[手机布局](../../../../desktop/src/ios/spaces/workspace.css)与[终端按键边界](../../../../desktop/src/desktop/session/SessionTerminal.tsx)。界面使用「会话」，文案接七语言目录 |

## 20 个方案时怎么用

![手机查看采用记录，Q 能继续，B 保留只读入口](phone-main.png)

| 目标 | 从工作区出发 | 预期操作 |
| --- | --- | --- |
| 打开 Q 组等我的问题 | ⇧⌘K，说「去发布说明里 Q 组等我回答的地方」 | 唯一请求直接打开，零次额外点选。审批在原会话处理 |
| 回看哪个方案被采用 | 点头像 → 决策 → 对应记录 | 从默认「全部」开始共 3 次点选。已采用项优先，图中同时展示用户关注的 B，其余从全部会话查找 |
| 查看任意候选 | 决策详情 → 全部会话 → 搜索字母、Agent 或模型 → 点会话 | 从详情再点两次并输入关键词，返回保留原位置。字母绑定原轮次，不按筛选结果重排 |
| 修改或采用 | 创建前复用现有名单编辑器，运行后从竞赛栏或原会话采用 | 点字母只查看。原工作区变化时再确认一次。成功后历史只读，下次变更发起新指令 |

**大名单只展示必要内容。** 2–3 个候选默认展开，4 个起复用缩略格，最多四行。主线[会话目录](../../../../desktop/src/shared/topics/SessionDirectory.tsx)负责检索和键盘定位。当前目录按 Topic 展示，若从一轮进入，应加轮次筛选并保留返回位置。模型的 8 项上下文预算不能截掉用户明确点名的第 17 项。

| 主线已有的紧凑显示 | 手机候选 | 已采用的会话 |
| --- | --- | --- |
| ![桌面 20 个候选](../topic-arena/race-20-dark.png) | ![手机 Q 等待审批](../topic-arena/race-20-mobile.png) | ![采用结果](../topic-arena/race-adopted.png) |

## 复核范围

- 重新获取远端，HEAD、origin/main 与 FETCH_HEAD 同为 `2a6ee7e`。对照[已确认设计](../../approved-implementation.md)、[竞赛协议](../../../api.md#topic-竞赛)和真实调用路径。
- 运行当前 worktree 中 race-board、race-draft、workspace-board、workspace-operations、workspace-snapshot、i18n 六组测试，36 项通过。当前目录没安装依赖，测试用同提交另一 checkout 的 esbuild 加载本地源码。
- 在内存里调用主线的 [raceBoard、raceAttention 和 rosterLayout](../../../../desktop/src/shared/topics/raceBoard.ts)。5 种指挥 × 4 种执行组成 20 个不同组合、40 个会话。Q 的子会话待审批时定位正确。完成后 20 组可用，采用 Q 后该组两个会话留在当前结果中。322 px 行内容宽显示 20 项，219 px 显示 15 项及另外 5 项入口。27 项在 322 px 显示 19 项及另外 8 项入口。
- 用仓库基础 SQL、版本 10 的路径变更、真实竞赛视图和提案表做内存检查。独立竞赛 20 项完成且未采用时为 `needs_you`，采用 Q 后为 `done`，19 个候选只读。旧 B 失败不改变结果，Q 再次等待回答则回到 `needs_you`。10 万条活动的分页、去重和提醒恢复检查通过。
- 目录与 16 条 A2UI 消息示例复核通过。上述为设计与逻辑检查。未启动真实 Agent 竞赛、运行完整数据库升级、测量真实语音耗时或在 App / Web 操作尚未实现的管家。
