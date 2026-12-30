# Session · 侧边聊天

![桌面并排，手机切换](split.png)

在已打开的 Session 输入 `/side`，直接进入侧边聊天。输入 `/side 问题`，打开并发送问题。参考 [Codex 侧边聊天动线](https://developers.openai.com/blog/mastering-codex-remote-for-engineering)，沿用 Cala 的会话补全和分栏。

| 场景 | 操作与结果 |
| --- | --- |
| 展开桌面 | 从会话工具区的「＋」或 `/side` 打开同一个侧边聊天标签。直接点左侧输入框就能继续指挥主任务。分隔线可拖动。 |
| 手机 | 手机可从「⋯」直接打开。顶部「主聊天」「侧边聊天」一次切换。切换保留各自的草稿和阅读位置。 |
| 阅读文件或使用终端 | 右栏切换内容，保留侧边聊天。再打开侧边聊天时保留工具状态。 |
| 连续追问 | 主聊天继续运行。侧边聊天独立滚动，发送立即显示问题，等待时可单独停止，失败保留问题并在原处重试。 |
| 收起或关闭 | 收起、关闭标签或离开会话都保留对话和草稿，后台继续回答。 |

界面名称与 ChatGPT 桌面端一致，使用「主聊天」和「侧边聊天」。主输入框沿用现有控件。图中侧边聊天输入栏的附件、模型选择和麦克风仅为示意。侧边聊天使用当前会话的 Agent 和模型，支持文字问答。主聊天和侧边聊天的消息下方都显示时间。复制用户原文时，桌面悬停或用键盘聚焦复制按钮，手机长按气泡后选「复制」。Agent 回复底部常驻整条复制按钮，手机长按正文可用系统选区复制片段。复制保留 Markdown，去除 Core 添加的附件路径。

命令在回复、追加指令和排队之前识别。每次提问通过 [Core 侧边聊天接口](../../../api.md#session-side-chat) 发送。侧边聊天不生成看板任务，不将问答追加到主聊天，不影响其审批、发送队列或停止操作。任务所在的 Core 按会话保存已完成的问答。桌面和手机从同一执行机读取历史，各自在本机保存输入草稿。刷新时尚未回答的问题会恢复为草稿。

<details>
<summary>内置 imagegen 制图提示</summary>

Use case: ui-mockup. Two high-fidelity flat screenshots on one landscape 2:1 canvas. Rework the attached Cala expanded app screenshot (first reference) and mobile chat screenshot (second reference) into a responsive side-chat review. Keep the first reference's existing tiny line icons, slim app rail with sunrise island, muted cool almost-white periwinkle backgrounds, tinted white cards, subtle seams, compact system PingFang, clean quiet Apple macOS native look. No marketing titles, footnotes, frames, device bezels, decorative illustrations or letters outside UI. The left screenshot is a wide desktop application filling 72% width of the canvas, the right one is the phone app occupying the other 28%, separated by a clean 16pt gap. Both exactly the same height.
DESKTOP: one unified session header like first screenshot above BOTH panes. Title “修复重复发送”, breadcrumb “Cala / 消息队列”, on right green dot “运行中” and thin panel icon. Under header split the remaining desktop into TWO parallel independent chat columns, 56% main conversation on left, 44% side conversation on right with a thin draggable divider between. Replace the markdown editor in first reference entirely. Both have visible bottom input bars simultaneously, exactly baseline aligned. Each pane is a full height surface, NO floating sheets. LEFT: title row a chat outline icon and “主会话”. Right-aligned small bubble “检查断线重连后重复发送的问题”. Left aligned white rounded response with tiny neutral gray Codex knot avatar and 'Codex', then “我复现了问题，正在检查重试逻辑。” Small row “运行测试  …” with a spinner below. Leave breathing room. Bottom left white rounded multi-line composer contains draft “再测一下弱网环境” with small paperclip and Codex dropdown on lower left, mic and send button at lower right. RIGHT SIDE: header tiny branch icon “临时侧聊” with a minus and X icons on far right. Right-aligned bubble “为什么会重复发送？” Reply from Codex “请求已经送达，但回执丢了。重连后，客户端又发了一次。” Bottom right white rounded input containing “怎么验证？” and caret at end, dark blue-grey send-up arrow. Both inputs very clear. Make main and side conversations unmistakably different. Crisp, compact typography.
PHONE: same session title “修复重复发送”, back chevron at far left, ellipsis at right. Second line folder icon “Cala / 消息队列” and dot “运行中”. Just below header, one wide iOS-style segmented control with two clearly readable options “主会话” on left unselected grey, “临时侧聊” on right selected raised white with branch icon, outside segmented control a small X to the right. Only show the side conversation underneath, with exact same Q and A and draft as desktop RIGHT column. Full-width input at bottom, no keyboard. Absolutely no extra labels or dummy text. Avoid oversized font, gradients, bold blue colors, orange star icons and redundant navigation.

</details>
