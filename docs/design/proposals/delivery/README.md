# 已完成与未合入

「已完成」表示一个 Topic 的所有会话都已执行完毕。「已合入」表示该 Topic 的最新提交已进入目标分支，工作目录也没有新的改动。看板仍保留三列。

![三列总数靠右，未合入筛选在已完成总数左侧](unmerged.png)

[筛选中](unmerged-selected.png) · [iOS 页面](unmerged-mobile.png)

- **动态**　未读下方默认展开「未合入」，覆盖当前空间所有项目。标为已读后仍可查询。展开「已合入」查看已核实的结果。
- **看板**　点「已完成」总数左侧的「未合入」，只看当前范围内未提交、未推送和未合入的 Topic。再点一次恢复全部和原滚动位置。手机上可点「全部」返回。
- **会话**　点击列表项进入最近完成的会话。桌面侧栏按[方案 B](session-status.png)在标题右侧并排显示会话和 Git 状态。手机把状态放在项目名右侧，会话内容区不足 350px 时省略短提交号。一个 Topic 下的多个会话只算一次。
- **继续修改**　只追问时保留原有合入状态。新增改动后更新卡片，执行结束后重新计入未合入。

[桌面看板](desktop.png) · [手机列表](phone.png) · [桌面会话](session.png) · [手机会话](mobile-session.png) · [未提交状态实测](session-dirty.png)

桌面会话窗口的[长标题保持单行](title-default.png)，超出可用空间时末尾渐隐。[悬停或键盘聚焦显示全文](title-hover.png)，两个状态标签保持原位。触屏用省略号标记截断位置。

纯讨论没有代码变化，省略 Git 标记。核验失败时保留「待核实」。优先检查目标分支的提交历史，提交被改写时再核对实际改动。无法确认等效时保留未合入。详见 [API](../../../api.md)。

## 验收

构建 Core 和桌面端后运行 `node scripts/smoke_merge_queue.cjs`。脚本用临时 Git 仓库、测试 Agent、真实 Core、Electron 和配对的手机尺寸 Chrome 验证计数、跳转、提交、合并、推送和再次修改。

[初稿](board-v1.md)和[第二版讨论稿](inbox-v2.md)仅保留设计演变记录。

<details>
<summary>标题对比稿 · 内置 imagegen 提示词</summary>

```text
Use case ui-mockup. Make a compact WIDE LANDSCAPE 2.5:1 comparison design sheet showing TWO equal-sized crisp desktop Cala chat sidebar header crops next to one another, exactingly aligned. The input is a style reference. Chinese UI design, same light icy blue-white background as screenshot, precise macOS typography. No red rectangles, no device frame, no rounded fake cards. ONLY show the header region of each comparison and a tiny hint of top edge of first chat bubble. Crop away the rest of the conversation entirely, no big blank space. Label each comparison OUTSIDE the UI in small gray text: “A” and “B”. Panels are about 410 CSS pixels wide each. Keep slim upper toolbar row in each: X icon, muted text “SDK 无代码变更的方案讨论 0” at 12px, terminal, expand icons. Below this toolbar, the chat title at left “hello” is a dominant near-black 19px semibold large heading with breathing room. Status text is MUCH smaller 12px. Keep original neutral pale white surface.
LEFT panel A: title “hello” isolated full width. Below it a little vertical space then one distinct full-width 32px very light cool gray tinted inset status bar with tiny 6px corner radius. Within the faint bar, left to right: green dot, neutral gray regular text “会话已完成”, short vertical subtle divider line, small amber outline Git branch icon, neutral gray text “代码未提交”. Cleanly align the beginning of this bar with the start of “hello”. Status row visibly separated from title.
RIGHT panel B: keep SAME toolbar. Second row has the heading “hello” left, to its far right on the SAME horizontal centerline a compact pale mint flat status chip with tiny green dot and green text “会话已完成”, then a compact pale cream status chip with a small branch icon and muted ochre text “代码未提交”, 6px gap. Both chips 12px small type radius 6px, subtle, no shadows. Absolutely no third row under this title.
Typography and scale identical for A/B. Hairline border under header. No paragraphs, no legends, no explanatory words, no red marks, no huge padding and NO duplicate titles or extra statuses.
```

</details>
