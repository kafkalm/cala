# Duo 笔记本模式

[会话概念图](session-concept.png)展示上下半屏的分工。图中键盘、对话和审批内容用来说明布局，验收以真实界面为准。

- 内屏部分展开且折痕横向贯穿窗口时，按系统给出的分隔区域布局。完全展开、左右翻书、外屏和普通 iPhone 保持原布局。
- 上屏保留标题和可滚动的会话。下屏操作待处理请求和输入框。每次审批保留请求原有的全部动作和顺序，图中只画了一种两选项请求。
- 输入时给系统键盘留出空间。键盘占满下屏时，输入框随键盘上移，保持发送按钮可点。不要因为姿态改变而自动聚焦、提交、重置输入或丢失阅读位置。
- 验收覆盖进入、退出、旋转到左右折叠、连续开合、长审批内容、多个待处理请求、带附件草稿、软件键盘和外接键盘。

参考 [Apple 分隔区域文档](https://developer.apple.com/documentation/uikit/uiview/reservedregion) 和 [Netflix 的 Tabletop 交互](https://about.netflix.com/en/news/mobile-experience-that-moves-with-you)。

## iOS 27.2 模拟器验收

[审批](tabletop.png) · [问答](question.png) · [输入答案](keyboard.png)

模拟器连接独立 Core。切换 Partially Open、Open，再切回 Partially Open，审批随姿态移入和移出下屏。向右旋转至左右折叠，再次向右旋转回上下折叠，布局恢复。问答中切换软件键盘与外接键盘，展开再折起后保留输入。未提交审批或答案。

在浏览器中使用相同会话页面验证多个待处理请求，测试直接设置原生桥传入的折痕边界。普通浏览器不会根据宽高比自行进入笔记本模式。

## 调整前的验收基线

在 iOS 27.2 Duo 模拟器将设备切换到 Partially Open，旋转至横向折痕，打开独立测试 Core 的待审批会话。[收起键盘](current.png)时审批操作在上屏，输入框在下屏。[弹出软件键盘](current-keyboard.png)后系统键盘占据下屏，输入框被推至上屏，审批卡片在当前滚动位置仅露出顶部。测试没有提交审批。

## 制图记录

使用内置 imagegen 生成，以下是原始提示词。

```text
Create one precise product UI design review image showing two states of the same foldable smartphone side-by-side, life-size and filling the frame. Wide horizontal composition. No text outside the phones, no captions, no arrows between phones. Two identical premium warm silver book-fold phones have been turned sideways and half opened at 113 degrees like tiny laptops in tabletop pose, the hinge runs HORIZONTALLY through the screen, a lightly shaded crease, no physical keyboard, no black gap, only one continuous flexible screen with a very slim black rounded bezel, flat lower half rests on a pale warm gray studio desk. View from straight in front at about 40 degrees above table so both halves of each phone are legible, nearly symmetric foreshortening, subtle surface contact shadows. Each half about 1.42 times as wide as deep. The upper half is an upright display, the lower half is a touch control deck. Full devices in view with a small margin. The product is a subtle light mode iOS coding assistant app. Neutral pale #F2F2F7 background, elegant Apple-like SF typography, compact monospaced English task titles, true black text, system gray metadata, white rounded elements, thin line SF Symbols, no product logo, no brand names or watermark. Render the user interface typography extremely carefully as in a professional mobile product mockup. No photos on the screen.
LEFT PHONE: the session is waiting for review. Upper half contains the conversation only. At top left small circular back chevron, then a single-line semibold title "Review mobile layout", at top right an outlined side panel icon and ellipsis. Underneath small gray project name "Mobile app". A compact trailing user message in pale gray-blue "Check the new layout." Beneath that a left-aligned assistant reply on the pale canvas "The layout is ready. I’ll run the tests." Under the reply a small green checkmark row "2 files changed". Lower half includes a beautiful large white rounded native approval card just below the crease. Small amber outlined diamond next to "Run tests", and monospaced command "npm test". Under that two solid softly rounded pill controls in a single row "Allow once" in dark amber on soft apricot, and "Decline" red on white, hairline red outline. Below the approval card, a white round-cornered message composer, soft gray placeholder "Message", plus icon on left, microphone and a circular up arrow on right. No keyboard on left device.
RIGHT PHONE: same conversation in typing mode. Same header. Upper screen has the user message "Check the new layout." and short assistant response "All tests passed." with a single green check. A white rounded composer pinned just ABOVE the hinge on the upright screen contains the draft "Check dark mode too" with insertion cursor, plus icon to the left and a circular blue send button with a white up arrow to the right. Lower half entirely occupied by a native iOS English QWERTY touch keyboard, neatly spaced individual white rounded keys, gray modifier keys, space bar and return. No other controls on this half. No elements cross the hinge. Hands absent. Keep it clean, realistic, understated, readable, sophisticated.
```
