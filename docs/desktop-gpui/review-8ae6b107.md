# GPUI 日用前评审与修复

从 [8ae6b107](https://github.com/kafkalm/cala/commit/8ae6b107c3dca131870bed36b09e583f56c7906a) 开始评审，覆盖独立桌面工作区、Core 对应接口、桌面验收脚本与 macOS 打包。按真实使用路径抽查实现，重点是切换、退出和外部状态发生变化时用户的操作是否仍然有效。[开发规范](../../crates/cala-desktop/README.md#开发规范)是后续变更的入口。

## 日用行为

| 场景 | 原因和本轮处理 | 回归依据 |
| --- | --- | --- |
| 草稿被覆盖 | 同一目录的两个进程各自保存整份偏好，后退出的旧实例会清空新草稿。现在按数据目录持有进程锁，macOS 重开窗口时仍由原进程负责 | [drafts/storage](../../scripts/desktop/drafts-test.cjs) 会实际启动第二个进程并核对第一次输入 |
| 偏好升级 | 一个旧字段解码失败会把整份偏好重置。先备份原件，再按顶层字段恢复。破损字段若无法解析仍需从备份找回 | [存储单测](../../crates/cala-desktop/src/preferences.rs)用三位遥测开关和现有草稿、未确认消息、队列组合验证 |
| 侧聊积累 | 草稿计时到期时会序列化所有会话的侧聊。现在历史按会话读取和写入，第一次迁移写完才替换原文件 | [side](../../scripts/desktop/side-test.cjs)验证旧格式、重开和截断请求。存储单测覆盖写入中断 |
| 创建与分叉 | 从项目 A 开始的草稿可能由 B 执行。恢复时若 B 或分叉来源不可用，保留目标、附件及回执，禁用提交。普通创建先保存编号，写盘失败时不提交 | [creation/destination 和 creation/storage](../../scripts/desktop/creation-test.cjs)、[分叉与回执](../../crates/cala-desktop/src/forms/creation/submission.rs) |
| 转发 | 列表刷新后旧目标消失，原代码会选中首行。改为保留附言并等待重选。编辑后的内容与上次发送的回执脱钩 | [forward/vanished](../../scripts/desktop/forward-test.cjs)在弹窗中归档目标，核对没误发和重选后只发一次 |
| 提醒与排队 | “稍后回复”只影响展示，投递按 Core 的任务状态判断。预加载瞬断由下一次成功查询恢复，明确暂停的队头仍需处理。回执未知时只查原编号 | [forward/reminder](../../scripts/desktop/forward-test.cjs)、[remote/restore](../../scripts/desktop/remote-test.cjs)核对实际事件、顺序和次数 |
| 终端 | 同话题换会话时销毁视图导致终端关闭。只保留终端标签和布局，关标签、删除会话或返回看板时释放 | [rail/terminal](../../scripts/desktop/rail-test.cjs)核对原 shell 的进程号、命令完成标记和最终退出 |
| 长回答 | 末页全是消息增量时缺少开始事件。现在先显示已收到的部分，补页或收到完整回答后按同一消息合并 | [历史单测](../../crates/cala-desktop/src/transcript.rs)从连续 100 个增量开始，分别检查完成前后和补页 |
| 设备与连接 | 工具快捷键曾绕过远端设置的离页清理。现在菜单、会话和工具共用离页处理。飞书与 Lark 读取同一连接目录时采用最近的选择 | [remote/receipt 和 remote/retry](../../scripts/desktop/remote-test.cjs)、[连接目录单测](../../crates/cala-desktop/src/settings/connections/routes.rs) |
| Bot 与计划 | 同一设备的不同项目可以有相同正文。普通发送匹配草稿上下文，显式重试沿用原目标。关计划弹窗恢复停靠的文件预览 | [Bot 发送](../../crates/cala-desktop/src/bot/sending.rs)、[计划范围](../../crates/cala-desktop/src/schedules.rs)中的状态单测 |
| 历史复制与立即运行 | Core 缓存正式拒绝结果，照用旧编号会一直失败。两处复用同一回执判断，区分明确拒绝和响应丢失 | [RetryKey 单测](../../crates/cala-desktop/src/api/receipts.rs)还覆盖更改内容和迟到回执 |

## 架构与代码组织

基线的 `crates/cala-desktop/src` 下有 182 个 Rust 文件、104,879 行，含内嵌测试和空行。134 个文件实现了 `impl Cala`，175 个文件包含 `use super::*;`，29 个超过千行。最容易出错的部分是多个入口各自决定同一操作的目标、结束时机和清理方式。

| 边界 | 本轮决策 |
| --- | --- |
| 窗口与功能 | [窗口](../../crates/cala-desktop/src/lib.rs)负责 GPUI 编排。跨页面的资源以最小状态保留。页面切换收进 [change_page](../../crates/cala-desktop/src/shell.rs)，Bot 发信从主模块移入 [sending](../../crates/cala-desktop/src/bot/sending.rs) |
| 可复用逻辑 | [Queries](../../crates/cala-desktop/src/workspace/queries.rs)负责淘汰旧查询。[回执](../../crates/cala-desktop/src/api/receipts.rs)负责重试判定。会话队列和创建流程分别保留顺序、附件与二次启动所需的规则 |
| 包与构建 | 保留 GPUI 独立 Cargo 工作区、锁文件与渲染补丁，避免 Core 单独构建时引入图形依赖。共享资源沿用 `desktop/`。macOS 包从 Cargo 清单取版本并生成构建号 |
| 持续验证 | [桌面 CI](../../.github/workflows/gpui.yml)运行完整 Rust 库测试，遍历桌面测试脚本做语法检查。Core API 和查询层变化也触发检查。真实窗口和隔离 Core 由[本机脚本](../../scripts/desktop/README.md#日常开发)验证 |

## 本轮验证

| macOS arm64 | 结果 |
| --- | --- |
| 库与脚本 | Rust 305 项通过，2 项依赖本地模型或音频的语音测试按配置跳过。Clippy 开启 `-D warnings` 通过。Node 21 项通过 |
| 窗口交互 | 独立数据目录和真实 Core，31 个不同场景通过。按场景最后一次结果计数，包含修正分叉输入定位后的复测。锁屏时由采集进程模拟显示器唤醒与会话解锁 |
| 本地开发包 | 从 `cefc936f` 打出的 0.1.0（435）解压后通过签名校验和三次启动。空目录启动自带 Core，CLI 返回与 API 一致，重开客户端复用原 Core。浏览器使用包内脚本完成本地页面输入、点击和截图 |

本轮未在 Linux 桌面复测，也未测真实前台帧率和长时间连续运行。以往版本的性能数据见[历史报告](performance.md)。

## 使用边界

旧 GPUI 不遵守新锁，升级前要完全退出。备份整个数据目录，尤其是 `desktop.json` 和 `desktop-side/`。旧 Electron 的本地草稿和布局不会自动导入。正在运行的 Core 会被复用，请先按[升级说明](../testing-and-release.md#升级和回退)核对版本。跨版本能力协商、在线升级和商业签名仍不在当前开发包内。
