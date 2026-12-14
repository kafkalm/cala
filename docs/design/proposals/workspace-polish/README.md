# 看板、创建与会话

[6 秒并排实录](compare.mp4) · 左侧是 2ec4853，右侧是当前版本。两个 390 × 664 的浏览器窗口连接同一份 Core，依次切换阶段、折叠卡片、打开会话和返回。

[已确认的单任务卡设计](single-topic.png) · [原有 Race 规格](../topic-arena/race-compact.md) · [Race 操作录像](../topic-arena/race-live.mp4)

## 一张卡，两个入口

只在 Topic 有一个同名 Task 时共用标题。点标题折叠，拖选可复制。点状态行打开会话，点待处理行直达请求。不同名、[两个同名 Task](two-tasks.png) 和竞赛都保留独立入口。

| 实际尺寸 | 原版 2ec4853 | 当前 |
| --- | --- | --- |
| 桌面浅色 | ![359 × 139](desktop-before.png) | ![359 × 123](desktop-after.png) |
| 手机深色 | ![340 × 197](phone-before.png) | ![340 × 168](phone-after.png) |

## 实际操作

- [折叠、发送和返回](session.mp4) · 标题留在原位，后面的卡片跟随开合。关闭时键盘直接跳过子项。提交后立即读取会话和请求，保留期间新输入的草稿。返回时按 Task 找回入口，即使 Core 已把它移到另一列。
- [切换阶段](stages.mp4) · 选中底色跟随点击，计数沿用 Race 的滚动数字。后台更新只提示对应阶段。减少动态效果时直接显示结果。
- 1,200 个 Topic 和 800 个 Task 下，从列表中段进入会话再返回，原卡片偏移 0 px。320 px 法语 [调整前](counts-before.png) → [调整后](counts-after.png)。Chrome 和 WebKit 各测 42 组，计数两侧至少留 7 px，按钮高度至少 44 px。
- [切换项目与搜索](switch.mp4) · 在会话按 ⌘K 或 Ctrl+K 跳到新对象，焦点跟到新位置。搜索结果可用方向键首尾循环，列表刷新时保留当前对象。
- [新建与选择模型](create.mp4) · 切换模式时草稿留下，表单随内容伸缩。[原选择器](picker-before.png) → [当前选择器](picker-after.png)。打开即能看到已选项，权限选择区固定。[20 组指挥与执行](teams.png) 共用一次权限选项加载。
- 新建项目 · Web 目录输入框 [原版](project-before.png) → [当前](project-after.png)。路径错误显示在字段旁，保留输入和焦点，[法语](project-fr.png)等七种语言均保持对齐。30 个项目时，创建成功即滚到新项目并选中。列表刷新失败只提示连接状态，下一次同步成功后自行清除。
- [设置与保存](save.mp4) · 提交中按钮宽度稳定，成功以 Core 响应为准。小屏通用设置 [原版](preferences-before.png) → [当前](preferences-after.png)，[七种语言](languages.png) 文本左对齐。
- [归档与撤销](archive.mp4) · 原位置显示撤销，保留相邻卡片的位置关系。[撤销失败](undo-retry.png)时仍可在原处重试。
- [重命名](rename.png) · 提交失败时保留输入和焦点，错误显示在保存键旁。320 px 下输入框偏移由 25 px 降为 0，完成后焦点回到原卡片的菜单。

### 配对、切换与设置

- [配对码失效](pair-expired.png)时保留原值。七种语言下，错误出现前后输入框的位置不变。
- 手机先配对，在桌面新建或改名。手机打开空间菜单时即同步，无需刷新页面。断线仍可选已加载的空间。创建成功后直接采用 Core 返回的空间，列表请求失败也留在新空间。
- [账号自动切换，失败后重试](fallback.mp4) · 请求在开关内显示进度，确认后滑动。失败时保留原值和焦点。[法语窄屏](fallback-fr.png)下错误和开关都在可视区。

| 同步中 | 刷新失败 |
| --- | --- |
| ![勾选位置不变](spaces-busy.png) | ![本地列表仍可用](spaces-error.png) |

### 小屏与长内容

| 320 × 568 | 调整前 | 调整后 |
| --- | --- | --- |
| 添加 Task，选满 8 个附件 | ![创建按钮被挤出屏幕](task-before.png) | ![横向预览和固定操作](task-after.png) |
| 待处理列表长标题 | ![操作随标题滚出屏幕](attention-before.png) | ![操作与下一项可见](attention-after.png) |

- 添加 Task 沿用[已确认的目标路径与单输入区](../../references/task-create-reference.png)，复用新建 Topic 的附件预览。切到[横屏](task-landscape.png)仍能选择 Agent 并提交。[法语上传失败](task-retry.png)时原地保留文件和操作。
- 短屏输入第 30 行后选 8 个附件。调整中发现，回形针移位会让文字重新换行，[画面跳回第 15 行](caret-before.png)。固定输入宽度后，[第 30 行和新附件](attachments.png)同时可见。Chrome 与 WebKit 增删文件后，草稿中段的选区和滚动位置也保持不变。
- 横向滚到第 5 个附件，用键盘删除。原先[焦点落在屏外](focus-before.png)，现在[下一项接住焦点](focus-after.png)。移除最后一项后焦点回到回形针。
- 新建 Topic 选满 8 个附件再开启竞赛。[原版](create-error-before.png)的错误被滚动区挡住，[调整后](create-error-after.png)同时显示 A、B 两项配置和提交错误。
- [双列列表](attention-landscape.png)的项目名、标题起点和操作行对齐。相同长内容在 594 × 368 下由 617 px 收至 154 px。Chrome 与 WebKit 逐一聚焦 51 个待处理及项目入口，选中行均完整位于底部浮栏上方。

### 带附件切换会话

同一工作区中，发送前切走再回来，文件仍可用。请求发出后返回会话，按钮延续发送进度。新输入的文字保留，待最新一轮状态明确后可继续发送、补充或排队。断线导致结果未知时，仍需核对会话。文件对象仅保留在内存中。

| 手机 | 改前 | 改后 |
| --- | --- | --- |
| 发送时切走再返回 | ![误报待确认](sending-before.png) | ![原附件与发送进度](sending-after.png) |
| 聊天正文 | ![临时路径占据 266 px](message-before.png) | ![两份文件名共 64 px](message-after.png) |

只格式化用户消息末尾由 Core 追加的附件引用。[8 个附件与长文件名](message-eight.png)可换行和选中。鼠标悬停可看完整路径。Agent 收到的原始内容不变。

在 8 个文件中中断第 6 个，离开再回到会话重试。Chrome 和 WebKit 各发出 9 次上传请求，只有第 6 个上传两次，共提交 1 条消息。改前同一操作共上传 16 次。已确认的文件只在当前执行机上复用。

- 输入框共用图片粘贴逻辑，保留文字选区的原生粘贴。文件名显示时优先缩短重复的开头，[同名截图](composer-files.png)用文件本身预览。测试用浏览器剪贴板事件传入当前界面的截图，验证真实上传和消息回读。
- 在桌面会话末尾写长文再选 8 个附件，最新回复距可视区底部的偏差从 [122 px](composer-before.png) 降到 [0 px](composer-after.png)。向上翻 41 px 再输入，三端阅读位置都没有移动。
- 若当前轮次刚在另一端结束，点立即补充会先同步按钮状态，保留草稿。再次确认才发送。实测第一下没有写请求，第二下只有一次回复。

### 会话正文

| 320 × 568 | 调整前 | 调整后 |
| --- | --- | --- |
| 12 列表格 | ![单词挤成竖排](table-before.png) | ![表格内横向滚动](table-after.png) |
| 复制失败 | ![反馈遮挡第一行](copy-before.png) | ![按钮内提示](copy-after.png) |

表格从 340 px 高收至 100 px，支持触控横滑和方向键。普通代码块和引用中的代码共用复制反馈。慢响应期间拦截重复提交，写入成功才显示已复制。

## 交互依据

实际操作 [Morph Breadcrumb](https://horizonx.so/tools/morph-breadcrumb) 时，展开路径带动相邻项移动。Cala 把这个关系用于卡片开合和归档。切换 [Beacon Tabs](https://horizonx.so/tools/beacon-tabs) 时，选中标记随目标移动，点击位置保持稳定。项目、阶段、模式和搜索结果沿用这个原则。[Save Slide Button](https://horizonx.so/tools/save-slide-button) 在按钮内切换图标与文字，启发了提交和保存的反馈。

用仓库 `ui-ux-pro-max` 的 `search.py` 检索任务看板、密集列表、键盘焦点、触控、动效中断与加载状态。沿用 Quiet Tide、系统字体和 Base UI。手机主要点击区至少 44 px，表单按最长本地化状态预留按钮宽度。

## 验收范围

桌面 Electron 与配对后的 Web 加载同一份构建，连接隔离的真实 Core。手机用 Chrome 和 WebKit 触控模拟，含 320 × 568、390 × 664、明暗主题、增大文字和减少动态效果。覆盖简体中文、繁体中文、英、法、西、日、韩。执行使用仓库测试 Agent，未调用外部模型，未做实体手机验收。

七种语言的 824 个翻译键与占位参数一致。Chrome 和 WebKit 各检查 70 个界面状态，分别抽查 1,099 个看板、创建、模型选择和会话元素，未发现横向溢出或超出对应容器。桌面 67 项单测通过。

跨设备实测使用本地配对服务。三个 Core 验证短码连接、创建和取消邀请、过期重试和跨设备切换。另测两个 Core 的合并队列、文件与浏览器预览、终端中断和断线重连。Race 保留原来的展开规则和独立会话入口，创建、审批、采用和返工回归通过。

iOS 27.2 的独立 Duo 模拟器上安装同一页面的签名构建。以 466 × 678 pt 验证配对、[键盘搜索](duo-search.png)、[看板和切换项目](duo-board.png)、[审批回执与草稿](duo-session.png)、重启恢复、新建 Topic 与回答问题。进入项目后返回列表，原项目的纵向偏差为 0 pt。再断线重启，偏差在 2 pt 内。

原生 WebView 重新加载后，8 个待补选文件仍能点加号。两个同名文件[只补选一个](duo-file-missing.png)，另一个仍待补选，草稿保持且发送禁用。[逆序补齐其余 7 个](duo-files-ready.png)后恢复原顺序并允许发送。测试通过文件输入框注入本地文件，未覆盖系统相册选取。

新建 Topic 也会保留待补选文件的位置。重载后选第 9 个无关文件，原本会多出一项，无法一次补齐原文件。现在[原地提示上限](duo-topic-limit.png)，输入保持。按相反顺序[选回原文件](duo-topic-ready.png)，预览和创建按钮一起恢复。

| Chrome 本机对照，320 × 568 | 2ec4853 | 当前 |
| --- | ---: | ---: |
| 打开 320 个 Topic 的项目，3 次中位数 | 116 ms | 35 ms |
| 首屏完整卡片数 | 320 | 13 |
| 打开 1,200 个 Topic 的项目，两次实测 | [548、516 ms](volume-before.png) | [49、49 ms](volume-after.png) |
| 到达[第 1,200 张](volume-end.png)时挂载的完整卡片数 | 1,200 | 22 |
| 在列表末端切换阶段，12 次中位数 | 230.5 ms | 32 ms |
| 533 个匹配项，输入耗时中位数 | 74.5 ms | 28 ms |
| 搜索结果内的 DOM 元素数 | 6,184 | 93 |

项目计时从点击到首行可见后两帧。搜索在同一 Core 上交替加载两版，CPU 设为 4 倍减速，每版输入 8 次。从 input 事件计到第二帧，并检查方向键选中项保持可见。数字仅用于本次本机对照。

长列表使用同一份数据，包含 1,200 个 Topic 和 800 个 Task。按原版、当前、当前、原版依次打开，每两帧滚动 900 px 直到末尾，再切换 6 次阶段。计时从点击到第二帧，不包含动画的剩余时长。保持每行的实际高度，折叠过的卡片保留状态。WebKit 和 Chrome 另测逐屏正反方向滚动、快速反转和回到会话入口。

回归入口为 `scripts/smoke_workspace_ui.cjs`、`scripts/smoke_race_ui.cjs`、`scripts/smoke_session_fallback.cjs`、`scripts/smoke_remote_ui.cjs` 和 [iOS 隔离验收](../../../../ios/README.md)。

<details>
<summary>imagegen 设计稿生成提示词</summary>

```text
Use case: ui-mockup. Create a high-fidelity, minimal 2x screenshot-like design proposal for one refinement to the Cala productivity app. The reference screenshots are solely the existing app visual language: image 1 desktop light, image 2 phone dark. Produce only a close-up of the proposed Topic cards, arranged as two columns (desktop light on left, phone dark on right) of three floating white vs charcoal cards each, no page frames, no headings outside cards, no branding, no illustrations, no decorative badges, no explanations, no annotations. Preserve the native Apple system Chinese text, small and compact typography, fine separators, 12px radii, icons and spacing of the reference. Each card is ~344 CSS px wide. Light half uses very pale blue-gray canvas, dark half uses black.
Problem: Today the Topic title and its only Task repeat the identical text. Proposed design: each card has EXACTLY ONE copy of its topic name at top. The summary line always contains a small down disclosure chevron, a bold left aligned 15px title that can be selected, plus and ellipsis controls at right. Clicking the summary folds. A distinct operable row UNDER the title opens that task's chat, using its real status and existing metadata in place of repeated title. A slim footer across the bottom edge with hairline above contains “北岸工作室” on left, monitor line icon and “Mac mini” with little green dot on right on desktop. Phone shows small project above title instead of repeating it below.
First row of cards both sides is the same completed task. Title “修复 PDF 导出中文字体丢失”. Single clickable row under it: small thin green circled check icon, label “已完成”, subtle divider then Codex logo and “Codex”, then small gray clock and “12秒” at right, thin right pointing chevron at far right. On desktop this row is hovered so a pale blue-gray rounded highlight spans the row.
Second card on each side: title “更新结算页的深色外观与间距”. Just below the title is a single full-width soft amber operable row containing shield icon, “查看审批”, “3分钟” and right arrow. Compact secondary line below for Codex and duration consistent with existing style.
Third card on each side: “同步设计规范”, small right-facing disclosure chevron instead of down at left, folded so only the title and compact footer with progress and device are visible. Make title, location of plus and more buttons, and margins steady across the three states. No duplicate task-title lines anywhere. No extra filters or extraneous text.
```

</details>
