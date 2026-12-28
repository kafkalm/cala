# Cala 的六项改进

**本分支已实现 · 2026-12-27**　[实测截图与范围](implementation/README.md)　·　[桌面与 iOS 原图对照](visuals.md)　·　[20 组竞赛](roster.md)　·　[Alma 调研和实验](../../alma-research.md)

## 保持电脑唤醒

**macOS 已实现，一个开关，默认开启。** 执行任务时保持唤醒。任务结束后，只有开了外网访问且插电才继续保持唤醒。其他时候交给系统。屏幕照常熄灭，已经睡着的电脑无法靠这项设置叫醒。

<img src="implementation/awake-light.png" width="525" alt="高级设置里只有一个「保持电脑唤醒」开关">

[ⓘ 提示效果](implementation/awake-info.png)　·　[生效条件与验证](03-awake.md)　·　[本轮实拍的设备设置](current/desktop-light-settings.png)

## 六项复核后的取舍

| 方案 | 从主线核对到的事实 | 当前实现 |
| --- | --- | --- |
| [01 竞赛验收](01-race.md) | 个人赛可以没有指挥。整场采用有现成条件 | 默认直接开赛。可选与独立 Agent 讨论标准，确认后开赛，逐路查看依据 |
| [02 消息回执](02-delivery.md) | 会话已自动刷新，Core 已有按次回执，同文可能重复 | 重连核对，未知不重发。普通消息的最终回执[保留 7 天](07-retention.md) |
| [03 保持电脑唤醒](03-awake.md) | Core 独立于桌面 App 运行 | 一个开关。执行任务时，或已开启外网访问且插电时保持唤醒 |
| [04 看板同步](04-board.md) | 1,000 张已完成卡外加一张运行卡，本机进度响应只有 673 B | 沿用原协议。完整卡片快照从 16 KiB 起协商 gzip |
| [05 记忆相关性](05-memory.md) | 手动能搜正文。Bot 自动选择时，中英文都可能漏掉旧偏好 | 只调自动排序，沿用原作用域和预算 |
| [06 已有会话](06-sessions.md) | 现有索引只认识在 Cala 打开过的会话。外部恢复能力各异 | 已关联的会话直接打开或回看。六个 Agent 的本机项目会话可在同一入口预览、从已完成回复新开 |

六项均无需新增外部服务。下方保留设计图，当前界面见[桌面与 iOS 实测](implementation/README.md)。

## 竞赛怎么用

选好参赛方可以直接「开始竞赛」。也可点「先讨论验收」，和独立的 Agent 商定标准，再点「确认并开赛」。[完整动线](01-race.md) · [查看验收依据](implementation/evidence.png)

| 桌面 · 边聊边看标准 | iOS · 点开底部标准 |
| --- | --- |
| <img src="implementation/discussion.png" width="630" alt="桌面赛前讨论"> | <img src="implementation/ios-light-standards.png" width="185" alt="iOS 底部确认面板"> |

## 实现前的主线复核

本轮在隔离目录按 [GitHub main · 4fcf5976](https://github.com/kafkalm/cala/tree/4fcf5976b04e239f7515ae672755dc2f9275ddc5) 核对和运行。保持电脑唤醒以该版本为基线实现。新设备设置底图来自本轮 Electron，竞赛与会话底图保留前次 [a68b3220](https://github.com/kafkalm/cala/tree/a68b32202a7ca374ba8da06ce92c9a885e269d83) 的桌面及 iOS 实拍，相关控件已对照新主线。[图稿与实测范围](visuals.md)分开记录。

| 验证对象 | 已做 |
| --- | --- |
| 现有功能 | 构建 Core、桌面及 iOS 前端资源。前端相关测试 108 项、Core 定向测试 18 项通过。[竞赛](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/scripts/smoke_races.py)和[双机](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/scripts/smoke_peers.py)冒烟测试通过 |
| 真实 Core 的隔离请求 | 同文插话和回复、不读响应、同键重放、重启查回执。1、20、1,000 张卡的空闲、进度及完成快照 |
| 独立实验 | macOS 实际电源请求和模拟任务计数，现有压缩库体积对照，中英文合成问题各 40 道 |
| 仍待验证 | 主线复核使用协议测试程序和隔离样本。未验证真实模型判断、iOS 真机切网、MacBook 长时间耗电与合盖、跨应用真实账号交接 |

[保持电脑唤醒](03-awake.md) 已接入 Core 和设备设置，实测记录见该页。没有修改系统电源设置。
