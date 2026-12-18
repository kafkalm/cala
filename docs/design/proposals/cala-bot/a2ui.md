# 让 Codex 问一个问题，再接着做

[设计总览](README.md) · [CLI 命令](cli.md) · [界面消息示例](choice.jsonl) · [交互契约](contracts.md)

**用户说「在 Tide 开个登录页 Topic，先让我选登录方式」。** 管家给出两个选项。用户在手机选了邮箱验证码，原来那位管家拿到选择后才开 Topic。以后能看到当时还有哪些选项，最后选了哪个。

## 其他产品怎样做

| 产品 | 用户看到和做的事 | 对 Cala 的启发 |
| --- | --- | --- |
| [Jira 追问卡实图](https://a2ui.org/docs-assets/build-with-a2ui--jira-follow-up.1451f432.webp) | 在工作项内回答 Agent 还要写多少个测试用例，可选已有答案或自填。[A2UI 官方案例](https://a2ui.org/built-with-a2ui/) | 把待回答的问题留在原任务和管家历史里，两处引用同一条记录 |
| [Gemini Notebook 选项与预览实图](https://a2ui.org/docs-assets/build-with-a2ui--gemini-notebook-slides.135b616d.webp) | 先选演示稿类型和重点，再核对样式等设置，之后生成。[A2UI 官方案例](https://a2ui.org/built-with-a2ui/) | 多项设置可以合成一张卡，用户改好一次提交 |
| [Gemini Enterprise](https://cloud.google.com/blog/topics/developers-practitioners/guide-to-gemini-enterprise-and-a2ui-integration) | Agent 描述要显示的控件。客户端按目录渲染，用户提交后把选择编码成 JSON，作为下一轮输入 | 用户可以晚点答，原来的 CLI 命令不需要一直运行 |

**还有另一种接法。** [Codex App Server](https://learn.chatgpt.com/docs/app-server) 有实验性的 `item/tool/requestUserInput`。[Claude Agent SDK](https://code.claude.com/docs/en/agent-sdk/user-input) 有 `AskUserQuestion` 回调。它们可以把答案交回正在等待的工具。这里比较的是等待方式，不能由此推断产品使用了 A2UI。

## 哪一段属于 A2UI

[协议概览](https://a2ui.org/concepts/overview/)定义了怎样描述组件、绑定数据、更新画面。[动作协议](https://a2ui.org/concepts/actions-and-functions/)允许点击产生 `action` 事件，也可在客户端直接处理操作。进程如何启动、问题存在哪里、哪一轮接收答案则由应用决定。

## 由会话生成组件

[官方推理格式](https://a2ui.org/concepts/inference-formats/)允许模型输出紧凑的 Express 或 JSON。[官方 Agent SDK](https://a2ui.org/reference/renderers/)负责把模型输出编译、校验成协议消息。Cala 在 Rust Core 内实现所用的 Express 子集，桌面和手机只渲染已登记的组件。

一条指令可以组合三类操作。

- 操作工作区时，Agent 通过原生 Shell 执行 `cala`，拿到项目、Topic 和进度等业务结果。
- 操作当前窗口时，Agent 调用 [Frontend Tools](implementation/README.md#frontend-tools)，在同一轮内收到执行结果。
- 需要用户做决定时，Agent 在最终回复中给出界面描述。Core 保存问题，前端展示表单。用户提交后，通过同一会话把选择交给 Agent。

### 只展示

```text
<a2ui>
root = Column([Text("正在处理登录页"), TaskProgress("实际 Task ID")])
</a2ui>
```

### 需要选择

```text
<a2ui>
root = Column([
  TopicPreview("Tide / 登录页"),
  Question("首版用哪种登录方式？", ["邮箱验证码", "手机验证码"]),
  Button("开始执行")
])
</a2ui>
```

Core 从问题组件判断是否等待用户。选项可用字符串或带 `id`、`label` 的对象。单选、多选和文字输入复用现有 Session 表单和答复校验。按钮只提交选择，后续业务动作由原 Agent 根据用户的委托执行。

### 组合多个输入

```text
<a2ui>
root = Column([
  ProjectPicker("项目"),
  AgentPicker("Agent"),
  TopicPreview("登录页"),
  Question("范围", ["登录", "注册"], mode="multiple"),
  Button("开始执行")
])
</a2ui>
```

`ProjectPicker` 和 `AgentPicker` 由宿主填充真实选项并合成一个 RequestForm。只有提交才会开始下一轮。用户可以在另一台配对设备继续，回看时显示原选项及已采用的选择。

### 定位

```text
<a2ui>ObjectLink(taskId="实际 Task ID",requestId="原提问 ID")</a2ui>
```

用户点击链接后定位。若用户要求立即打开，Agent 调用 `client_reveal`，传入 `task` 和可选的 `request`。Core 核对对象关系，发起窗口回报实际位置。审批和私密问题仍由原 Session 处理。

[实际数据流、接口和截图](implementation/README.md) · [组件目录](catalog.json) · [协议生命周期示例](choice.jsonl)
