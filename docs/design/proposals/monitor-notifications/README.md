# Cala 顶栏和看板指标

## 通知范围

采用[设计对比图](scope-comparison.png)的左上方案 A。两个通知弹层都在左侧显示功能图标和标题，右侧用四格图标标明「全部项目」。范围固定，没有项目选择器。列表逐条标出项目与设备，已合入数量独立显示。单项目看板和归档只在标题区域显示项目名。

![待合入](scope-merge.png)
![需要你](scope-attention.png)

**右上角看整个 Space，项目标题旁看当前范围。** 复用两行现有空间，保留三列。切换项目时只有看板和指标跟着变。打开会话后，右上角仍能切换到其他项目的待办。

| 位置 | 默认内容 | 点击后 |
| --- | --- | --- |
| 顶栏合并图标 | 蓝色数量，按已完成且仍有改动待处理的 Topic 去重 | 展开跨项目列表，点题目打开该 Topic 最近完成的会话。已合入默认折叠 |
| 顶栏铃铛 | 橙色数量，按待审批、待回复请求和异常任务计数 | 点请求定位到对应会话的审批或问题，异常项直接打开会话 |
| 看板标题右侧的指标 | 今日 Token、输出速度，弱化颜色和边框 | 点用量看统计，滑杆调整可见指标，可选工作中和已完成数量 |

顶栏的合并图标、铃铛、Cala Bot 和工具共用悬停提示。打开通知后隐藏提示。

两个面板互斥，点空白处或 Esc 收起。打开不清零，解决后移除。没有待办时保留入口、隐藏数字，面板显示空状态。检查中显示省略号，核验失败保留待核实项，断线保留缓存提示。指标不可用显示短横线。指标设置不控制通知。宽度不足优先收起可选指标，保留全局入口。

手机沿用「需要你」的两个分区，铃铛只计需介入事项。桌面与手机按同一份请求计数。看板列头仍数 Topic，同一 Topic 可有多条请求。

## 数据与范围

复用现有 [快照](../../../api.md)、工作区用量和 [Git 状态](../delivery/README.md)。通知按当前 Space 汇总，排除归档，按带执行机标记的任务 ID 和请求 ID 去重，失败和中断按任务去重。桌面与手机共用跨项目请求列表。无需增加已读状态或通知历史。两图为独立场景示意，数字为示例。实际卡片保留已有内容。

## 实现验收

[桌面顶栏](implemented-toolbar.png) · [跨项目审批](implemented-attention.png) · [长项目名](implemented-compact.png) · [深色指标设置](implemented-metrics-dark.png) · [清空通知](implemented-empty-dark.png) · [手机](implemented-phone.png)

执行 `node scripts/smoke_merge_queue.cjs`。两个本地 Core 经配对互通，Electron 和手机尺寸的 Chrome 连接同一个控制端。测试使用临时仓库和测试 Agent，另一个 Space 的审批不进入当前列表。切到空项目后检查项目指标和两项通知的范围，点击远端审批，关闭后焦点回到铃铛。继续验证最后一条审批处理后合入计数独立保留。

<details>
<summary>内置 imagegen 出图提示词</summary>

~~~text
Edit the provided Cala desktop app screenshot into a high fidelity design proposal. Deliver a very wide landscape close-up of just the TOP part of the app at retina resolution. Show the FULL WIDTH, including original sidebar and just the first row of cards. Crop away everything below the first row. One real product screen, no presentation background, no explanatory text. Keep Cala's original crisp native Chinese system type, ice blue glass window, logo, spacing and three kanban columns exactly. The point of this design is two distinct existing horizontal rows with different roles. REMOVE the open white popover entirely. All menus are closed.
ROW 1, top global toolbar with ice blue background: Preserve the Cala logo, sidebar toggle, and white search field '前往或开始任务…' ⌘K. REMOVE the old combined metrics capsule. At far right, with generous negative space after search, show ONLY two beautifully aligned separate lightweight action buttons. First: thin git-merge icon, text '待合入', small muted blue circular count '2'. A 14px gap. Second: outline bell icon, text '需要你', small amber circular count '1'. Both use dark slate ink. Very subtle white translucent button fills with 9px corner radii. No dropdown arrows. No statistics, no settings in this top row.
ROW 2 immediately beneath, INSIDE the existing white board, with '所有项目' bold left. Put small, quiet, borderless gray-blue telemetry on the SAME horizontal baseline to the far RIGHT of this title, like a refined macOS status line. In this order: thin layers icon + '今日 128K', subtle thin vertical hairline, small speedometer icon + '42 tok/s', then an unboxed sliders icon, generous gap and existing ellipsis menu. Do not place any colored badges here. No extra row.
Below that preserve the three column headers '需要你' 1 in soft warm grey, '工作中' 1 in cool blue gray, '已完成' 3 in seafoam. First card in each column shows real Chinese work: '任务排队' with amber shield request '确认执行测试', '优化工作区搜索' with Codex, '会话终端' with git status '待合入 main'. Do not show Fixture. Elegant, spare, polished and close to the source. No arrows, no outside captions, no marketing, no glow, no watermarks. Keep glyphs sharp and all Chinese legible.

Use the attached image as the approved style reference for a high fidelity Cala macOS interaction mock-up. Present exactly two side-by-side equal-sized CLOSE-UP crops of the same upper right global toolbar, showing two different independent moments, with a thin white vertical gutter between them. Landscape 1.85:1, no outside labels, no illustrations. In each crop, show the two small top buttons from the reference, aligned at top right, on an ice blue background and a small sliver of the kanban behind the menu. The first button has a thin git merge icon and '待合入' with pale blue circular count 2, the second button has a thin bell icon and '需要你' with amber circular count 1. The two panels below are white rounded corner macOS popovers with fine outlines and subtle shadow, clean, spacious, meticulous Chinese native typography and Lucide icons, very legible.
LEFT CROP: highlight only '待合入' in very light blue. Open a single white popover directly below it. Header '待合入 · 全部项目'. Thin line. First row, bold '会话终端', small muted second line 'Cala · Mac mini', on the right a git branch icon and '待合入 main'. Second row '移动端配色', muted 'Cala · Mac mini', on right a pencil icon and '未提交'. Thin horizontal rule at the bottom, quiet disclosure row '已合入 · 1' with a chevron down at the right.
RIGHT CROP: highlight only '需要你' in very light amber. Open a single white popover directly below it. Header '需要你 · 全部项目'. Thin line. One single approval request row with an amber outlined shield icon on left, black bold title '确认执行测试', second line in muted gray 'Website · 任务排队', at right a soft amber text badge '待审批' and right arrow. This right popover is intentionally naturally shorter than the left. No buttons for approving, dismissing or reading. Show a quiet soft focus fragment of the actual reference kanban underneath.
Keep the two views identical in scale and margins. Show no extra headings, text, badges, monitors, or captions. Focus on the dropdown menus. Preserve exact Chinese text.
~~~

</details>
