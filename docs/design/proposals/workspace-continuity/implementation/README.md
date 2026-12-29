# 六项改动实测

[返回设计总览](../README.md) · [接口](../../../../api.md)

以下截图来自 Electron 和 iPhone 16 Pro 模拟器。两端连接隔离的 Cala Core，使用测试项目和本地 Agent 协议夹具。截图中的模型名、对话和验收依据来自测试环境。

## 竞赛验收

[已确认的动线与流程图](../01-race.md) · [报名入口](discussion-entry.png) · [初次追问](question.png)

| 左聊右看标准 | 深色 · 参赛方可独立滚动 |
| --- | --- |
| <img src="discussion.png" width="440" alt="讨论后确认三个目标"> | <img src="discussion-20.png" width="440" alt="滚到第 20 路时开赛按钮保持可见"> |

| iOS 浅色讨论 | 浅色确认 | 深色讨论 | 深色确认 |
| --- | --- | --- | --- |
| <img src="ios-light-discussion.png" width="206" alt="浅色讨论"> | <img src="ios-light-standards.png" width="206" alt="浅色确认"> | <img src="ios-dark-discussion.png" width="206" alt="深色讨论"> | <img src="ios-dark-standards.png" width="206" alt="深色确认"> |

![B 未导出全部匹配结果，查看验收依据并发回 B](evidence.png)

「发回 B」把未达标或证据不足的标准和依据补到 B 的草稿里，用户确认发送后才继续执行。

[竞赛回归](../../../../../scripts/smoke_acceptance.py)覆盖个人、协作和执行者竞赛。20 路中 10 路通过、10 路失败。续跑后只重验对应候选。指挥没有合格候选时交回用户。[无验收竞赛](../../../../../scripts/smoke_races.py)也已通过。

## 已有会话

| 桌面 · 同一项目的六个来源 | iOS · 已配对的同一执行机 |
| --- | --- |
| <img src="history-sources.png" width="420" alt="桌面已有会话列表"> | <img src="ios-history-sources.png" width="250" alt="iOS 已有会话列表"> |

[五种外部客户端测试](../../../../../scripts/smoke_project_history_native.py)使用隔离账号和本机预设响应。截图中 Codex 使用协议夹具，其余五种由各自客户端实际保存。桌面逐条验证预览、新开确认页、搜索和返回草稿。iPhone 16 Pro 模拟器查看同一份列表，从 DeepSeek Harness 的回复进入新开确认页。

| 新建话题 → 附件旁的历史按钮 | iOS · 20 路中打开一条已关联会话 |
| --- | --- |
| <img src="history-list.png" width="420" alt="搜索当前项目的已有会话"><br><img src="history-read.png" width="420" alt="只在已完成的回复下提供从这里新开"><br><img src="history-create.png" width="420" alt="确认回复和文件版本后新开并发送"> | <img src="ios-history-dark.png" width="280" alt="iOS 同时显示外部只读记录和可打开的会话"> |

- **已关联**　各 Agent 的当前会话直接打开。已归档、已停用和切换前的会话只回看。
- **外部**　[深色预览](dark-history-read.png) · 支持同一执行机和当前账号配置下的 Codex、Claude、OpenCode、Pi、Antigravity、DeepSeek Harness 项目对话。预览不创建话题。「从这里新开」使用预览中的 Git 提交。Codex 使用原生分叉，其他五种携带截至选定回复的可见问答，长对话截取至 48,000 字符。未提交改动仍留在原目录。
- **实测范围**　[接口测试](../../../../../scripts/smoke_project_history.py)验证来源、账号、完成轮次和文件版本。桌面验证返回保留搜索、草稿和附件。[iOS 自动测试](../../../../../ios/UITests/WorkspaceTests.swift)在[浅色](ios-history.png)和深色下从已关联记录进入候选，展开验收详情。未验证真实账号间交接。未开放外部原会话接管、其他应用的独立历史和普通云端聊天。

## 保持电脑唤醒

| 浅色 · ⓘ | 深色 · ⓘ |
| --- | --- |
| <img src="awake-info.png" width="440" alt="浅色下三行提示"> | <img src="awake-dark.png" width="440" alt="深色下三行提示"> |

[macOS 电源请求测试](../../../../../scripts/smoke_awake.py)覆盖远程待机、手机派发、20 个会话、等待审批、恢复和空闲。唤醒开关无法唤起已经睡眠的电脑。合盖和长时间电耗尚待真机验证。

## 自动完成的三项

| 改动 | 结果 |
| --- | --- |
| [消息回执](../02-delivery.md) | 桌面两次发送「继续」和附件，服务端受理后丢弃响应。重新加载并打开会话后各核对一次，共两次写入，保留重新输入的同文草稿。另验证了忙碌拒绝时正文和附件仍在。iOS 真机切网仍待验证。 |
| [看板同步](../04-board.md) | 20 张卡的完整响应从 34,353 B 降到 2,819 B，本机请求中位耗时从 4.71 ms 增到 7.23 ms。0、1 和 1,000 张卡仍按原方式传输。 |
| [记忆排序](../05-memory.md) | 1、20 和 10,000 条可见记忆下测试中英文挑选。调试构建单次 10,000 条约 50 ms，排序时写入连接可用。手动搜索不变。尚未测在线模型回答准确率。 |
