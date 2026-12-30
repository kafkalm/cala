# Cala iOS 原生重写 · 开发交接

**已选方向 B，采用 Swift 6、SwiftUI 和 UIKit。** 沿用 Setup 哑光底色、青绿点缀和简体中文，支持浅深色。先打开 [全部 23 张设计稿](gallery.html)，以下几张决定首版布局。

| 入口 | 开发依据 |
| --- | --- |
| [23 · 工作台与项目抽屉](23-project-first-space-secondary.png) | 顶栏只放项目。点标题打开抽屉，首行切 Space，下面搜索和切项目。单项目下省略卡片内重复的项目名。 |
| [15 · 看板](15-ios-desktop-dna-iphone-duo.png) · [14 · 卡片](14-ios-desktop-dna-cards-full.png) | 保留桌面端三种状态色和独立卡片。每张卡片只留一个 `···`，与长按共用菜单。 |
| [16 · 手势](16-mobile-gestures-and-interactions.png) · [17 · 会话与审批](17-session-and-activity-unified.png) | 左缘返回。卡片左滑追加或归档，右滑管理已读与置顶。审批要明确点选。 |
| [21 · Duo](21-duo-continuity-right-rail.png) · [22 · 手机动线](22-iphone-core-flows-map.png) | Duo 开合时操作栏保持同侧，默认在右。展开看板用三列，连续审批用列表和会话双栏。 |

## 从哪里接着做

- **已有** [看板数据模型](../../../../ios/Cala/BoardModel.swift)，包括快照、增量进度、项目与话题分组、待办会话定位和执行机路由。已用隔离 Core 的真实快照核对审批和提问，并通过 Swift 6 模拟器 SDK 类型检查。
- **尚未接入界面**。当前启动仍是 [App.swift](../../../../ios/Cala/App.swift) 加载原有 WKWebView，工程仍使用 Swift 5 语言模式。原生视图、网络刷新、草稿与缓存迁移、模拟器交互验收均待做。
- **第一步** 按 [iOS 构建与隔离验收](../../../../ios/README.md) 在专用模拟器上跑通现有配对。保留 [MobileHost](../../../../ios/Cala/MobileHost.swift) 和 Rust Mesh，通过 `/v1/workspace/v2` 取得执行机，再按[现有多机逻辑](../../../../desktop/src/api/mesh.ts)取项目快照。先贯通「切项目 → 打开待办卡 → 处理审批 → 返回原位」。
- **验收边界** 本机没有安装模拟器运行时。需要在有相应运行时的电脑上验证普通 iPhone、Duo 开合和半折。已有[验收记录](../../../../ios/ACCEPTANCE.md)对应旧界面。

## 参考

- [原生技术栈与迁移边界](native-stack.md)
- [卡片规范](desktop-dna-cards.md) · [手势与页面](mobile-interactions-and-pages.md)
- [早期卡片探索](card-system.md)及下文保留设计过程。发生冲突时，以以上定稿为准。04 补充 Bot 与新建，08 补充半折，18–20 补充竞赛、Radar、统计与设置。

---

## 一、共同视觉基因（承接现有 iOS Setup，去 Liquid Glass）

| 维度 | 浅色基准 | 深色基准 | 设计原则 |
| --- | --- | --- | --- |
| 纸面画布 | `#FBFBFA` / `#F2F2EF` | `#24262B` / `#1B1D21` / `#17181B` | 哑光纸面与柔和石墨灰，拒绝刺眼纯黑与大面积毛玻璃 |
| 主文字 / 主操作 | `#2B2D30`（炭墨） | `#F6F6F7`（暖白） | 沿用 Setup「连接电脑 →」实心炭墨主按钮气质，高对比、零炫光 |
| 次要 / 弱化文字 | `#64666C` / `#90939A` | `#A4A8B2` / `#787D87` | 正文对比度 ≥ 4.5:1，元数据采用等宽数字（tabular-nums） |
| 品牌青绿 | `#167C68` | `#65D6BD` | 源自 Setup 聚焦框与潮线，用于活跃运行、连接状态、焦点与 Diff 新增 |
| 待处理暖琥珀 | `#A85A08`（底 `#FCF6EB`） | `#E9AA4C`（底 `10%` 混色） | 仅用于阻塞决策（审批 / 提问 / 竞赛待采用），确保第一眼锁定 |
| 拒绝 / 异常红 | `#C63F3B` | `#EB7671` | 低饱和珊瑚红，用于拒绝、失败与 Diff 删除 |
| 材质与层级 | `0.5pt–1px` 极细线 / 哑光实色差 | 同左 | **零 `backdrop-filter`、零悬浮玻璃胶囊、零重阴影** |
| 品牌标识 | 手写体 `Cala` 字标 + 岛屿徽标 + 海鹦 | 同左 | 标题与正文使用系统 SF Pro / 苹方，命令、Diff 与耗时使用 SF Mono |

---

## 二、三种极简方向横向对比（普通 iPhone 核心链路）

| 对比维度 | 方向 A · 纸墨无框（Editorial Ink） | 方向 B · 折纸层叠（Matte Origami） | 方向 C · 静谧潮汐（Swiss Monochrome） |
| --- | --- | --- | --- |
| **视觉稿** | [01-direction-a-editorial-ink.png](01-direction-a-editorial-ink.png) | [02-direction-b-matte-origami.png](02-direction-b-matte-origami.png) | [03-direction-c-swiss-monochrome.png](03-direction-c-swiss-monochrome.png) |
| **空间语言** | 纯平纸面 + `0.5pt` 极细分割线，彻底取消灰底白卡嵌套 | 极浅哑光底 + 纯白实色纸卡 + `1px` 锐利描边（呼应 Setup 三叠纸卡与折纸海鹦） | 瑞士高密度网格，黑白灰骨架 + Cala 青绿单色脉搏 |
| **底部导航** | 实底原生 4 Tab：`需要你` / `看板` / `项目` / `Bot`（搜索与 `+` 在顶栏） | 简化 3+1 实底导航：`动态` / `工作台` / `Bot` + 右侧实心炭墨圆形 `+` | 超薄 `46pt` 贴底文字条：`待办` / `看板` / `项目` + 右侧搜索与 `Bot` 胶囊 |
| **项目与看板** | 保持清晰独立入口，阶段用纯平下划线切换 | **合并为「工作台」**：顶部横向项目快切芯片 + 阶段分段，消除来回跳 tab | 紧凑结构化 Topic 块，单屏一眼扫清 6–8 条任务与状态 |
| **会话与审批** | 纸面直排对话 + 独立浅暖琥珀审批块 + 极细线底栏输入框 | 深炭墨用户气泡 + 哑光白回复卡 + 独立审批纸卡 | **一体化决策底座**：审批与输入融为贴底哑光面板，拇指零长距离移动 |
| **最适合诉求** | 与现有 Setup 气质最浑然一体，极致安静耐看 | 空间分区清晰、想借重构顺手精简导航层级 | 多 Agent 重度并行，最看重纵向空间密度与单手审批速度 |

### 方向 A · 纸墨无框（Editorial Ink）
![方向 A 纸墨无框](01-direction-a-editorial-ink.png)

### 方向 B · 折纸层叠（Matte Origami）
![方向 B 折纸层叠](02-direction-b-matte-origami.png)

### 方向 C · 静谧潮汐（Swiss Monochrome）
![方向 C 静谧潮汐](03-direction-c-swiss-monochrome.png)

---

## 三、核心高频延伸：Cala Bot · 新建话题 · 全局快速前往

延续 Setup 的哑光纸墨与实心炭墨主按钮（`开始任务 →` 与 `连接电脑 →` 一脉相承），Cala Bot 概览抽屉、新建话题（含普通 / 竞赛切换）与全局搜索全部采用实底哑光面板，无玻璃模糊与杂乱阴影。

![Cala Bot、新建话题与全局搜索](04-cala-bot-and-create.png)

---

## 四、iPhone Duo 全形态原生适配（外屏 / 展开内屏 / 半折模式）

针对旧版 iPhone Duo 存在的「外屏玻璃浮囊局促、展开内屏卡片被机械拉宽且底部大面积空旷、半折模式体验生硬」问题，按 iOS 27 原生硬件姿态重新设计：

### 1. 合拢外屏（Outer Cover Screen）
严格遵循 iOS 27 `traitCollection.verticalBarEdge` 与 `reservedRegions(kind: .occlusion)` 的右侧状态条（时间 + 信号弧），取消旧版悬浮毛玻璃药丸，改为**贴边纯平哑光纵栏**（`0.5pt` 细线或实底分隔），为窄幅主内容区腾出稳定呼吸感。

![iPhone Duo 合拢外屏三方向对照](05-duo-outer-comparison.png)

### 2. 展开内屏 · 浅色（Master-Detail 双栏 & 三列看板工作台）
把展开后的宽屏画布（约 `951×600pt`）当作原生掌上工作台而非放大版手机：
- **方向 A 方案（双栏 Master-Detail）**：左侧 `36%` 持续呈现「需要你 / 工作中」列表，右侧 `64%` 即点即看实时会话并直接完成审批，连续处理多个待办零页面跳转。
- **方向 B 方案（三列完整看板）**：实底图标轨（位置按图 21） + 顶部项目快切条 + 比例饱满的「需要你 / 工作中 / 已完成」三列看板。

![iPhone Duo 展开内屏浅色方案](06-duo-expanded-light.png)

### 3. 展开内屏 · 深色（会话 + Diff 并排审阅 & Cala Bot 宽屏双栏）
- **会话 + 文件/Diff 分屏**：左半屏会话与底部决策底座，右半屏完整 Swift/Rust 差异审阅与「批注并发回会话」，无需反复全屏切进切出。
- **Cala Bot 宽屏双栏**：左半屏持续对话，右半屏常驻「概览（动态 / 交付物 / 定时任务）」，不再需要反复拉起底部抽屉。

![iPhone Duo 展开内屏深色双场景](07-duo-expanded-dark.png)

### 4. 半折笔记本模式（Tabletop Pose · 115° 横向折痕）
基于 `UIHingeInteraction` 与 `reservedRegions(kind: .division)` 实现严格零跨折痕分区：
- **审批决策态（浅色）**：上半屏纯纸面专注阅读会话与改动摘要，下半屏独立呈现大触控区（`46pt`）审批操控台与单行输入框。
- **键盘输入态（深色）**：弹起系统键盘时，输入框自动停靠在折痕正上方保持发送键可见可点，下半屏完整承接原生键盘，开合或旋转均保留草稿与阅读位置。

![iPhone Duo 半折笔记本模式](08-duo-tabletop-mode.png)
