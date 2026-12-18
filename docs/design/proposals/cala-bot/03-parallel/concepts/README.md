# 设计参考与初稿

[OpenAI 双任务教学示例](https://developers.openai.com/training/walkthroughs/dots/work-and-codex)的「Ask your dot to review the results」展示了一条回复下的两个任务入口，旁边有最近活动和产物。[Dots 介绍](https://openai.com/index/introducing-dots/)介绍了用户在多项工作期间继续委托的体验。此处参考公开交互，未对其内部实现作假设。

沿用 [Cala 工作区](../../02-activation/workspace.png)的海鹦、Quiet Tide 配色、单一对话和动态栏。进度和结果之间的双向定位、窄屏留一行进度、单项补充及停止是 Cala 的设计提案。

[内置 imagegen 初稿](first.png)探索构图。初稿把第二个任务的进度停在查找阶段，结果却已经出现。[评审稿](../README.md)修正了状态与时间顺序，按现有海鹦矢量图、字标、图标和工作区尺寸重排。以评审稿为准。

## 初稿提示词

参考图为 [02 工作区](../../02-activation/workspace.png)。

```text
Use case: ui-mockup. Edit the attached Cala desktop screenshot to design ONE realistic Chinese productivity app screenshot at 1440x900, straight on, full bleed. The intent is one continuous conversation about THREE tasks in parallel, like a Dot in ChatGPT. Reference 1 is the exact UI kit. Preserve the whole left project navigator, top search, black feather puffin mascot, counters, header with wave, active 动态 tab and bottom white composer. Same pale airy winter blue, deep ink, teal controls, Chinese PingFang SC and familiar spacing. Keep the developer-product feel, graceful, calm, great hierarchy; no design sheet or explanations.

Replace the chat history and contents of the right activity column. Chat column simply alternates three normal compact right aligned pale-blue user bubbles with left aligned assistant responses, as a natural conversation. Bot responses use the same tiny black and white puffin avatar with orange beak. Under each user message use a single slender, dynamic, natural-width outlined task link in the chat (inspired by the tiny task chips in ChatGPT Dots), with a small partial circular blue progress indicator at left, task name, tiny live status, chevron. Do NOT show numbered tasks, stepper, stacked cards, tool logs or kanban. Final asynchronous results are readable even if other requests intervened, with a very small muted reply arrow and original task name above a message.
Top to bottom exact Chinese content: User '把 Tide 这周的改动整理成一页 PDF。' Bot inline live chip 'Tide 周报   已整理 6/9 条改动'. User '顺便找一下最新版登录页设计稿。' Bot chip '登录页设计稿   查看历史交付'. User '再跑一遍 Orbit 的订单回归。' Bot chip 'Orbit 订单回归   准备测试环境'. Now the SECOND task finishes first, one new incoming reply from puffin quoting '登录页设计稿' and reading '找到了，最新一版用邮箱验证码登录。' Attach the small existing login screen design thumbnail '登录页设计.png' with micro caption 'Tide · 昨天 14:26'. Input has editable new draft '周报里只放已合入的改动。', enabled round teal send arrow. No other assistant bubbles, no spinner on send. Right hand 动态 shows two light single-line ongoing items 'Tide 周报', 'Orbit 订单回归' with the corresponding status, under '进行中 2', then 最近交付 with two thumbnail previews from the reference and scheduled times like the reference. Messaging is the focus, not a dashboard. Do not repeat the completed item as still running. Ensure no misspelled text, no English filler or floating labels, no decorative assets besides the original ones.
```
