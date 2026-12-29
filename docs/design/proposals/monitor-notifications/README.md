# Cala 顶栏和看板指标

## 动态

[桌面深色](activity-dark.png) · [桌面浅色](activity-light.png) · [iOS](activity-ios.png)

铃铛汇总当前 Space 中所有项目和执行机的未归档会话。切换项目只改变看板和指标。铃铛只统计前两组，同一会话只计一次。Git 分组按 Topic 独立统计，已读操作不影响这些分组。

| 顺序 | 分组 | 显示规则 |
| --- | --- | --- |
| 1 | 需要你 | 点开定位到审批、问题、竞赛选择或异常。处理完当前请求后，同会话的下一条请求接替显示 |
| 2 | 未读 | 打开后看到最新结果才清除蓝点。「全部已读」只作用于本组 |
| 3 | 未合入 | 默认展开，显示已完成且有未提交、未推送或未合入改动的 Topic，点开进入对应工作目录最近完成的会话 |
| 4 | 待核实 | Git 无法确认合入状态时单列 |
| 5 | 已合入 | 默认折叠 |

相邻非空组之间显示单条分割线。桌面任务行共用图标列和标题起点，项目和设备在标题下方，状态靠右。鼠标打开不高亮首项，键盘打开保留焦点环。

看板指标跟随项目筛选，点击用量进入统计，滑杆只控制指标。详见[指标设置](implemented-metrics-dark.png)。

## 验证

运行 `node scripts/smoke_merge_queue.cjs`，使用两个配对的 Core、临时 Git 仓库、Electron、浏览器和 iOS 页面验证分组、合入状态、通知跳转和焦点。运行 `node scripts/smoke_activity.cjs` 验证[已读同步](../../../api.md)。

<details>
<summary>历史双入口设计提示词</summary>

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
