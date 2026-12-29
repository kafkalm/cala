# 从 Alma 学什么

**这份报告保留最初的参考和实验。当前建议见[六项方案与主线复核](proposals/workspace-continuity/README.md)。** 后续已补测真实看板响应、断线恢复、中英文记忆和 macOS 电源请求。

| 原始问题 | 复核后保留的方向 |
| --- | --- |
| 竞赛怎么公平比较 | [验收可选，赛前商定标准，赛后逐路核对](proposals/workspace-continuity/01-race.md) |
| 切网时这条消息收到没有 | [只核对未决发送，复用原回执](proposals/workspace-continuity/02-delivery.md) |
| 人走开后电脑睡了怎么办 | [一个开关，执行任务或插电开启外网访问时保持唤醒](proposals/workspace-continuity/03-awake.md) |
| 大看板的流量花在哪 | [保留已有效的进度更新，先验证压缩](proposals/workspace-continuity/04-board.md) |
| Bot 为什么漏掉旧偏好 | [中英文都按正文相关性排序](proposals/workspace-continuity/05-memory.md) |
| 怎样继续原来的讨论 | [先打开已关联记录，再按来源验证接手](proposals/workspace-continuity/06-sessions.md) |

**初次对照范围**　2026-12-26，按 [Alma c1492937](https://github.com/yetone/alma/tree/c1492937cba9bf1453f584de954323423a180e1a) 和 [Cala 572f7f3d](https://github.com/kafkalm/cala/tree/572f7f3dda70c5ada39437326bf7a46df5db422c) 核对。下文实验用后者的临时副本。当前工作树为 `40478150`，复核基线为 [4fcf5976](https://github.com/kafkalm/cala/tree/4fcf5976b04e239f7515ae672755dc2f9275ddc5)。建议均未接入产品。

## 1　让用户一眼选出值得合入的版本

Alma 有三处容易混淆。[普通看板](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/server-go/internal/board/board.go#L1-L14)在 Agent 停下后进入待验收。[Legion 的竞速模式](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/server-go/internal/legion/core.go#L776-L784)写在给指挥的指令里。[复盘命令](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/server-go/internal/legion/ops.go#L325-L360)才会在小队的项目目录实际运行验收目标，记录[退出码、耗时、输出末尾](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/server-go/internal/legion/ops.go#L2410-L2445)。[回归测试](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/server-go/internal/legion/legion_test.go#L786-L807)要求命令退出码为 3 时任务仍在进行。这段复盘逻辑只用小队目录，未逐一测试候选分支。

Cala 已经有[独立工作树和采用流程](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/docs/api.md#L110-L120)。[结果接口](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/crates/cala-core/src/api/races.rs#L299-L316)给出状态、摘要和事件号，[采用检查](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/crates/cala-core/src/api/races.rs#L420-L464)关注候选是否完成、原目录是否变化等。[指挥评审](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/crates/cala-core/src/api/races.rs#L519-L541)可以读代码。用户仍得从每一版的自述里判断它们到底跑了哪些测试。

**建议把 Alma 的验收命令用到 Cala 的每份候选上。** 用户在项目里选一次已有检查命令，Core 在候选工作树里限并发执行。保留当前三列看板和采用流程。验收结果只影响用户判断，不替用户选赢家。

```mermaid
flowchart LR
    G["同一条项目检查"] --> A["A · 通过"]
    G --> B["B · 失败"]
    G --> C["C · 未运行"]
    A --> D["看差异，再采用"]
    B --> E["带失败输出回原会话"]
    E --> F["只复查修改过的版本"]
    C --> H["补跑或手动评审"]
```

- **桌面**在现有[候选目录](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/desktop/src/shared/topics/RaceCompare.tsx#L127-L168)按结果筛选。20 项混合通过、失败、超时、未运行，卡片只显示汇总。iOS 在所属候选内查看失败摘要和返回原会话的入口。
- 结果绑定命令和本次代码快照，包含未提交改动。验完又改过代码，就撤掉旧的通过标记。无命令的调研和设计任务保持原样。
- **另一条值得学的交互**见 Alma 官方[开工前分工图](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/website/docs-src/public/legion/zh-briefing.png)和[进行中提问图](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/website/docs-src/public/legion/zh-battle.png)。两人都计划改同一文件时，就地选负责人。[冲突由指挥申报](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/server-go/internal/legion/core.go#L887-L899)，[选择再传回指挥](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/server-go/internal/legion/battle.go#L471-L490)。这只适合共享目录的协作任务。独立竞赛里改同一个文件很正常。

## 2　把手机上的「我刚才发出去了吗」交给 Core

**Alma 有两套实现。** 自家聊天在 iOS [先存消息 ID 和文字](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/ios-native/Alma/Chat/ThreadModel.swift#L921-L931)，再[按服务端回显核对](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/ios-native/Alma/Chat/ThreadModel.swift#L1145-L1176)。重开时未确认的气泡允许手动重试，普通附件不在这份恢复记录里。herdr 的 [AgentUnsent](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/ios-native/Alma/Agents/AgentUnsent.swift#L30-L38) 则先写回对应会话的草稿。[复盘 560](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/postmortem/560-a-message-the-agent-never-got-was-lost.md)解释了原因，用户可能早已切走，或正在写下一条。

[发送前](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/desktop/src/shared/session/SessionFrame.tsx#L875-L906)只[持久化了 pending](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/desktop/src/shared/session/SessionFrame.tsx#L464-L470)，丢响应后有[人工核对入口](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/desktop/src/shared/session/SessionFrame.tsx#L1350-L1366)。[排队消息](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/desktop/src/shared/session/SessionMessaging.tsx#L48-L77)可跨重启保存，发送中的条目恢复为暂停。用实际 [remoteOperation](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/desktop/remote-operation.cjs#L4-L44) 和模拟丢响应的传输做了三组检查。

| 普通 reply 未显式给键 | 观察到的请求 |
| --- | --- |
| 直连入口 Core，hostId 为空 | 一次 POST，没生成操作 ID，也没有自动查回执 |
| 跨机，同一进程内手动重试 | 先查目标机回执，结果不明时保留原键 |
| 跨机，重载模块后再次提交相同请求 | 新生成了另一个键。重载本身不会自动提交 |

**做法**　参考[快速创建 Topic 时传入操作键](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/desktop/src/shared/spaces/useWorkspace.tsx#L275-L293)的做法，让每次回复或插话都带一个可跨重启保存的 UUID。复用 [iOS 请求桥](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/ios/Cala/MobileHost.swift#L100-L113)、[operation 查询](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/desktop/workspace-routes.cjs#L115)和 [Core 回执](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/crates/cala-core/src/api/receipts.rs#L78-L110)。重开后按原配对、执行机、Task 和操作 ID 查询。成功只清对应草稿，明确失败保留输入。仍在处理、查不到或结果未知时保留核对入口，绝不因一次超时重发。回执成功代表 Core 已处理该请求，Agent 的执行结果仍看会话。

连续发送两条相同的「继续」要有不同 ID。[插话遭明确拒绝后转普通回复](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/desktop/src/shared/session/sendTurn.ts#L10-L26)也要换键，因为[同键换请求会被拒绝](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/crates/cala-core/src/api/receipts.rs#L141-L177)。验收时在 Core 收到消息后断网并杀 App，重开只读回执，已成功的那条只执行一次，下一条草稿还在。

### 让手机真正接得上

| 场景 | Alma 的经验 | Cala 可以怎么做 |
| --- | --- | --- |
| 关窗去吃饭 | [复盘 520](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/postmortem/520-an-agent-in-herdr-did-not-keep-the-mac-awake.md)发现最初只覆盖自家 Agent。修复后[只看本机工作的 herdr 面板，结束延迟 45 秒释放](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/desktop-native/internal/app/ux22_awake.go#L49-L126)，另有独立的常驻选项 | Cala 的[闲置进程回收](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/crates/cala-core/src/runtime/session.rs#L545-L558)解决的是空闲进程的资源占用。由执行机 Core 跟踪真实运行和后台工作，排除纯等待审批与空闲会话。屏幕可熄灭，合盖休眠不承诺。关窗口、两任务交替和远端任务都要验 |
| 锁屏收到提问 | Alma [按需过滤通知](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/server-go/internal/mobilepush/prefs.go#L128-L156)。herdr 的[通知按钮](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/ios-native/Alma/Agents/AgentNotificationActions.swift#L47-L55)要重读屏幕后才发按键 | Cala [已有应用内列表，缺系统推送](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/docs/mobile-features.md#L111)。如接入 APNs，先只提醒阻塞问题。点开按执行机、任务、请求 ID [定位问题或回执](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/desktop/src/shared/session/SessionFrame.tsx#L1013-L1040)，[复核仍待答](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/crates/cala-core/src/task/request.rs#L104-L107)。电脑先答就看回执，不再弹审批 |

系统推送另需确认服务和交付方式。[冷启动丢目标](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/postmortem/423-ios-agent-page-asked-for-at-launch-was-lost.md)和[中继能连却无法推送](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/postmortem/553-self-hosted-relay-says-nothing.md)都值得变成验收用例。

## 3　看板新增一个问题，究竟需要发多少数据

[Alma 的复盘 419](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/postmortem/419-one-changed-chat-was-the-whole-list-again.md)说的是聊天列表。[服务端](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/server-go/internal/threadshttp/listdelta.go#L34-L126)保存最近 16 份列表的逐行哈希，知道客户端基于哪一份，就只发删除位置和需插入的行。补丁超过整份的一半时发全量。[随机测试](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/server-go/internal/threadshttp/listdelta_test.go#L73-L155)把每次合并结果与全量逐字节比较。服务端仍要生成整份列表并计算哈希。

Cala 已有[无变化和运行进度两种优化](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/desktop/src/shared/spaces/useWorkspaceSnapshot.ts#L24-L53)。[现有测试](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/crates/cala-core/src/queries/board.rs#L469-L534)明确规定，新增提问、归档、任务完成会让旧进度键失效。[多机合并](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/crates/cala-core/src/api/federation/board.rs#L40-L117)还有不同的刷新条件。值得测的是这些变化发生的瞬间。

**本次小实验**　用 Cala Core 的临时 SQLite 库，每个 Topic 一项任务，仅一项运行中。新增一条阻塞提问，旧进度查询确实失效。将前后两份 `BoardView::Cards` 交给 Alma 的列表算法，按字段组装差量。三个规模都还原了完整 JSON，逐字节比对一致。

| 未归档 Topic 数 | 完整 JSON | 实验差量 | 完整 gzip | 差量 gzip |
| ---: | ---: | ---: | ---: | ---: |
| 1 | 2,747 B | 2,222 B | 1,031 B | 866 B |
| 20 | 31,054 B | 2,430 B | 2,948 B | 912 B |
| 1,000 | 1,494,041 B | 2,443 B | 100,605 B | 915 B |

**初次实验的备选方案**　[主线复测后暂缓引入列表差量](proposals/workspace-continuity/04-board.md)。如果以后证实结构变化才是瓶颈，只对同一执行机、同一可见范围的完整底稿计算。[底稿过期、数量或位置不符](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/ios-native/AlmaTests/ThreadListDeltaTests.swift#L111-L131)，或差量过大时就取全量。保留服务端原始顺序，别把客户端筛选或排序后的列表当底稿。下一步用[既有压测场景](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/docs/performance-review.md#L3-L24)补测多机、归档、改名、审批抢答和 iOS 重连时的首个可操作帧。

这里只测了 **Core 投影的序列化体积**。没有计入 HTTP、Mesh 包装、实际网络与绘制时间。表中实验差量尚未接入产品，不能据此推算用户会感觉快多少。

## 4　让 Cala Bot 找回正文里的偏好

初次实验只测了中文。[后续中英文对照](proposals/workspace-continuity/05-memory.md)验证了两种语言都会漏掉未被完整键命中的旧记录。

Cala 已经有[项目覆盖空间、空间覆盖全局，同名键去重](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/crates/cala-core/src/api/bot/memory.rs#L137-L159)、[最多 16 项和 4,096 字节预算](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/crates/cala-core/src/api/bot/memory.rs#L183-L205)，也能[回到原对话](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/desktop/src/shared/bot/Preferences.tsx#L101-L111)。主动搜索会查正文，自动带入对话时优先看问题里有没有出现完整键名，再按作用域和新旧排列。

比如早先存的是 `ios.device`，正文写「模拟器验收选 iPhone 16 Pro」。用户问「这次验收选哪个模拟器？」时并不会输入那个键名。Alma 的[纯文本检索](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/server-go/internal/memories/words.go#L66-L182)更重视相邻两个汉字和少见词，单字权重低，[没有向量也能保留和检索文字](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/postmortem/474-five-days-of-chat-and-nothing-remembered.md)。

**本次实验**　同一项目放 20 条英文键、中文值的偏好。每条问两次，共 40 个手写问题。比较目标偏好是否进入前三条，以及是否在最多 16 条的候选中。数字为命中题数，每组满分 20。

| 取法 | 保留原词，前 3 / 前 16 | 换说法，前 3 / 前 16 |
| --- | ---: | ---: |
| Cala 现有自动召回 | 3 / 16 | 3 / 16 |
| 只用 Alma 的文本排序函数 | 20 / 20 | 7 / 7 |
| 先放文本匹配项，再按 Cala 原顺序补齐 | 20 / 20 | 9 / 17 |

**建议先做混合排序。** 先确定作用域和同名键，再保留精确键命中，把正文相关的记录排到前面，最后补入最近的有效偏好。只看字面会漏掉「闪退报告去哪里找线索」和「崩溃反馈优先看邮件」这类换词。再用经授权的真实样本复测，检查误召回、跨项目混入和实际回答，再考虑向量服务。

小样本刻意让中文问题不带英文键名，偏向能匹配正文的方案。这里跑的是检索函数，没测模型回答，也没有比较 Alma 完整记忆系统。保留 Cala 的显式记忆策略。[提取失败却标成读过](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/postmortem/549-memory-failed-where-nobody-looked.md)和[合并失败却归档旧记忆](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/postmortem/508-a-failed-merge-archived-the-memories.md)是扩展自动记忆前应先覆盖的两类失败。

## 5　把已有工作会话带进 Cala

Alma 把未被当前标签页占用的历史会话列到归档入口。它[按本机项目目录查找，排除已有、已归档和刚恢复的会话](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/server-go/internal/herdr/runtime_past.go#L42-L104)，可[先读记录](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/server-go/internal/herdr/archive_routes.go#L209-L237)，决定继续后才[启动恢复](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/server-go/internal/herdr/archive_routes.go#L397-L416)。代价是需要跟踪 [Codex 内部数据库列](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/server-go/internal/herdr/pastsessions.go#L307-L354)等存储格式。

Cala 已有 [cala project sessions](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/docs/agents.md#L67-L75)，从 Cala 任务找到原生会话。对已绑定的线程，恢复时也会[尝试补读外部新增对话](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/crates/cala-core/src/runtime/session.rs#L362-L379)。反方向还有机会。

**先试一条路径**　项目 → 新建话题 → [已有会话](proposals/workspace-continuity/06-sessions.md) → 选一条继续。先挑一种能可靠列举和读取会话的 Agent，只读预览。已关联的直接打开原 Task。未关联的，用户选择后才创建。先核对执行机、账号、工作目录和原生线程，仍在别处运行时只读。找不到原记录时不要悄悄开空会话。

## 6　另外三处值得借鉴的细节

- **给竞赛设一笔总预算。** Alma 会[把指挥和成员费用相加，超额后可暂停并提问](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/server-go/internal/legion/ops.go#L724-L747)。但[测试中已花 2 美元，追加后的预算才从 1 涨到 1.5 美元](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/server-go/internal/legion/legion_test.go#L1098-L1114)。Cala 应从已花金额出发，问用户愿意再花多少。先做提醒，区分[已知费用、估算值和未上报](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/crates/cala-core/src/queries/cards/history.rs#L312-L337)，避免把未知费用当零或承诺精确封顶。
- **Radar 跟到原问题解决。** Alma [同步 Issue 关闭与重开](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/server-go/internal/board/issuesync.go#L405-L439)，也能[在卡片完成后关闭 Issue](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/server-go/internal/board/issuesync.go#L468-L504)。Cala [会聚合同类反馈](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/crates/cala-core/src/radar/analyze.rs#L145-L191)，一个 Topic 可能对应多条来源。先让用户看到哪个原问题又被打开，保留[来源链接](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/crates/cala-core/src/topic/sources.rs#L56-L93)。不要因一个 Agent 结束就批量关闭外部 Issue。
- **把线上故障变成回归样例。** 锁定版本的 [postmortem 目录](https://github.com/yetone/alma/tree/c1492937cba9bf1453f584de954323423a180e1a/postmortem)有 609 份 Markdown，包含改进记录，不等同于 609 次独立事故。[复盘 509](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/postmortem/509-a-swarm-kept-asking-for-an-answer.md)里，一个端答完后另一端仍在等。Cala 有[结构化请求](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/crates/cala-core/src/task/request.rs#L82-L107)和[完成后追问识别](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/crates/cala-core/src/api/bot/reply_review.rs#L130-L138)，适合把「桌面回答、手机从旧通知进入」固定成跨端测试。

**保留 Cala 的架构。** Alma 的 [herdr 客户端和自家 Agent](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/README.md#L1-L21)有不同的会话来源，桌面是 Go + MyGo，服务端仍有 Go 和 Node 两侧。Cala 已有 Core 统一管理 Task、结构化提问和采用。以上改进都可以在现有边界里完成，无需再引入一个 Agent 宿主、重写桌面或新增一套看板。

<details>
<summary>实验方法与边界</summary>

- 临时导出 Cala `572f7f3d`，在隔离数据库中运行。40 个相关 Node 测试、17 个已有 Rust 测试通过，覆盖竞赛、看板、发送、回执、历史、进程回收和 Bot 记忆等逻辑。另加 3 个临时 Rust 用例导出快照和检查召回，未改动仓库业务代码。只做后端和纯函数实验，未启动两款完整应用。临时 Core 单测编译时，未用到的桌面 HTML 嵌入项为空。
- 断线实验用 [workspace-routes](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/desktop/workspace-routes.cjs#L209-L210) 的普通回复和 [remote-operation](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/desktop/remote-operation.cjs#L4-L44)。注入 POST 丢响应、GET 返回 `delivery_unknown`，比较连续调用和清空模块缓存后的键。它验证客户端行为，没有在真机上复现重复执行。
- 看板沿用 [Cala 的提问测试](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/crates/cala-core/src/queries/board.rs#L469-L525)。一个项目，每张卡一个任务，其余已完成，无附件。保留变化的顶层字段，对变化数组分别用 [hashRows 和 listDelta](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/server-go/internal/threadshttp/listdelta.go#L129-L187)，以旧进度键标识底稿，超半长的数组发整段。Go 临时测试仅把底稿标识的 JSON 编码换为标准库，调用 [applyDelta](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/server-go/internal/threadshttp/listdelta_test.go#L29-L71) 后对完整 JSON 逐字节比较。gzip 为 Go 标准库默认级别。重复 10 次使用相同快照。
- 记忆用 [Cala recall](https://github.com/kafkalm/cala/blob/572f7f3dda70c5ada39437326bf7a46df5db422c/crates/cala-core/src/api/bot/memory.rs#L183-L205) 和独立运行的 [Alma rankByWords](https://github.com/yetone/alma/blob/c1492937cba9bf1453f584de954323423a180e1a/server-go/internal/memories/words.go#L27-L182)。条目按下表顺序写入，排序输入从新到旧，所有样本均短于预算。混合组去重后补齐。相同样本重复 10 次，表中前 3 和前 16 结果一致。少数近似并列项的首位有变化，勿用这组数据推断整体准确率。

</details>

<details>
<summary>中文记忆测试集，均为合成示例</summary>

| 键 | 记忆原文 | 保留原词 | 换说法 |
| --- | --- | --- | --- |
| `ios.device` | 真机回归用开发机，模拟器验收选 iPhone 16 Pro。 | 这次验收选哪个模拟器？ | 在虚拟手机上测该用哪一款？ |
| `git.base` | 发布补丁从稳定分支切出。 | 发布补丁从哪里切分支？ | 给线上修 bug 要从哪条线拉代码？ |
| `radar.source` | 崩溃反馈优先看邮件里的附件。 | 崩溃反馈要先看哪里？ | 闪退报告去哪里找线索？ |
| `qa.account` | 沙盒付款请用测试账号。 | 付款时用什么账号？ | 买东西走哪个登录身份？ |
| `design.corners` | 卡片圆角统一十二像素。 | 卡片的圆角是多大？ | 面板四角弧度是多少？ |
| `cache.drop` | 离线缓存优先清理可下载的日志。 | 清理离线缓存先删什么？ | 没空间了，哪些文件能先扔？ |
| `files.path` | 截图放在文档目录下的素材文件夹。 | 截图应该放到哪个文件夹？ | 录屏的时候截的图存哪儿？ |
| `usage.zone` | 用量报表按北京时间统计。 | 用量报表按哪个时区？ | 按哪儿的时间算 token 开销？ |
| `copy.action` | 合入按钮的文案用「采用」。 | 合入按钮应该写什么文案？ | 选中获胜方案的按钮叫什么？ |
| `editor.key` | 编辑器换行使用 Shift 加回车。 | 编辑器怎么换行？ | 写代码时如何另起一行？ |
| `export.format` | 导出表格用逗号分隔。 | 导出表格用什么分隔？ | CSV 里每列之间放什么？ |
| `docs.language` | 面向用户的说明用简体中文。 | 用户说明写哪种语言？ | 帮助文档写英文还是中文？ |
| `input.device` | 语音输入首选内置麦克风。 | 语音输入选哪支麦克风？ | 说话转文字用哪个收音设备？ |
| `theme.default` | 初次启动跟随系统外观。 | 初次启动的外观怎么选？ | 开箱用深色还是浅色？ |
| `notify.scope` | 只在等待审批时发送通知。 | 什么情况下发送通知？ | 哪些事情值得打断我？ |
| `team.size` | 并行任务最多同时运行四个。 | 并行任务最多开几个？ | 同一时间可以跑多少个任务？ |
| `telemetry.range` | 性能数据保留七天。 | 性能数据保留多久？ | 多久会清掉跑分结果？ |
| `search.shortcut` | 全局搜索用快捷键 Command 加 K。 | 全局搜索的快捷键是什么？ | 怎么用键盘在所有项目里查找？ |
| `test.runner` | 单元测试在本地跑。 | 在哪里跑单元测试？ | 跑单测是放 CI 还是自己电脑？ |
| `review.rule` | 审查先检查未提交改动。 | 审查第一步检查什么？ | 做 code review 时应该从哪儿开始？ |

</details>
