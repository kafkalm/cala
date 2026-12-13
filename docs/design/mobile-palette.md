# 移动端色板

适用于手机浏览器、iOS 和 Duo 展开屏。原生应用从 UIKit 读取当前设备的浅色和深色语义色，手机浏览器用同一组角色的回退色。桌面沿用已有主题。

| 用途 | 浅色基色 | 深色基色 | 使用范围 |
| --- | --- | --- | --- |
| 画布 / 卡片 | `#F2F2F7` / `#FFFFFF` | `#000000` / `#1C1C1E` | 工作区、看板、会话 |
| 暖橙 | `#FF9500` | `#FF9F0A` | 需要你、审核、回答、选项与提交 |
| 蓝 | `#007AFF` | `#0A84FF` | 工作中、发送、运行、重试、保存 |
| 绿 | `#34C759` | `#30D158` | 已完成、在线、已开启 |
| 红 | `#FF3B30` | `#FF453A` | 拒绝、失败、停止、正在录音 |
| 中性 | 深字浅底 | 浅字深底 | 返回、工具、附件、取消、未启用的麦克风 |

## 按钮和状态

| Duo 模拟器 · 浅色审批 | 手机浏览器 · 深色审批 | 手机浏览器 · 深色问答 |
| --- | --- | --- |
| ![浅色审批](proposals/duo-outer-navigation/session-approval-light.png) | ![深色审批](proposals/duo-outer-navigation/session-approval-dark.png) | ![深色问答](proposals/duo-outer-navigation/session-question-dark.png) |

- 有色底取 12% 基色与卡片混合。文字与图标混入系统正文色，浅色加深、深色提亮。激活时加深同色底，禁用时退到中性填充。
- 待处理请求从列表、看板到 Session 用同一对暖橙前景和底色。审批用暖橙填充突出允许，拒绝用红字和细描边。问答只突出可用的提交。请求出现时，输入栏的普通发送退为中性，避免两个主色争夺注意力。
- 移动端审批按钮等宽并排，间距 10px，触控高度至少 44px。空间不足时分行。提交时在原按钮内显示同色进度图标并锁定选项，失败后恢复操作。
- 完整展示 Agent 明确提供的审批选项，保留原顺序。只有 Cala 自行补充的 Cancel 在已有拒绝和停止入口时才会收起。拒绝只针对当前请求，停止中断当前轮次。保留服务端提供的授权范围、标签和操作 ID。
- 审批与问答按钮不使用玻璃、高光或投影。按下时加深底色，禁用时退为中性灰。会话标题保持单行，超出可用宽度时在末尾显示省略号。
- [会话输入区](proposals/duo-outer-navigation/session-composer-attachments.png)使用单层卡片，文字随输入向上扩展。附件、模型和上下文靠左，语音、停止和发送靠右。小屏优先收起模型的附加信息，完整选项仍能从模型菜单查看。
- 移动端发送按钮统一用向上箭头。无障碍名称保留当前操作的含义，区分发送、补充指令和排队。
- 附件、工具和麦克风保留中性图标，停止只将图标着红。所有状态保留文字或形状提示。开启增强对比度时，用系统正文色保证可读性。
- 颜色统一维护在 [移动端 CSS](../../desktop/src/features/spaces/ios.css)，原生颜色由 [UIKit](../../ios/Cala/App.swift) 提供。

## 授权范围

手机浏览器连接隔离 Core，使用仓库里的协议测试程序。选项由本次请求决定。

| [Claude 项目规则](proposals/duo-outer-navigation/session-approval-claude.png) | [ACP 记住选择](proposals/duo-outer-navigation/session-approval-acp.png) | [Codex 本轮与会话](proposals/duo-outer-navigation/session-approval-codex.png) |
| --- | --- | --- |
| ![Claude](proposals/duo-outer-navigation/session-approval-claude.png) | ![ACP](proposals/duo-outer-navigation/session-approval-acp.png) | ![Codex](proposals/duo-outer-navigation/session-approval-codex.png) |

## 设计参考

- [ChatGPT 内嵌卡片指南](https://developers.openai.com/plugins/concepts/ui-guidelines)与[官方示例](https://developers.openai.com/images/apps-sdk/inline_card_layout.png)建议集中突出一个主操作。Cala 用浅暖橙填充标出允许。
- [T3 Code 移动端审批组件](https://github.com/pingdotgg/t3code/blob/38bf07b48706076ac2138b0cb508312acc2feb15/apps/mobile/src/features/threads/PendingApprovalCard.tsx)按操作区分主次和拒绝，按钮逐行占满宽度。Cala 常见审批只有两个选择，横向并排可以给命令详情留出更多空间。
