# Session 如何选择模型服务

调研范围为 API Key、自定义 Base URL、中转商和订阅账号。本文记录选型时的对照。已实现的连接类型、继承规则与调用示例见 [API 文档](../api.md#model-providers)。

## 调研时的基线

在 78957eb，Session 的 provider 选择执行 CLI。Codex 可以选择执行机上的登录账号，独立账号通过 CODEX_HOME 隔离。Project 可以设默认账号；开启自动切换后，遇到额度耗尽，只有登录类型为 ChatGPT 且能提供当前模型的候选账号才参与接续。其余 CLI 仍使用各自的配置。API 未提供跨 CLI 的具名模型服务连接。直接配置某个 CLI 仍可能可用，但 Cala 无法显示、选择和维护这份配置。[账号](../../crates/cala-core/src/agents/accounts.rs) · [候选模型检查](../../crates/cala-core/src/agents/models.rs) · [Session 配置](../../crates/cala-core/src/task/config.rs)

## 同类产品的实现

| 项目 | 用户保存什么 | 何时决定请求发往哪里 |
| --- | --- | --- |
| Orca · 4f4bcfa | 默认 CLI 登录及独立 Claude/Codex 订阅账号。Codex 用独立 home；主机上的每个 Agent 还可单独编辑环境变量，如 Claude 的 Key 和 Base URL。部分其他 Agent 有专用 Key 接入。未发现为同一个 Agent 保存多组具名自定义 API 端点的通用入口。 | 启动或切换 Agent 时选择账号环境。额度窗口单独查询。[环境变量编辑器](https://github.com/stablyai/orca/blob/4f4bcfaa7b18761bd266988123561dd2da98ee4d/src/renderer/src/components/settings/agents/launch/HostAgentEnvironmentEditor.tsx#L69-L106) · [账号切换](https://github.com/stablyai/orca/blob/4f4bcfaa7b18761bd266988123561dd2da98ee4d/docs/site/content/docs/agents/codex-hot-swap.mdx) · [Claude 环境](https://github.com/stablyai/orca/blob/4f4bcfaa7b18761bd266988123561dd2da98ee4d/src/main/claude/structured/launch/claude-structured-launch-resolution.ts#L138-L157) |
| T3 Code · 7985efc | 同一种 CLI 可有多个 provider instance。每个实例有名称、环境变量、驱动配置和秘密引用。可以同时保留 Claude 订阅和 OpenRouter。Codex 托管 ChatGPT 登录刻意移除可能覆盖登录的 API 环境变量。 | Thread 选 instance ID，服务端据此创建运行环境，再由 CLI 访问服务商。[实例模型](https://github.com/pingdotgg/t3code/blob/7985efcbe7a7ec4b8823be257934037f5279c682/packages/contracts/src/providerInstance.ts#L78-L87) · [Claude 配置示例](https://github.com/pingdotgg/t3code/blob/7985efcbe7a7ec4b8823be257934037f5279c682/docs/user/providers-claude.md#L45-L56) · [Codex 托管环境](https://github.com/pingdotgg/t3code/blob/7985efcbe7a7ec4b8823be257934037f5279c682/apps/server/src/provider/CodexManagedRuntime.ts#L118-L138) |
| Paseo · af36a85 | 一个自定义 Provider 可以继承现有 Agent，并拥有独立名称、环境变量与模型列表。同一个 Claude 可以有工作、个人两套凭据。 | 新会话按所选配置启动 Agent。[自定义 Provider 与多 Profile](https://github.com/getpaseo/paseo/blob/af36a85a8f1a455659827f88356a0e70068809ed/public-docs/custom-providers.md#multiple-profiles) |
| Magpie · 65de078 | 上游服务、不同协议的端点、多个 Key、套餐账号，以及可选路由组。API Key 也能代表固定套餐，例如 GLM Coding Plan；认证方式和计费方式是两件事。 | CLI 调本地网关，网关在模型请求路径中执行协议转换、选择账号和故障切换。配置覆盖范围比单个 Session 更广。[官方架构](https://github.com/yetone/magpie/blob/65de078517ce475978e73de62d3d447907aaca77/README.zh-CN.md#L79-L105) · [连接模型](https://github.com/yetone/magpie/blob/65de078517ce475978e73de62d3d447907aaca77/internal/provider/provider.go#L51-L121) · [计费分类](https://github.com/yetone/magpie/blob/65de078517ce475978e73de62d3d447907aaca77/internal/provider/billing.go#L59-L99) |

## 建议的改动范围

采用 T3 的实例粒度。用户从 Settings → Providers（模型服务商）进入，在所选执行机上添加、验证和管理连接。多个 Project 可以复用同一条连接。连接可以起名「公司 Claude 网关」，内容为适用的 CLI、其支持的协议、端点和凭据引用。Project 设默认，Session 可覆盖；前端、飞书和远端设备只提交连接 ID。把现有 Codex account 作为已有连接兼容，避免重复登录或破坏旧 Task。可沿用当前在下轮生效的规则；改端点或身份时按已有跨账号交接处理，保留逻辑 Session 和历史。

要共用同一个连接解析入口的地方有三个：启动或恢复 Agent、获取该连接的模型列表、Radar 复用 Project 配置做分析。Orchestrator 和派发的 Task 应分别继承各自的选择。模型列表获取不到时可接收用户输入的模型 ID。余额和剩余配额只有服务商提供相应数据时才能展示。适配器不要让继承的 Key 覆盖用户选中的登录身份，也不要把官方订阅凭据发给另一个端点。[当前执行](../../crates/cala-core/src/runtime/session.rs) · [模型目录](../../crates/cala-core/src/api/tasks.rs) · [Radar](../../crates/cala-core/src/radar/analyze.rs)

直接连接的前提是上游实现了 CLI 所需协议与功能。建议首版优先支持 Claude Messages、Codex 所需的 Responses 接口及原生登录。若用户已有 Magpie，其兼容端点可像普通网关一样配置，执行机必须能访问该地址。若希望 Cala 自己把任意订阅转换给任意 CLI，或在流式请求中跨商接管，就要引入网关和请求级路由，另行评估。[Claude 网关文档](https://code.claude.com/docs/en/llm-gateway) · [Codex 配置](https://developers.openai.com/codex/config-reference/)
