# 02 · Cala Bot 工作区与双聊

2026-12-17 · 设计评审稿，未接入客户端。图中的项目、对话与运行记录是设计示例。

[12 秒看双聊](handoff.mp4)　[10 秒看语音唤起](voice.mp4)　[15 秒看交付物和定时任务](browse.mp4)　[交互细节与实现边界](interactions.md)

## 「在 Tide 新建验证码重发，打开会话」

**Topic 在中间打开，Cala Bot 收至右侧。** 项目栏保留，两边都能继续聊。日常从顶栏点海鹦，仍然默认打开完整的管家工作区。

![左侧保留项目，中间给 Codex 调整方案，右侧请 Cala Bot 更新简报](together.png)

[高清图](together@2x.png)　[深色](together-dark.png)　[把焦点移到管家](focus-bot.png)　[会话工作中](opening.png)

| 你要做的事 | 窗口怎么变 |
| --- | --- |
| 只让管家创建 Topic | 留在原处，回执上可以[打开会话](created.png)。 |
| 创建并打开会话 | 找到入口 Task 后自动并排。不用先手动收起管家。 |
| 和管家继续聊 | 点右侧输入框。中间的回复、草稿和阅读位置保留。 |
| 正在读 Topic，想问管家 | 点海鹦进完整工作区。点「收至侧栏」与刚才的 Topic 并排。 |
| 会话没能打开 | [保留创建结果](open-failed.png)，只重试打开。 |

## 同一状态，同一个发送按钮

输入框下沿对齐，收件人常驻。焦点由边框和光标表示。切换宽度只改变可书写的空间。下图从上到下分别为空输入、可发送和发送中。

![704 像素展开输入区与 421 像素侧栏输入区，发送控件逐行对齐](send.png)

[深色对照](send-dark.png)　[展开时的草稿](wide-draft.png)　[收起后的同一份草稿](side-draft.png)

## 点海鹦，回到同一条对话

保留原顶栏与项目导航。右侧默认展示[概览](../implementation/overview.png)，再次点击即可收起。动态、最近三份交付物和定时任务垂直排列。只有一条对话，不需要会话列表或新建入口。

![Cala Bot 的一条时间线、原位审批入口和右侧动态](workspace.png)

[高清图](workspace@2x.png)　[深色](workspace-dark.png)　[只看对话](chat.png)　[首次打开](../implementation/first.png)　[收到看板右侧](side.png)　[侧栏查看交付物](side-files.png)

| 想找什么 | 最短路径 |
| --- | --- |
| 历史交付物 | [交付物](files.png) → [预览文件](preview.png) → [查看原消息](origin.png)。最近三份从「概览」一键预览。 |
| 明早的简报 | [定时任务](schedules.png) → [运行记录](runs.png) → [修改时间](edit-schedule.png)。在列表即可暂停或恢复。 |
| 上次为什么这样选 | 点「查看依据」回到[昨天的原话](decision.png)。也能[搜索消息、决策和跟进](search.png)。 |

## 说完再打开管家

点海鹦或按 ⇧⌘K 默认打开文字输入，⌘K 继续用于 Go To。开启「快捷键唤起时听写」后，⇧⌘K 才会启动听写。收到麦克风输入时，窗口边缘和海鹦同时亮起。说完后回到同一条对话。

![深色看板保留，光沿窗口内缘流动，海鹦入口显示声量与取消](listening.png)

普通会话和 Cala Bot 都可以用 ⌥D 听写到草稿。自动模式下，轻按一次开始、再按结束；按住至少 300 毫秒则松开结束。可以在「语音输入」中固定为「按住说话」或「按键切换」。

[语音动效](voice.mp4)　[浅色](listening-light.png)　[转写、处理中、权限与重试](voice-states.png)

## 手机一次看一边

从 Topic 点海鹦回到管家，点回执回到同一个 Topic。两边保有独立草稿。文件和定时任务按整页打开。

![手机上的 Topic、管家回执和日常对话](mobile.png)

[手机深色动态、交付物与定时任务](mobile-dark.png)　[设计参考与状态说明](interactions.md)　[概念图和提示词](concepts/prompts.md)　[返回入口设计](../01-entry/README.md)
