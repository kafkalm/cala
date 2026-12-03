# Session 工具区显隐 · 待确认

## 问题

SessionPage 当前只维护 expanded，展开即显示 SessionTools，没有独立的工具区显隐状态。工具页缺少关闭文件标签入口，隐藏工具区与缩小 Session 混在一起。

## 参考与取舍

- Codex 官方命令说明区分聊天/标签切换、分屏/隐藏标签、全视图切换：https://learn.chatgpt.com/docs/reference/commands 。采用独立布局动作，不把隐藏等同于关闭。
- Orca 源码快照 4f4bcfaa7b18761bd266988123561dd2da98ee4d 的 NativeChatPaneMenuItems 区分 Split、Expand/Collapse Pane、Close Pane：https://github.com/stablyai/orca/blob/4f4bcfaa7b18761bd266988123561dd2da98ee4d/src/renderer/src/components/native-chat/pane/actions/NativeChatPaneMenuItems.tsx 。参考其动作语义，不照搬完整终端分屏系统。

## 动线

1. Session 右上角常驻面板显隐图标，与 Session 展开/收回图标并列，32px 点击区域、16px 图标。tooltip 为显示工具区/收起工具区，aria-pressed 表达状态。
2. 点击收起：聊天使用可用区域，工具区与分隔条隐藏；保持当前文件、浏览器导航、滚动、表单输入和分割比例。收起不销毁浏览器、不刷新页面。
3. 同一位置点击恢复：恢复原工具页和比例。点击聊天中的文件也打开工具区并定位文件。
4. 文件标签 × 只关闭该文件，和工具区显隐、Session 关闭分开。普通 Markdown 查看入口与打开的 Markdown 文件避免重复占位。
5. 缩小 Session 暂时隐藏工具区；再次展开沿用此前显隐选择。首次展开默认聊天；主动打开文件/浏览器时显示分屏。
6. 工具区隐藏时没有透明占位，也不能拦截键盘、鼠标或保留可见原生浏览器。原生浏览器隐藏显示走已有生命周期控制，不重建网页。

## 验收

- 全局 sidebar、header、Kanban 尺寸不随工具区显隐变化。
- 窄窗、长文件名：标签可横向滚动/省略，显隐与缩放按钮固定、不挤出窗口。
- 开关前后保留聊天滚动和草稿；浏览器 URL、历史和文件滚动不丢。
- 动画约 180ms，避免逐帧改变正文宽度导致文字反复换行；尊重 reduced-motion。
- 视觉沿用现有玻璃材质，正文清晰，按钮位置及 Padding 在两种状态相同。
- 设计确认后再实现，桌面和 Web 共享组件，并实测原生浏览器隐藏和恢复。
