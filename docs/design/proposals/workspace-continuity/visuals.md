# 真实界面与提案对照

[六项总览](README.md)　/　[竞赛动线](01-race.md)　/　[20 组走查](roster.md)

## 1　两种开赛入口

[桌面实拍](implementation/discussion-entry.png)保留「开始竞赛」。参赛名单下的「先讨论验收」进入独立会话，默认隐藏标准。设备和会话的历史底图见下方记录。

## 2　赛前讨论

| Electron 双栏定稿 | iOS 会话与底部面板定稿 |
| --- | --- |
| <img src="drafts/discussion-desktop.png" width="490" alt="桌面左侧讨论，右侧看标准"> | <img src="drafts/discussion-ios.png" width="345" alt="iOS 点开底部验收标准"> |

[桌面实拍](implementation/discussion.png) · [20 路名单](implementation/discussion-20.png) · [iOS 讨论](implementation/ios-light-discussion.png) · [iOS 底部确认](implementation/ios-dark-standards.png)

## 3　看结果

每一路显示进度，展开看各项结论和依据。可把未满足的要求送回原路的输入框。[实拍](implementation/evidence.png) · [决定与重验规则](01-race.md)

## 4　设备设置

| Electron · 当前高级设置 | Electron · 一个开关 |
| --- | --- |
| <img src="current/desktop-light-settings.png" width="430" alt="设备高级设置的原有采集并发"> | <img src="drafts/awake.png" width="430" alt="高级设置新增一行保持电脑唤醒"> |

[保持电脑唤醒](03-awake.md) 只在支持的本机设置中显示。一个开关统一管理执行中和插电远程待机。点标题旁的 [ⓘ 查看生效条件](drafts/awake-info.png)，不会切换开关。原雷达选项整体下移一行，滚动仍可看到全部。图中显示前五项。开关尺寸以[现有样式](https://github.com/kafkalm/cala/blob/4fcf5976b04e239f7515ae672755dc2f9275ddc5/desktop/src/materials.css#L270-L293)的 42 × 24 CSS px 和 18 px 圆点为准，图中开关略大。iOS 沿用执行机偏好。

## 5　从新建话题进入历史

| Electron · [当前弹窗](current/desktop-light-new.png) | iOS · [当前弹窗](current/ios-original-dark.png) | iOS · 搜索为空 |
| --- | --- | --- |
| <img src="drafts/sessions-desktop.png" width="404" alt="桌面项目内搜索已有会话"> | <img src="drafts/sessions-ios.png" width="212" alt="iOS 搜索结果"> | <img src="drafts/sessions-empty.png" width="212" alt="保留搜索词可直接修改"> |

[已有会话](06-sessions.md) 只在原弹窗内部切换。用户按标题找，已经关联的直接打开。原会话进行中先只读，能独立继续时可选「从这里新开」。空结果时保留搜索框和清除动作。加载失败时原位置重试。首屏和加载更多时只取标题、时间等列表字段。图内历史、命令、分支和检查结果用于说明拟新增字段，没有写入运行中的 App。

## 6　其余三项沿用原页面

| 方案 | 用户看得到的区别 |
| --- | --- |
| [发送回执](02-delivery.md) | 复用现有待确认行。确认成功后消失。未知时保留人工核对，输入框和消息样式不改 |
| [看板同步](04-board.md) | 保留原有进度更新和完整刷新，核对焦点和阅读位置 |
| [记忆相关性](05-memory.md) | 中英文提问都可按正文找回旧偏好。手动搜索入口和记忆管理不变 |

## 落地时以组件为准

- **桌面**　[实际色板](https://github.com/kafkalm/cala/blob/a68b32202a7ca374ba8da06ce92c9a885e269d83/desktop/src/desktop/palette.css)、[工作区字号](https://github.com/kafkalm/cala/blob/a68b32202a7ca374ba8da06ce92c9a885e269d83/desktop/src/materials.css)、[报名控件](https://github.com/kafkalm/cala/blob/a68b32202a7ca374ba8da06ce92c9a885e269d83/desktop/src/shared/topics/race.css)。实拍弹窗宽 540 CSS px。浅色标题与正文沿用界面原字重，`#465987` 用于该页选中态，提交面沿用原浅灰 `#E9E9ED`。深色沿用该页石墨色背景和现有淡靛色提交控件。继续复用 `SubmitButton` 与现有主题覆盖，避免把某个强调色当通用按钮底色。
- **iOS**　[移动端色板](https://github.com/kafkalm/cala/blob/a68b32202a7ca374ba8da06ce92c9a885e269d83/docs/design/mobile-palette.md) 和 [实际 iOS 入口](https://github.com/kafkalm/cala/blob/a68b32202a7ca374ba8da06ce92c9a885e269d83/desktop/src/ios/spaces/Workspace.tsx)。402 × 874 pt 下弹窗两侧各 16 pt。开关用系统绿，执行用系统蓝，审批暖橙，拒绝红。调整字级时加高行、保留右端操作，触控区域至少 44 pt。减弱动态效果下持有状态仍有文字和形状提示。
- **共同交互**　按现有 4 px 间距级差、2 px 微调。标题、行内容和图标垂直对齐。Tab、方向键及回车沿用当前选择器，Escape 先关当前层。打开和返回保留来源。沿用弹窗已有 280 ms 高度过渡，允许反向中断。减少动态效果时即时切换。切换主题、连点、失败重试、键盘弹出和大字号需在实际尺寸检查。
- **图稿边界**　`current/` 为原始截图，`implementation/` 为实现后的 Electron 和 iOS 模拟器截图，`drafts/` 为基于当次截图编辑的 imagegen 概念稿。对照时看新增区域和交互。重绘会改变字号、外缘比例、图标细节或遮罩浓度，尤其是深色 iOS 的上下留白。实现时不得按图片拉伸原组件。操作按钮、颜色、间距以运行版本为准。

## 核对记录

| 已核对 | 证据 |
| --- | --- |
| 赛前讨论 | 在 main `5eacee2a` 上验证新版，见[实现实拍](implementation/README.md) |
| 设备设置 | 按 [main · 4fcf5976](https://github.com/kafkalm/cala/tree/4fcf5976b04e239f7515ae672755dc2f9275ddc5) 重新构建，打开 Electron 设置 → 设备 → 高级，截取实际面板，再用 imagegen 加入单个唤醒开关。核对原有报名、会话和色板来源。复测范围见[总览](README.md) |
| 前次版本 | 2026-12-26 读取 [当时的 main](https://github.com/kafkalm/cala/tree/a68b32202a7ca374ba8da06ce92c9a885e269d83)，在临时目录构建 Core、桌面和 iOS 资源。核对 [SOP](https://github.com/kafkalm/cala/blob/a68b32202a7ca374ba8da06ce92c9a885e269d83/docs/design/frontend-sop.md)、[现有交互](https://github.com/kafkalm/cala/blob/a68b32202a7ca374ba8da06ce92c9a885e269d83/docs/design/approved-implementation.md)、[API](https://github.com/kafkalm/cala/blob/a68b32202a7ca374ba8da06ce92c9a885e269d83/docs/api.md) |
| 前次 Electron | 原版入口，展开 1440 × 900 窗口，进入独立与协作竞赛，切换浅深色，打开设备的高级设置。未发送任务 |
| 前次 iOS | iPhone 16 Pro 模拟器，iOS 18.3。临时 XCUITest 驱动现有 App 完成配对、项目、新建话题、执行方式及竞赛截图。处理首次点击未展开、重开已恢复草稿后，浅色与深色各一次走通 |
| 前次逻辑 | 在当时源码副本执行 `race-board`、`race-draft`、`remote-operation`、`send-turn`、`workspace-board`、`workspace-snapshot` 共 44 个测试，通过 44 个。另用现有函数验证 20／27 项容量和 AA 编号 |
| 本轮资料检查 | 复核主线代码路径和行号、文档链接、21 张图的引用，以及 20 组指挥与执行组合和汇总计数 |
| 保持电脑唤醒 | 已接入产品并登记。查看[交互实拍与系统验收](03-awake.md) |
| 暂未验证 | 实际模型调用、真实网络、已有会话的真实账号交接、MacBook 电源切换和 iOS 真机 |
