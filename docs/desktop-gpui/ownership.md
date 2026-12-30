# 客户端与 Core 的数据归属

2026-12-30 · 评审范围为 GPUI、iOS 和执行机 Core。

**判断方法**　用户换设备打开同一条会话，哪些内容应该还在？已经完成的工作和可从其他设备操作的状态由 Core 管理。仅影响这台设备的输入、视图与可重建缓存留在本地。

| 数据 | 当前归属 | 换设备后的行为 |
| --- | --- | --- |
| 主会话、审批、任务、用量 | Core | 读取执行机上的记录和最新状态 |
| 已完成的侧聊问答 | 执行机 Core | 打开同一会话的侧聊即可读取，后续提问沿用这份上下文 |
| 未发送的文字、侧聊草稿、窗口布局、打开的标签 | 本机 | 不会在其他设备上自动填入或发送 |
| 离线事件和工作区快照 | 本机缓存 | 可从对应的 Core 重建，配对间隔离 |
| 等待主会话空闲的排队消息 | 发起端 | 客户端退出后暂停，其他设备无法查看或撤回本地待发项 |
| 项目分组和折叠状态 | GPUI 偏好 | 另一台桌面不会同步，iOS 目前没有分组管理入口 |

## 侧聊

[存储与上下文](../../crates/cala-core/src/task/side.rs)按任务保存问答。Core 在返回成功前写入结果，重试同一请求只保留一条问答。侧聊可读取主会话摘要，主会话记录和标题不受影响。取消、失败不写入历史。会话移入回收站后历史不可见，恢复时一起恢复，彻底删除时一并清理。详见[接口和兼容协议](../api.md#session-side-chat)。

先更新并重启任务所在的 Core。第一次打开相应侧聊时，[GPUI](../../crates/cala-desktop/src/side/request.rs) 和 [iOS](../../desktop/src/shared/session/sideConversation.ts) 分批导入各自设备上的旧问答。按原位置和内容去重，读回确认后才清理旧副本。重开可重试中断的导入。旧客户端无法显示 Core 新存的问答。不会读取已退役的 Electron 或浏览器配置。详见[升级和回退](../testing-and-release.md#升级和回退)。

## 另两项评审结论

- **排队消息优先级更高。** [GPUI](../../crates/cala-desktop/src/delivery.rs) 和 [iOS](../../desktop/src/shared/session/SessionMessaging.tsx) 都保留待发队列。按[现有约定](../design/proposals/mobile-session-cache/README.md)继续由发起端投递。交给执行机后，关闭客户端仍可能发送。若改动，需要同时提供跨端查看、撤回和失败恢复，按操作 ID 确认投递，避免新旧队列重复发送。
- **项目分组目前服务于桌面导航。** [分组操作](../../crates/cala-desktop/src/navigation.rs)写入[本地偏好](../../crates/cala-desktop/src/preferences.rs)。若需要跨端一致，分组定义和项目归属应随 Space 保存，展开与折叠继续留在本机。[手机端功能表](../mobile-features.md)列出了当前范围。

## 开发与验收

新增持久化字段时先说明作用域、写入方和清理时机。共享记录走同一套 Core 接口，与本机 UI 偏好分开。覆盖远端路由、重复提交、断线重试、重启及删除恢复。变更客户端存储时用旧数据验证导入中断和再次打开，服务端确认前保留原件。

侧聊回归入口为 `scripts/smoke.py`、`scripts/smoke_peers.py`、`bash scripts/desktop/dev.sh ui side` 和 `node scripts/smoke_side_ui.cjs`。最后一项使用两个独立的 iOS 包内页面测试上下文，原生配对另用 [iOS 模拟器](../../ios/README.md#隔离验收)验证。
