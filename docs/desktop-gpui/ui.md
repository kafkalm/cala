# Cala 桌面端 · UI 还原度报告

> 此页保留重构前的历史测量。当前构建的实测结果与复测范围见[增量报告](transition.html)。

[浏览 970 组对照](compare.html)　·　[只看 19 组差异](compare.html?review=any)　·　[性能对比](performance.md)　·　[全部数据与截图校验值](ui-data.json)

**macOS 目标区域和整窗同时达标 875 / 893 组。** 分开统计，目标区域 876 组、整窗 887 组达标。功能脚本通过 197 / 197，Electron 参照采集通过 192 / 192。这些数字只覆盖下列测试。不能把像素相似度换算为产品完成度。

**增量验收**　Mac 最新构建实跑 2 组，其余 195 组来自先前构建。画面对照中 8 组使用最新构建，885 组沿用。各批使用同一 Electron、Core 与参照提交。未复测的流程仍有回归风险。

**Linux 增量**　共 6 批。最新安装包解压后用 X11 实测 3 组，覆盖文件快速退出与重开、草稿快速关闭与重启、Shift 跨页扩选与中文宽字符。与 Electron 的 77 组像素对照及性能数据来自较早构建。两端新包均另测启动、Core 复用和退出。

## 常用画面

| 对照 | 目标区域 F1 | 变化像素 | 平均误差 | 整窗 F1 | 目标区域 |
| --- | ---: | ---: | ---: | ---: | --- |
| [浅色看板](compare.html#board-light) | 97.94% | 2.12% | 1.73 | 97.94% | 达标 |
| [深色看板](compare.html#board-dark) | 98.20% | 2.52% | 2.21 | 98.20% | 达标 |
| [进行中的任务](compare.html#board-progress) | 96.81% | 2.65% | 2.17 | 96.81% | 达标 |
| [首条消息](compare.html#session) | 98.64% | 1.35% | 0.99 | 97.11% | 达标 |
| [120 轮会话查找开头](compare.html#long-target) | 96.45% | 3.74% | 2.98 | 96.27% | 达标 |
| [流式回复第 36 段暂停](compare.html#stream-paused) | 99.61% | 1.33% | 0.94 | 97.32% | 达标 |
| [收齐 72 段与最终回复](compare.html#stream-resumed) | 99.55% | 4.60% | 2.67 | 98.16% | 达标 |
| [展开会话](compare.html#expanded) | 98.95% | 0.65% | 0.54 | 98.04% | 达标 |
| [新建话题](compare.html#topic) | 93.48% | 1.73% | 1.60 | 93.48% | 达标 |
| [搜索工作区](compare.html#search) | 90.19% | 1.37% | 1.33 | 93.82% | 达标 |
| [会话内搜索](compare.html#find) | 99.11% | 0.79% | 0.67 | 98.40% | 达标 |
| [大图预览](compare.html#photo-light) | 100.00% | 0.08% | 0.27 | 100.00% | 达标 |
| [展开图表](compare.html#chart-open) | 93.82% | 3.54% | 2.72 | 94.92% | 达标 |
| [展开代码块](compare.html#return-wide) | 99.13% | 1.44% | 1.08 | 98.61% | 达标 |
| [代码差异](compare.html#hunks) | 99.17% | 2.88% | 1.86 | 98.84% | 达标 |
| [会话终端](compare.html#task-terminal) | 99.18% | 1.12% | 0.87 | 98.48% | 达标 |
| [请求审批](compare.html#approval) | 99.63% | 1.26% | 0.93 | 97.52% | 达标 |
| [首页](compare.html#bot) | 95.36% | 1.29% | 1.09 | 95.95% | 达标 |
| [通用](compare.html#settings) | 99.42% | 1.05% | 0.88 | 98.65% | 达标 |
| [语音输入](compare.html#voice) | 97.04% | 2.05% | 2.03 | 97.05% | 达标 |
| [当前设备](compare.html#devices) | 95.54% | 1.39% | 1.57 | 96.85% | 达标 |
| [环境检查 · 浅色](compare.html#setup-light) | 99.87% | 1.20% | 1.50 | 99.87% | 达标 |

## 分组

下表的 F1、变化像素和平均误差均取组内中位数。每对截图独立计一次，窄栏、展开态、深色等可能来自同一流程。

| 分组 | 目标区域达标 | 边缘 F1 | 变化像素 | 平均误差 | 整窗达标 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 网络与会话 | 13 / 13 | 98.88% | 2.83% | 2.40 | 13 / 13 |
| 文件与工具 | 172 / 179 | 98.66% | 1.89% | 1.31 | 177 / 179 |
| 中文输入 | 7 / 7 | 98.84% | 2.10% | 1.55 | 7 / 7 |
| 工作台 | 34 / 34 | 97.83% | 2.58% | 2.18 | 34 / 34 |
| 新建与分支 | 86 / 86 | 96.75% | 1.81% | 1.69 | 86 / 86 |
| 会话 | 85 / 85 | 98.28% | 2.49% | 2.16 | 85 / 85 |
| 消息与代码 | 65 / 66 | 98.20% | 2.57% | 1.83 | 65 / 66 |
| 话题管理 | 56 / 56 | 98.08% | 2.17% | 1.72 | 55 / 56 |
| 搜索与导航 | 47 / 47 | 98.85% | 2.92% | 2.56 | 47 / 47 |
| Cala Bot | 90 / 90 | 96.80% | 2.43% | 2.03 | 90 / 90 |
| 统计与资源 | 22 / 30 | 98.66% | 1.94% | 1.88 | 29 / 30 |
| 首次配置 | 14 / 14 | 99.77% | 1.43% | 1.82 | 14 / 14 |
| 常规设置 | 25 / 25 | 97.82% | 1.33% | 1.17 | 25 / 25 |
| 语言切换 | 7 / 7 | 98.67% | 1.39% | 1.35 | 7 / 7 |
| 账号与设备 | 77 / 78 | 97.83% | 2.67% | 2.16 | 77 / 78 |
| 项目与扩展 | 58 / 58 | 98.76% | 1.65% | 1.69 | 58 / 58 |
| 窄窗口 | 18 / 18 | 97.37% | 2.99% | 2.60 | 18 / 18 |
| **全部** | **876 / 893** | **98.07%** | **2.19%** | **1.83** | **887 / 893** |

整窗中位数为边缘 F1 97.57%、变化像素 2.00%、平均误差 1.80。大面积相同背景会降低整窗误差，弹层与局部交互应优先看目标区域。

### 滚动差异复查

在对照页切换「诊断」可查看原图和单独改变一个条件后的截图。只用原始对照计分。

| 场景 | 目标区域边缘 F1 | 诊断 F1 | 动了哪一项 |
| --- | ---: | ---: | --- |
| [重开会话后继续下滚](compare.html#long-later) | 38.76% | 98.12% | 仅在诊断窗口关闭 Chromium 自动滚动锚定。两端各滚 43 次，共 3,698 px。 |
| [终端上滚 20 次后](compare.html#term-scroll-images) | 77.42% | 99.82% | 只把 GPUI 输入改成 xterm 实际采用的步长。两端各滚 20 次，每次 50 px。 |

## Mac 操作验收

每组脚本只计一次。点流程名可以对照一个代表画面。画面评分与操作通过数分开统计。

| 流程 | 脚本通过 | 抽查内容 |
| --- | ---: | --- |
| [看板与导航](compare.html#board-light) | 36 / 36 | 项目分组、拖动、搜索定位、归档、标题选择和快捷键 |
| [创建与竞赛](compare.html#race-twenty) | 16 / 16 | 附件、长草稿、丢回包重试、分叉、分屏、20 组竞赛与采用 |
| [会话与审批](compare.html#approval) | 23 / 23 | 首条消息、排队、切模型、历史翻页、审批和行内回复 |
| [富文本与预览](compare.html#context-meter) | 29 / 29 | 上下文用量、文件、图片、图表、代码、跨块选中和复制 |
| [工具与终端](compare.html#hunks) | 18 / 18 | 差异定位、文件编辑、网页、分栏、终端尺寸与重新折行 |
| [Cala Bot](compare.html#bot-summary) | 21 / 21 | 进行中任务、历史定位、文件交付、计划与记忆 |
| [设备与连接](compare.html#settings-4) | 12 / 12 | 设备切换、直连、离线、两跳访问和远端写入回执 |
| [设置与扩展](compare.html#settings) | 28 / 28 | 初始配置、安装命令、账号、模型、输入法、快捷键、关窗重开、连接器与扩展 |
| [监控与反馈](compare.html#quota) | 14 / 14 | 通知、资源用量、统计筛选、反馈来源和问题处理 |

未在真实账号上完成外部服务授权、云端扣费或实体麦克风录制。自动化测试覆盖可重复操作，不能代替多日实用或辅助功能完整验收。

### 操作结果与验证范围

| 操作 | 验证到哪一步 |
| --- | --- |
| [文件编辑](compare.html#editing) | GPUI 输入后立即关窗，另一次直接让系统退出应用。退出后从 Core 读回原文。发生写入冲突时，⌘Q 和系统退出请求都保留了编辑器，放弃草稿后相邻的差异标签仍在。 |
| [草稿重启](compare.html#again) | GPUI 输入后立即按 ⌘Q，另起进程回到同一会话，逐字核对草稿。 |
| [话题项目](compare.html#topic-draft-end) | GPUI 连接两个隔离的 Core。从非首位项目新建话题，切到另一设备再切回，草稿的项目 ID 和中文正文保持不变。 |
| 话题提交键 | GPUI 按 ⌘⇧Enter 和 ⌘⌥Enter，均未新建任务，保留 663 字草稿。 |
| [API 编辑](compare.html#api-edit) | GPUI 更改保存过的服务地址后，密钥占位符消失，换回原地址后重新显示。未填新密钥时回车，Core 中的服务地址保持不变。 |
| [终端](compare.html#term-tail) | GPUI 在真实终端输出 240 行编号和中文结尾，全选 966 字节。上翻一页仍为全部。局部选择滚出屏幕后，Shift 点击将 3 字节扩到 143 字节。另核对全屏程序收到的滚轮方向、控制键和鼠标坐标。 |
| [流式回复](compare.html#stream-paused) | 同一条回复在第 36 项暂停，再到[第 72 项](compare.html#stream-resumed)。Electron 校验全文，GPUI 校验当前回复从 288 增至 595 字节、完成状态和底部锚点。 |
| [新建话题丢回包](compare.html#topic-failed) | 两端都在 Core 写入后断开响应。重试前后操作编号相同，各上传 1 次、提交 2 次，最终各有 [1 个话题](compare.html#topic-created)。 |
| [竞赛草稿](compare.html#topic-restore) | 明确取消 20 组竞赛后重开，两端都清空。GPUI 另测进程中断恢复，未把恢复计为 Electron 桌面端的基准能力。 |
| [慢速克隆](compare.html#cloning) | 回环 Git 服务首次响应延迟 37 秒。按 Esc 未打断，两端均核对到仓库文件和 Core 登记。[重复克隆](compare.html#clone-exists)保留输入，项目仍各 1 个。 |
| [本地目录](compare.html#local-created) | GPUI 用拖入目录走完整建项流程，另查原生选择框的目录模式、多选和取消。Electron 测试在对话框接口返回隔离路径。未验证系统文件选择器的确认点击。 |
| [安装说明](compare.html#install-hover) | 两端验证悬停、移入、点击固定、Esc、回车、点外部和[批量命令](compare.html#install-batch)。未执行安装命令。 |
| [本地 Agent 路径失效](compare.html#agent-unavailable) | 两端用 Core 注册临时命令并移走文件。聚焦搜索、过滤、[窄窗](compare.html#agent-unavailable-narrow)、取消移除后保留，确认后查 Core，注册已消失。 |
| [连接器](compare.html#connector-confirm) | 在隔离 Core 安装两种连接器。取消卸载时 Slack 仍在，确认后只移除 Slack，飞书保留。未绑定外部账号。 |
| [拖动后数量变化](compare.html#count-rise) | 拖入待处理后，数量从 2 增至 3。等目标卡片出现，再等 95 ms 取图。相对各自稳定后的画面，计数区变化为 Electron、GPUI 依次 27.49%、25.74%。开启减少动态效果后拖回，变化为 0%、0%。两端取图时刻未逐帧同步。 |
| [关窗与重开](compare.html#again) | 两端各关窗重开 2 次。首次回到同一会话，核对 4 字草稿，第二次从菜单进入工作区设置，重开后退出设置。检查了绑定菜单，未绑定设备。 |
| [键盘与焦点](compare.html#ax-return) | 两端均验证 Tab、Shift-Tab、回车、空格、Esc 和竞赛开关状态。连按两次空格，焦点始终留在开关上。关闭弹窗、退出会话后，两端焦点均回到原入口。 |
| [雷达发现转任务](compare.html#radar-launched) | 筛选证据、归档再撤销，随后启动任务。两端分别回查 Core，均只创建一个关联话题、一个任务，且任务已经完成。 |
| [回看交付文件](compare.html#bot-up) | 从 60 条向上翻，两端均加载到 68 条。连续上滚 52 次后，两端首行都是第 1 条，距列表顶部 10.5 和 10 px。再上滚 36 次，两端都到达列表顶部。 |
| [补页后继续滚动](compare.html#bot-loaded) | 单独复测上滚 51 次、确认已加载 68 条，再上滚一格、反向一格。距列表顶部的读数依次为 Electron 96.5 → 10.5 → 96.5 px，GPUI 96 → 10 → 96 px。 |
| [终端动图](compare.html#term-iip) | PNG 和 JPEG 均可见。Electron 在终端图层采样 32 次，GPUI 在独立截图中采样 8 次，均看到 GIF 的红蓝两帧。两端截图时刻未同步。 |
| [终端上滚](compare.html#term-scroll-images) | 上滚 20 次，在同一区域检测到的绿色像素，Electron 有 0 个，GPUI 有 2,076 个。再上滚 32 次，分别有 2,045 和 2,076 个。前 20 次 GPUI 收到 1,720 px，Electron 的 deltaY 绝对值合计 1,720，但 xterm 使用 wheelDeltaY，折合 20 格，每格 50 px。 |
| [终端图像重新显示](compare.html#term-restored) | 将 256 × 288 的棋盘图压到一格，再用同一编号放大到 16 × 8 格。取图内同一块 35 × 29 px 区域，灰度标准差分别为 0.0 和 74.1（0–255）。Electron 图块留白，GPUI 可见黑白纹理。 |
| [删除后继续操作](compare.html#account-reenter) | 在本次 Mac 自动化窗口中，移除账号后直接按回车。GPUI 打开了添加账号窗口。Electron 仍在列表，随后点击添加按钮才打开。 |
| [表情末项](compare.html#emoji-last-picked) | 滚到该分类的第 2,430 项，点击末项后核对 Core，再恢复原图标。可见高度分别为 177 和 177 px，列表总高为 11,795 和 11,794.5 px。 |
| [短窗口选语言](compare.html#language-end) | 两端对照 1050 × 488 窗口。GPUI 在跳到尾项、循环到首项和连续切换语言时，共 20 次核对当前选项完整可见。 |
| [文件预览](compare.html#image-panned) | 放大到 150%，两端各横向滚动 460 px 到最右，再反向回到最左。GPUI 还用鼠标拖动滚动条往返。每次距离目标均在 1 px 内。 |
| [聊天大图](compare.html#photo-zoomed) | 放大到 200%，移动到右下角再回到左上角。两端均核对两个方向，距离目标均在 1 px 内。 |
| [搜索与内嵌图表](compare.html#chart-search) | 先按 Esc 关闭搜索，两端均保留图表位置。重新打开搜索，再点右侧图表按钮。Electron 搜索仍显示，图表已收起。GPUI 搜索仍显示，图表已收起。GPUI 窗口缩到 1,050 px 时，两者重叠，原生图表暂停接收点击。该操作发生在截图后。 |
| [终端分栏](compare.html#term-zoom) | 中文组合输入后，连续三次 ⌘W。GPUI 用快捷键完成 3 次，Electron 自动化窗口用快捷键完成 0 次。另有 3 次改用按钮。此项保留输入焦点差异，不能据此断定手动按键也失败。 |

### 键盘与语言

通过测试窗口的 AppKit 辅助功能树定位按钮，按 Tab 和 Shift-Tab 切换焦点，用 Enter 与空格打开表单，并按开关状态核对竞赛的开启和关闭。关闭后，按键再次打开了原来的表单。

| 打开前 | Esc 退回后 |
| --- | --- |
| ![新建话题](screens/ax-create.png) | ![焦点返回原按钮](screens/ax-return.png) |

从会话卡按回车进入。第一次 Esc 收起输入预测，再按一次退出会话。核对焦点后按空格，重新打开的任务编号与原任务一致。用 GPUI 提交给 AccessKit 的焦点节点和焦点句柄作判断。非前台窗口不要求系统级焦点，未运行 VoiceOver。

![回到原会话卡](screens/ax-task.png)

连续切换七种语言，并重启检查已选语言。把窗口缩到 1050 × 488 后，上下键、Home、End 和首尾回绕都保持当前选项完整可见。下图是 GPUI 的按键过程，未计入双端画面分数。

| End 到末项 | 按 ↓ 回到首项 |
| --- | --- |
| ![跳到繁体中文](screens/language-end.png) | ![回到英语](screens/language-first.png) |

### 远端回执与三机联通

在同一台 Mac 上启动隔离的 Core，设备间走本机回环。网络中断由测试代理制造。每次都先等目标 Core 实际保存启动参数，再断开响应。

| 注入的故障 | 客户端行为 | 核对结果 |
| --- | --- | --- |
| 写入回包丢失 | 查询目标设备回执 | 1 次写请求，本机参数未变 |
| 回包和首次查询都丢失 | 保留编辑框，点保存重试 | 2 次写请求共用 1 个操作编号，仅目标设备更新 |

另将三台 Core 按 A ↔ B ↔ C 连接，A 和 C 没有直连。C 上新增工作区后，让刷新结果晚于键盘选择返回。A 的列表从 2 项变为 3 项，回车仍指向新建操作。A 读取到 C 的两条 Bot 消息。下图截取 GPUI 的相关区域。完整对照见[空间列表](compare.html#remote-spaces)和[跨设备记录](compare.html#remote-mesh)。

| 刷新后的键盘位置 | 跨两跳读取的对话 |
| --- | --- |
| ![Space 列表](screens/remote-spaces.png) | ![Bot 记录](screens/remote-mesh.png) |

### 增量记录

初版 `192c847ec42a`，首轮增量 `5b76bc3724d0`，最新 `4d4be8b24e09`。每张图与操作脚本的归属见原始数据中的 capture。

仍使用首轮增量结果的流程有 `agents/compact`、`agents/components`、`agents/launch`、`agents/models`、`agents/offers`、`agents/registration`、`agents/screens`、`agents/tiers`、`agents/unavailable`、`bot/zone`、`install-info`、`race/adopt`、`requests/approval`、`setup`、`surfaces/empty`、`surfaces/settings`、`surfaces/sidebar`、`topic/titleTip`。

补丁 `f54faddbfaaf` 有 22 组复测记录，覆盖 board、bot/anchoring、bot/client、bot/moved、bot/navigate、bot/paging、bot/reveal、bot/schedules、bubble、history/default、history/reduced、messaging/steer、messaging/streaming、monitor/unread、navigation/space、preferences/send、race/reverse、race/routing、race/twenty、remote/mesh、surfaces/home、topic/menu。

补丁 `e36127918659` 有 2 组复测记录，覆盖 creation/fork、story/image。

补丁 `415fc31ff083` 有 4 组复测记录，覆盖 story/artwork、story/chart、tools/web、visual。

补丁 `68740deebe8e` 有 2 组复测记录，覆盖 resources/monitor、resources/stop。

补丁 `e6d254cb7920` 有 5 组复测记录，覆盖 agents/accounts、agents/provider、connectors、tools/terminal、topic/drag。

补丁 `0985fbf06fa4` 有 4 组复测记录，覆盖 creation/draft、creation/retry、host、tools/split。

补丁 `7fb255016605` 有 2 组复测记录，覆盖 tools/reflow、tools/scrollback。

补丁 `4d4be8b24e09` 有 2 组复测记录，覆盖 preferences/lifecycle、tools/files。

### 图片缩放与细纹

在[展开大图](compare.html#photo-expanded)中，棋盘格图块的四条边最大偏差为 0 px。取同一块 290 × 159 px 的内部纹理，左上角 (630, 341)。以 28 色阶为阈值，Electron 检出 2,421 个边缘像素，GPUI 检出 2,813 个。缩略图采样方式会影响这些细纹，图块边界对齐也可能导致不同的边缘得分。原评分保留全部纹理。

### 长草稿

粘贴 24 行中英文，量取蓝色外框和每行深色字形上沿。外框目标偏差不超过 1 px，完整行数应一致。两端行高均为 19.5 px。GPUI 以实际窗口高度计算可见区域，末行光标须完整可见。外框和行数相同仍可能存在字形偏移，这些差异完整计入总分。

| 场景 | 外框上沿、下沿 Electron | 外框上沿、下沿 GPUI | 完整行数 | 字形上沿最大偏差 |
| --- | ---: | ---: | ---: | ---: |
| [长草稿回到开头](compare.html#topic-draft-start) | 243、581 | 243、581 | 14 | 0 px |
| [长草稿末尾](compare.html#topic-draft-end) | 243、581 | 243、581 | 14 | 0 px |
| [长草稿与光标 · 392 × 550](compare.html#topic-draft-narrow) | 178、462 | 178、462 | 11 | 0 px |

### 终端

在真实 shell 中用 `stty size` 读取行列数。输出 001 至 240 后，拖动滚动条到顶再回到底部，逐像素比较数字栏。另用「核对 checkout/137 号的退款记录 · 中文 Rust 完成」验证分栏时的换行和选择。单行宽度取第一行深色字形的左右边缘，目标为两端差不超过 2 px，展开后回到原宽。

| 系统 | 客户端 | 单栏、双栏、三栏的列 × 行 | 到顶变化 | 回到底部变化 | 分栏前 → 恢复后字宽 |
| --- | --- | --- | ---: | ---: | ---: |
| macOS | Electron | 56 × 36、25 × 36、24 × 35 | 25.12% | 0.00% | 349 → 349 px |
| macOS | GPUI | 56 × 36、25 × 36、24 × 35 | 25.65% | 0.00% | 350 → 350 px |
| Linux | Electron | 53 × 36、24 × 36、23 × 35 | 28.61% | 0.00% | 364 → 364 px |
| Linux | GPUI | 53 × 36、24 × 36、23 × 35 | 20.80% | 0.00% | 364 → 365 px |

macOS 的 GPUI 直接检查[跨行选区](compare.html#term-selected)及[恢复宽度](compare.html#term-restored-width)后的选区，共 60 字节。换行不能额外插入换行符。Linux 两端还在独立 X11 剪贴板上核对两次复制的内容，均与原文逐字相同。

用同一客户端前十行的末位数字辨认终端行号，每次检查十个连续数字。下面是 240 行历史中窗口第一行的编号。Mac 两端都注入每次 50 px，Linux 用 X11 滚轮事件，另用剪贴板逐次复核。原始图像协议测试的每次 86 px 保留在上表，两个测试分开计分。

| 平台 | 客户端 | 起点 | 上滚 1 次 | 累计 18 次 | 反向 18 次 |
| --- | --- | ---: | ---: | ---: | ---: |
| Mac | Electron | 206 | [203](compare.html#term-wheel-one) | [156](compare.html#term-wheel-many) | [206](compare.html#term-wheel-back) |
| Mac | GPUI | 206 | [203](compare.html#term-wheel-one) | [156](compare.html#term-wheel-many) | [206](compare.html#term-wheel-back) |
| X11 | Electron | 206 | [203](compare.html#linux-term-wheel-one) | [156](compare.html#linux-term-wheel-many) | [206](compare.html#linux-term-wheel-back) |
| X11 | GPUI | 206 | [203](compare.html#linux-term-wheel-one) | [156](compare.html#linux-term-wheel-many) | [206](compare.html#linux-term-wheel-back) |

X11 [安装命令](compare.html#linux-install-copy)跨行复制，两端各 46 字节，系统剪贴板内容逐字匹配 Core。未执行安装。

### 长会话翻页与重试

从 120 轮会话的末尾查找订单 001，关闭再重开。向下滚动 43 次，每次 86 像素。Electron 读取滚动容器的 scrollTop，GPUI 分段跟踪同一条可见消息的纵坐标，取重叠行位移的中位数再累加。两种测法都包含翻页中的位置修正。轮数分别数导航按钮和载入的用户消息，包含初始提问。

| 动效 | 客户端 | 前 8 次，目标 688 px | 共 43 次，目标 3,698 px | 载入轮数 |
| --- | --- | ---: | ---: | ---: |
| [默认](compare.html#long-later) | Electron | 688 | 3750 | 15 → 30 |
| [默认](compare.html#long-later) | GPUI | 688 | 3698 | 16 → 30 |
| [减少](compare.html#long-reduced) | Electron | 688 | 3698 | 15 → 30 |
| [减少](compare.html#long-reduced) | GPUI | 688 | 3698 | 16 → 30 |

还在同一位置[查找订单 018](compare.html#long-checkpoint)，单独检查确定位置上的排版。原始滚动和减少动效的结果均保留。默认动效下，GPUI 载入的会话消息估算从 29.3 KiB 增至 58.4 KiB。估算不含字体、图片和渲染缓存，整机进程指标见[性能报告](performance.md)。

另用本地代理让[第一次向后翻页](compare.html#page-retry)返回 HTTP 503。两端各发出两次请求，游标相同，点击[重试](compare.html#page-recovered)后都能继续读。GPUI 首个可见事件保持不变，偏移变化 0 像素。

### 资源监视器

两端实时读取各自的进程、CPU 和内存。进程的名称、顺序、数值和数量会直接改变画面，所以另量取[按类型分组](compare.html#resource-types)和[展开 Cala](compare.html#resource-process)的弹窗边界。用白色面板区定位上沿、下沿，识别分组色点和缩进的文字行。每行增高取上下沿差值的变化除以实测行数。此处只核对布局，内存结论见[性能报告](performance.md)。

| 客户端 | 收起上沿 | 展开上沿 | 下沿 | 进程行数 | 每行增高 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Electron | 390 | 240 | 809 | 5 | 30 px |
| GPUI | 390 | 330 | 809 | 2 | 30 px |

保留两端实际进程结构和全部像素差异。macOS 的 GPUI 面板只计入主客户端和 Core 报告的进程，系统启动的 WebKit 辅助进程在网页专项实验中另行采样。

### 从任务摘要跳回原文

文件列表滚到末尾后，点顶部任务摘要，跨页展开早前的工作，再点返回。分别比较两个客户端各自[跳转前](compare.html#bot-summary)和[返回后](compare.html#bot-summary-return)的会话正文。取 704 × 560 像素，左上角 (494, 170)，逐像素比较 RGB，不设容差。Electron 有 0 个像素变化，GPUI 有 0 个。该附加检查不改变两端对照的评分。

### 文档查找定位

在 100 条中文回单中从[首处](compare.html#lookup-first)跳到[最后一处](compare.html#lookup-last)，回到页首，查找[第 50 笔](compare.html#lookup-middle)。当前命中的橙色高亮中心距窗口顶部，Electron 为 575 像素，GPUI 为 575.5 像素，相差 0.5 像素。取正文区域内橙色像素上下界的中心，定位目标为相差不超过 2 像素。高亮条高度另计入原有像素差异。

## 优先核对

macOS 有 17 组未过区域阈值。按核对重点归类，均保留原分数。[只看未过线画面](compare.html?review)。

| 核对重点 | 画面 | 边缘 F1 | 变化像素 |
| --- | --- | ---: | ---: |
| 图像细节 | [重新显示原分辨率细节](compare.html#term-restored) | 40.47% | 5.16% |
| 实时进程与用量 | [进程详情](compare.html#resource-process) | 61.49% | 15.01% |
| 实时进程与用量 | [进程菜单](compare.html#resource-menu) | 94.37% | 9.18% |
| 实时进程与用量 | [确认后刷新进程列表](compare.html#resource-stopped) | 95.15% | 6.14% |
| 实时进程与用量 | [停止前确认](compare.html#resource-prompt) | 95.58% | 5.42% |
| 实时进程与用量 | [终端中的运行进程](compare.html#resource-run) | 95.60% | 5.50% |
| 实时进程与用量 | [进程类型](compare.html#resource-types) | 95.71% | 7.24% |
| 实时进程与用量 | [内存](compare.html#resource-memory) | 95.78% | 6.47% |
| 实时进程与用量 | [资源监视器](compare.html#resources) | 99.41% | 5.82% |
| 滚动落点 | [重开会话后继续下滚](compare.html#long-later) | 38.76% | 15.13% |
| 滚动落点 | [终端上滚 20 次后](compare.html#term-scroll-images) | 77.42% | 4.31% |
| 终端提示符和路径 | [回到第一栏](compare.html#term-deep-first) | 82.36% | 0.88% |
| 终端提示符和路径 | [聚焦中间终端](compare.html#term-deep-mid) | 82.36% | 0.88% |
| 终端提示符和路径 | [第三个终端](compare.html#term-deep) | 89.47% | 0.64% |
| 终端提示符和路径 | [关闭后选中相邻终端](compare.html#term-neighbor) | 89.55% | 0.65% |
| 键盘焦点 | [删除后按回车](compare.html#account-reenter) | 9.81% | 72.53% |
| 页面加载状态 | [会话内网页](compare.html#preview) | 87.70% | 1.75% |

### 区域达标，整窗仍有差异

另有 1 组只在整窗未过线。点击画面可直接核对窗口其余部分。

| 画面 | 整窗 F1 | 整窗变化像素 |
| --- | ---: | ---: |
| [拖入待处理 · 数量上升](compare.html?full#count-rise) | 79.01% | 4.70% |

连续移除两份附件后缩至 320 px 宽，两端在[同一位置](compare.html#topic-tray-narrow)保留 256 px 横向偏移。再横滚到[最后一份](compare.html#topic-tray-narrow-end)，对照移除按钮和外层表单位置。

## Linux 桌面对照

目标区域 76 / 77 达标，整窗 76 / 77 达标。区域边缘 F1 中位数 99.10%，变化像素中位数 2.97%。

Ubuntu arm64 虚拟机，Xvfb + Openbox，软件渲染。两个正式构建均通过 X11 键鼠事件操作，按 1440 × 868 的应用内容区直接读屏。Electron 菜单实测 29 像素，未计入内容区。区域和阈值沿用上表，单独统计。

| 画面 | 区域 F1 | 变化像素 | 整窗 F1 | 区域结论 |
| --- | ---: | ---: | ---: | --- |
| [浅色看板](compare.html#linux-board-light) | 97.94% | 2.95% | 97.94% | 达标 |
| [选中话题标题](compare.html#linux-heading-mark) | 99.94% | 3.95% | 97.97% | 达标 |
| [收起话题](compare.html#linux-heading-fold) | 99.88% | 3.32% | 97.79% | 达标 |
| [过长的话题标题](compare.html#linux-heading-long) | 99.89% | 4.65% | 97.87% | 达标 |
| [复制长标题中的一段](compare.html#linux-heading-partial) | 99.89% | 4.64% | 97.88% | 达标 |
| [深色看板](compare.html#linux-board-dark) | 94.88% | 3.09% | 94.88% | 达标 |
| [新建话题](compare.html#linux-topic) | 96.18% | 3.87% | 96.18% | 达标 |
| [项目选择](compare.html#linux-topic-project) | 95.98% | 3.33% | 95.98% | 达标 |
| [选定项目](compare.html#linux-topic-selected) | 90.96% | 2.99% | 90.96% | 达标 |
| [长草稿末尾](compare.html#linux-topic-draft-end) | 94.44% | 2.82% | 94.58% | 达标 |
| [长草稿回到开头](compare.html#linux-topic-draft-start) | 94.86% | 2.79% | 94.99% | 达标 |
| [独立竞赛](compare.html#linux-topic-race) | 94.32% | 3.32% | 94.32% | 达标 |
| [动态通知](compare.html#linux-notifications) | 99.88% | 4.29% | 98.21% | 达标 |
| [首页](compare.html#linux-bot) | 95.51% | 1.73% | 95.61% | 达标 |
| [通用](compare.html#linux-settings) | 98.30% | 1.58% | 97.36% | 达标 |
| [快捷键](compare.html#linux-settings-2) | 99.70% | 2.17% | 98.69% | 达标 |
| [连接器](compare.html#linux-connectors) | 94.71% | 0.72% | 96.53% | 达标 |
| [Agent 列表](compare.html#linux-agents) | 92.90% | 2.79% | 94.43% | 达标 |
| [文件工作区初始比例](compare.html#linux-layout-default) | 99.41% | 1.96% | 98.53% | 达标 |
| [主会话分隔线最大值](compare.html#linux-layout-chat-end) | 99.45% | 1.90% | 98.61% | 达标 |
| [文件树最窄宽度](compare.html#linux-layout-tree-home) | 99.32% | 2.06% | 98.52% | 达标 |
| [文件树最大高度](compare.html#linux-layout-changes-end) | 99.43% | 2.01% | 98.57% | 达标 |
| [改动列表最大高度](compare.html#linux-layout-changes-home) | 99.43% | 1.96% | 98.57% | 达标 |
| [双击恢复分栏布局](compare.html#linux-layout-reset) | 98.06% | 2.15% | 97.50% | 达标 |
| [搜索工作区](compare.html#linux-search) | 99.21% | 3.68% | 97.98% | 达标 |
| [项目看板](compare.html#linux-project) | 97.70% | 1.95% | 97.70% | 达标 |
| [首条消息](compare.html#linux-session) | 99.84% | 1.87% | 98.04% | 达标 |
| [展开会话](compare.html#linux-expanded) | 99.83% | 1.10% | 98.05% | 达标 |
| [模型菜单](compare.html#linux-chat-agent) | 98.68% | 1.83% | 97.75% | 达标 |
| [工具区](compare.html#linux-workspace) | 99.20% | 1.44% | 98.19% | 达标 |
| [新终端](compare.html#linux-term-fresh) | 99.20% | 1.90% | 98.32% | 达标 |
| [双击恢复均分](compare.html#linux-term-half) | 99.77% | 1.22% | 98.42% | 达标 |
| [拖动终端分隔线](compare.html#linux-term-ratio-drag) | 94.51% | 1.49% | 96.98% | 达标 |
| [第三个终端](compare.html#linux-term-deep) | 90.68% | 1.68% | 95.70% | 达标 |
| [20 组竞赛](compare.html#linux-race-many) | 96.14% | 1.95% | 96.04% | 达标 |
| [展开 20 组选项](compare.html#linux-race-roster) | 96.68% | 3.56% | 96.52% | 达标 |
| [滚轮向下 1 格](compare.html#linux-race-tick1) | 96.61% | 3.52% | 96.46% | 达标 |
| [反向滚回开头](compare.html#linux-race-return) | 96.68% | 3.56% | 96.52% | 达标 |
| [滚轮向下 32 格](compare.html#linux-race-tick32) | 96.53% | 3.54% | 96.39% | 达标 |
| [滚动到最后一组](compare.html#linux-race-last) | 96.95% | 3.54% | 96.73% | 达标 |
| [第 20 项对比](compare.html#linux-race-twenty) | 99.77% | 4.95% | 99.26% | 达标 |
| [筛选模型组合](compare.html#linux-race-filter) | 99.36% | 4.98% | 98.90% | 达标 |
| [显示末项标签](compare.html#linux-race-tabs-end) | 96.78% | 3.77% | 96.53% | 达标 |
| [全部方案](compare.html#linux-race-sheet) | 99.88% | 4.50% | 99.88% | 达标 |
| [键盘切回首项](compare.html#linux-race-tabs-start) | 95.39% | 3.74% | 95.44% | 达标 |
| [筛选参赛组合](compare.html#linux-race-sheet-query) | 99.93% | 4.92% | 99.93% | 达标 |
| [列表切换到第二项](compare.html#linux-race-tabs-second) | 97.35% | 3.72% | 96.97% | 达标 |
| [Rust 源码](compare.html#linux-syntax-read) | 99.61% | 2.96% | 98.88% | 达标 |
| [Rust 切到编辑](compare.html#linux-syntax-edit) | 99.60% | 2.98% | 98.88% | 达标 |
| [Rust 修改与重新着色](compare.html#linux-syntax-change) | 99.60% | 2.97% | 98.87% | 达标 |
| [Rust 撤销后回到源码](compare.html#linux-syntax-return) | 99.57% | 2.96% | 98.88% | 达标 |
| [环境检查 · 浅色](compare.html#linux-setup-light) | 99.63% | 1.81% | 99.63% | 达标 |
| [悬停后移入命令](compare.html#linux-install-cli) | 99.87% | 2.99% | 99.64% | 达标 |
| [跨行选择安装命令](compare.html#linux-install-copy) | 99.67% | 4.09% | 99.62% | 达标 |
| [同时查看两条安装命令](compare.html#linux-install-batch) | 99.90% | 3.22% | 99.64% | 达标 |
| [安装组件与版本](compare.html#linux-setup-components) | 99.62% | 1.83% | 99.62% | 达标 |
| [连接器用途](compare.html#linux-install-purpose) | 99.94% | 4.23% | 99.19% | 达标 |
| [已接入账号](compare.html#linux-account-list) | 99.12% | 3.47% | 97.81% | 达标 |
| [添加账号](compare.html#linux-account-add) | 99.53% | 2.20% | 99.53% | 达标 |
| [移除确认](compare.html#linux-account-remove) | 98.69% | 3.40% | 97.51% | 达标 |
| [删除后列表](compare.html#linux-account-removed) | 92.63% | 3.64% | 91.85% | 达标 |
| [删除后按回车](compare.html#linux-account-reenter) | 19.03% | 71.90% | 9.06% | 待核对 |
| [输出 240 行](compare.html#linux-term-tail) | 99.10% | 3.14% | 98.50% | 达标 |
| [拖到历史顶部](compare.html#linux-term-top) | 99.01% | 3.06% | 98.48% | 达标 |
| [拖回历史底部](compare.html#linux-term-return) | 99.10% | 3.14% | 98.50% | 达标 |
| [终端上滚一格](compare.html#linux-term-wheel-one) | 98.96% | 2.92% | 98.46% | 达标 |
| [终端上滚十八格](compare.html#linux-term-wheel-many) | 98.95% | 2.84% | 98.46% | 达标 |
| [终端反向滚回原处](compare.html#linux-term-wheel-back) | 99.10% | 3.14% | 98.50% | 达标 |
| [中英文终端输出](compare.html#linux-term-long) | 99.76% | 1.91% | 98.65% | 达标 |
| [分栏后历史行自动换行](compare.html#linux-term-wrapped) | 99.66% | 1.95% | 98.66% | 达标 |
| [跨软换行选中中英文](compare.html#linux-term-selected) | 99.66% | 1.94% | 98.67% | 达标 |
| [恢复宽度后重排历史行](compare.html#linux-term-restored-width) | 97.85% | 2.77% | 98.11% | 达标 |
| [编辑扩展](compare.html#linux-extension-edit) | 93.20% | 2.66% | 94.86% | 达标 |
| [添加卡片扩展](compare.html#linux-extension-add) | 96.77% | 1.39% | 96.77% | 达标 |
| [ZIP 包预览](compare.html#linux-extension-zip) | 94.16% | 3.57% | 94.16% | 达标 |
| [本地扩展预览](compare.html#linux-extension-inspect) | 94.09% | 3.56% | 94.09% | 达标 |
| [安装后默认停用](compare.html#linux-extension-installed) | 96.91% | 2.73% | 96.99% | 达标 |

### 粘贴与滚动

在新建话题中粘贴 24 行，再从首行跳回末行。比较正文左侧 191 × 270 像素，含行号，避开闪烁光标。从末尾按 Ctrl + Shift + Home 反选，逐字核对系统剪贴板的 1,118 字节。另在三栏终端中拖动底部滚动条到最左，再拖回最右，读取滑块位置。

| 客户端 | 粘贴后与跳回末行的差异 | 首行与末行的差异 | 滑块横坐标 px |
| --- | ---: | ---: | --- |
| Electron | 0.000% | 33.620% | 866 → 735 → 866 |
| GPUI | 0.000% | 34.495% | 862 → 733 → 862 |

### 20 组竞赛的末项

先下滚一格，再反向一格回到起点。连续滚动 32 格，停顿 740 ms，继续 7 格，再滚 5 格检查位置是否稳定。取名单内 321 × 480 px，排除滚动条和计时。用中部 295 × 230 px 定位同一批文字，测量单格位移和后 7 格触发的外层位移。

| 客户端 | 单格 | 反向复位后差异 | 外层移动 | 第 32 → 39 格变化像素 | 第 39 → 44 格变化像素 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Electron | 120 px | 0.000% | 23 px | 24.500% | 0.000% |
| GPUI | 120 px | 0.000% | 23 px | 22.991% | 0.000% |

### 删除测试账号后再按回车

每轮独立启动，先点击「添加账号」留图，关闭后删除同一测试账号。用 Esc 和回车分别取消，再用 Tab 和回车确认删除。逐次向 Core 核对剩余的两个账号。再按回车，用同轮弹窗、列表两张截图判断焦点是否回到添加按钮。取弹窗所在的 465 × 281 px 区域，对应画面变化像素低于 2% 才认定结果，其他标为未判定。上表用第一轮截图。

| 客户端 | 打开添加窗口 | 仍在列表 | 未判定 |
| --- | ---: | ---: | ---: |
| Electron | 1 / 3 | 2 | 0 |
| GPUI | 3 / 3 | 0 | 0 |

[Electron 源码](../../desktop/src/shared/settings/AgentModelsSettings.tsx)在删除成功后调用 `finishEdit('new')`，尝试把焦点放回添加按钮。GPUI 保留这个键盘路径。若同一按键出现不同结果，按实际画面计分。

### Linux 安装包增量验收

每行单独核对解压后的桌面程序和 Core。按实际测试批次列出，同一项可能多次验证。

| 桌面程序 SHA-256 前缀 | 流程 | 检查项 |
| --- | ---: | --- |
| `b8fd87da5905` | 6 | 光标静置与恢复、图表展开、换肤、收起、PDF 翻页、缩放、关闭、监视器内存排序与分组菜单、深浅色连续切换、内嵌网页访问和打字 |
| `2775f15ed7be` | 5 | 账号别名和排序、Slack 和飞书表单、API 校验和保存、全屏终端滚轮、终端键盘翻页 |
| `c5291315c0e0` | 3 | 文件快速退出与重开、草稿快速关闭与重启、长按快捷键分栏和关闭 |
| `d789339b491a` | 3 | 跨屏双向复制、分栏后先松修饰键、跨设备回切项目和提交键 |
| `89e2d928f7c8` | 1 | Shift 跨页扩选与中文宽字符 |
| `aca49aa23089` | 3 | 文件快速退出与重开、草稿快速关闭与重启、Shift 跨页扩选与中文宽字符 |

另有 28 组独立启动的交互检查，逐组核对构建哈希。没有程序断言的场景标为操作留图，和双端像素比较分开统计。

| 操作 | 验证 |
| --- | --- |
| 跨表格、代码块与列表复制 | 通过 5 项断言 |
| 100 次拼音选词、取消、撤销、重做和候选框定位 | 通过 1 项断言 |
| 中文组词、取消、英文混输 | 通过 1 项断言 |
| 光标静置与恢复 | 通过 3 项断言 |
| 内嵌网页访问和打字 | 通过 4 项断言 |
| 内嵌网页内存归属和关闭 | 通过 4 项断言 |
| 终端命令、输出和长路径选中复制 | 通过 2 项断言 |
| 快捷键恢复窗口 | 通过 2 项断言 |
| PDF 翻页、缩放、关闭 | 通过 4 项断言 |
| 图表展开、换肤、收起 | 通过 5 项断言 |
| 宽图表展开 | 通过 1 项断言 |
| 125% 缩放后访问网页 | 通过 3 项断言 |
| 深浅色连续切换 | 通过 3 项断言 |
| 外部拖放、重启恢复、移除和取消 | 通过 7 项断言 |
| 系统文件选择、取消、上次目录和附件 | 通过 8 项断言 |
| 项目键盘导航、确认和焦点回归 | 通过 2 项断言 |
| 文件查找、前进、回退和清空 | 通过 4 项断言 |
| 源码跨行、换行符、键盘选择和全选 | 通过 8 项断言 |
| 变更单行、多行、跨屏和全选 | 通过 4 项断言 |
| 审批详情局部和完整复制 | 通过 2 项断言 |
| XWayland 内嵌网页访问和打字 | 通过 4 项断言 |
| 纯 Wayland · 内嵌网页访问和打字 | 通过 5 项断言 |
| 纯 Wayland · PDF 翻页、缩放、关闭 | 通过 5 项断言 |
| 纯 Wayland · 图表展开、换肤、收起 | 通过 6 项断言 |
| 纯 Wayland · 宽图表展开 | 通过 2 项断言 |
| 纯 Wayland · 100 次拼音选词、取消、撤销、重做和候选框定位 | 通过 2 项断言 |
| 纯 Wayland · 快捷键协议（隔离 D-Bus，未授权系统热键） | 通过 4 项断言 |
| 纯 Wayland · 2 倍缩放、中英文跨组件复制与剪切 | 通过 9 项断言 |

### Wayland · 跨组件复制

在 Weston 中取消 Cala 进程的 DISPLAY，按 2880 × 1736、2 倍缩放实测。输入框的中文取自测试会话的下一句建议，追加 Cala，复制到网页已有的 Hello 后面。从网页剪切回聊天框，加上 Next，再粘回网页。网页报告的四次输入结果依次是 Hello、合并后的中英文、空字符串和带 Next 的全文。另检查标题栏高度、剪切前后字形和关闭状态。

| 聊天框选中 | 网页剪切后 | 粘回聊天框 |
| --- | --- | --- |
| ![复制](screens/wayland-source.png) | ![剪切](screens/wayland-web-cut.png) | ![粘贴](screens/wayland-from-web.png) |

X11 由外层测试驱动使用。四组 1 倍缩放的内嵌网页、PDF 和图表检查也用独立的 Wayland 连接。快捷键仅验收了隔离环境中的绑定、撤销、恢复及误触发检查。未实测真实桌面授权、跨应用切焦点、富文本剪贴板或实体显卡。

## 中文输入

**Mac · GPUI 100 轮**　通过 AppKit 设置拼音组合、更新成汉字并提交。逐轮检查带表情的两行混排、撤销、重做和取消，最终只发送一条，逐字核对 Core 收到的消息。将系统返回的标记范围与 Metal 画出的下划线对照，200 次定位中水平起点最大偏差 0.2、宽度最大偏差 0.2 个逻辑像素。未切换用户输入法，也未实测 Mac 系统候选面板。

**Electron 100 轮**　通过 Chromium 输入接口复测同组操作，核对撤销、重做、取消及单条回执。拼音阶段 Electron 有黄色底纹，GPUI 使用下划线。两种输入接口的候选面板表现不能据此推断。

| Mac | [拼音](compare.html#ime-spelling) | [选词后](compare.html#ime-converted) |
| --- | --- | --- |
| Electron | ![拼音](screens/electron-ime-spelling.png) | ![汉字](screens/electron-ime-converted.png) |
| GPUI | ![拼音](screens/native-ime-spelling.png) | ![汉字](screens/native-ime-converted.png) |

**Linux X11 · 100 轮**　真实 fcitx5 拼音输入法，通过 X11 逐键输入，在两行间变换选词位置。逐轮读屏确认候选框左边缘与光标最大横向偏差 1 px，候选框上缘位于光标底部下方 12–13 px。逐轮用剪贴板核对撤销、重做和取消后的内容。组词期间无误发，最终一条消息与 Core 记录逐字一致。样本交替输入「中文」和「输入」，不代表其他输入法、词库或语言的覆盖率。

**Linux 原生 Wayland · 100 轮**　Sway 1.10.1、wlroots 0.18.2 和 Fcitx 5.1.7。客户端和输入法都未设置 DISPLAY。用相同两行内容逐轮验收选词、撤销、重做、取消和最终一次发送。拼音直接显示在输入框内，候选框与拼音下划线起点的横向最大偏差 1 px，上缘距下划线 3–3 px。这个参照点和 X11 的光标底部不同。

![Wayland 拼音下划线与候选框](screens/wayland-ime.png)

兼容性限制　同一份客户端在 Ubuntu 24.04 自带的 Sway 1.9 中能看见拼音，未能显示候选框。本项只计入支持候选窗口的组合，不外推到其他桌面环境。

## 首句气泡

| Electron 基准 | GPUI 修正前 | GPUI 本次 |
| --- | --- | --- |
| ![原版](screens/bubble-reference.png) | ![修正前](screens/bubble-before.png) | ![修正后](screens/bubble-after.png) |

原来的 GPUI 标签用了 20 px 行高，气泡最小高度 40 px，多出的空间留在下方。现在行高为字号的 1.6 倍，上下各留 8 px 内边距。

使用 2× 原图测量字形与气泡的像素边界，再缩至 1× 逐像素核对整窗中的相同位置。12 组样本中，GPUI 最大中心偏移 0.5 px，与 Electron 的偏移差最大 0.5 px。换字体和字形可能改变结果。

| 字号或情景 | Electron 上 / 下 | GPUI 上 / 下 | 高度 E / G |
| --- | ---: | ---: | ---: |
| 13 | 12.5 / 12.5 | 12 / 12.5 | 37 / 37 |
| 14 | 12.5 / 13 | 13 / 12.5 | 38.5 / 38.5 |
| 15 | 13 / 13 | 13 / 13 | 40 / 40 |
| 16 | 13.5 / 13.5 | 13 / 13.5 | 41.5 / 41.5 |
| 17 | 14 / 13 | 14 / 13 | 43 / 43 |
| 18 | 14 / 14 | 14 / 14 | 45 / 45 |
| 20 | 15 / 14.5 | 15 / 14.5 | 48 / 48 |
| 深色 | 13 / 13 | 13 / 13 | 40 / 40 |
| 搜索高亮 | 13 / 13 | 13 / 13 | 40 / 40 |
| 退出搜索 | 13 / 13 | 13 / 13 | 40 / 40 |
| 自动换行 | 13 / 12 | 13 / 12.5 | 64 / 64 |
| 手动换行 | 13 / 13 | 13.5 / 13 | 64 / 64 |

## 短窗口设置

| 修正前 | 修正后 |
| --- | --- |
| ![压缩的导航](screens/nav-before.png) | ![滚动至底部](screens/nav-after.png) |

1050 × 402 下，导航原先挤在一起，标题被裁切，项目入口无法点击。保留每行高度并允许独立滚动后，两端都能从[首屏](compare.html#settings-short)[滚到底部](compare.html#settings-short-tail)，打开[项目设置](compare.html#settings-short-projects)并返回。

## 样本与边界

- 参照为 Cala Electron 桌面端，仓库基线 `68b9ac73`。GPUI 使用同一份 Core 协议、翻译与图标。采集端使用隔离的临时 Core、Git 仓库和可重复的 Agent 协议输入，未使用用户账户。
- macOS arm64，中文。默认窗口为 1440 × 868，另测 1030 × 810、392 × 550、320 × 650。两端均按实际尺寸的两倍采集。先依据截图嵌入的 ICC 配置转换至 sRGB，无配置的 GPUI 帧按 sRGB 读取。每组 2 × 2 像素取均值还原到逻辑尺寸，半数取偶。WebKit 和 PDF 原生子视图单独采集后按实际边界合入。
- 同一场景使用同一固定矩形，范围见 [画面清单](../../scripts/desktop/ui_scenes.py)。没有平移配准、局部遮挡或差异掩码。临时目录、分支名、时钟、光标、模型大小和系统字体均会影响读数。
- 目标为边缘 F1 ≥ 90% 且变化像素 ≤ 5%，按未四舍五入的值判断。边缘取 RGB 任一通道与左邻或上邻差 ≥ 28 的点，水平及垂直各容许 2 px，双向命中率求调和平均。任一通道差 > 16 计入变化面积。平均误差为各像素各通道的绝对差均值，范围 0–255。
- [计算脚本](../../scripts/desktop/screen_metrics.py) 对发布的无损 WebP 解码后比对 RGB 校验值。可以使用 `python3 scripts/desktop/ui-report.py --verify` 独立重算。
- 功能脚本涉及 10 个采集程序构建。各次时间、二进制 SHA-256、失败及复测记录见数据文件。成功的 GPUI 用例中另有 22 张没有同名 Electron 对照，未计入分母。
- 配对入口和链接页不随报告分发。单格纠错画面使用不足 8 位的测试数字。截图不能证明真实输入法候选窗、系统权限、远端账号、全天稳定性或平台兼容性。详见[交付说明](README.md)。
- 本轮 macOS 采集按进程设定滚动条。Electron 实际记录为常显 192 组，悬浮 0 组，未记录或混合 0 组。GPUI 为常显 197 组，悬浮 0 组，未记录或混合 0 组。共 235 个采集窗口记录到原生辅助功能已启用。该计数不代表读屏器全流程验收。
- GPUI 在同一采集目录中曾失败、修正或重跑后通过的有 agents/accounts、surfaces/device、race/twenty、tools/diffSelection、tools/files、topic/titleTip。汇总采用各项最近一次的结果，历史记录保留在原始数据里。
- Electron 在同一采集目录中曾失败、修正或重跑后通过的有 projectAgent、goQuick、artwork。汇总采用各项最近一次的结果，历史记录保留在原始数据里。

较早的采集里，GPUI tools/diffSelection、Electron projectAgent 在准备工作区时出现过 Git 错误。Core 执行竞赛检出时未能读取相邻工作树的 `commondir` 文件，客户端尚未启动。这里保留该失败记录，复测保持 Core 源码不变。
