# 模型速度 · 分段单选

![Electron 实测，选中 Ultrafast](desktop.png)

[收起状态](trigger.png) · [桌面深色](desktop-dark.png) · [双档模型](desktop-fast.png) · [iOS 实测](ios.png) · [确认稿](segmented.png)

两端按同一条 Agent 目录显示档位。确认稿中桌面和 iOS 选了不同模型，同一账号选同一模型时可用档位一致。现有模型搜索、推理强度子菜单和权限入口保留。

## 操作

- 在当前模型列表下方、权限上方选速度。点一次即生效，面板保留。悬停其他模型只预览其推理强度，不改变已选模型的速度。切换速度保留推理强度。只有速度可选且没有权限区时，选完强度仍能在同一面板调速度。
- 无额外档位时不显示速度行。只提供 Fast 时显示「标准 / Fast」。本机 GPT-6.2-Sol 还提供 Ultrafast。后续新增档位沿用 Agent 名称和顺序。标签放不下时用一行当前值展开单选列表，保留完整名称。
- 收起后标准档省略图标，Fast 和 Ultrafast 分别显示单闪电和前后叠放的双闪电。其他档位显示原名。读屏报出完整档位，桌面悬停显示 Agent 提供的说明。图标统一跟随文字的中性色，两道闪电之间留出细缝。
- 桌面每段高 30px，方向键切换，Escape 回到模型入口。iOS 用系统语义色，触控区至少 44pt。选中底片平移，文字和模型列表不位移，减少动态效果时直接切换。保留长列表滚动位置。
- 切换模型或来源时，保留仍可用的选择。若不支持原档位则回到该 Agent 默认值。目录加载中或失败时不改写已有选择。发送失败保留选择并就地重试。已提交请求不因悬停或后续编辑改变。

## 参考实证 · 2026-12-26

| 产品 | 查到的做法 | Cala 取舍 |
| --- | --- | --- |
| [Orca 选择器](https://github.com/stablyai/orca/blob/19910eae9c6edb4329adad8a2e9fded1cd76575e/src/renderer/src/components/agent/AgentLaunchEffortColumn.tsx#L175-L222) · [速度菜单](https://github.com/stablyai/orca/blob/19910eae9c6edb4329adad8a2e9fded1cd76575e/src/renderer/src/components/native-chat/session/options/controls/NativeChatSessionSpeedButton.tsx#L35-L95) | 只有 Fast 时可直接切换，多档时打开单选列表，预留最长名称宽度。 | 借用稳定宽度和溢出时的列表。两档也不用开关。 |
| [T3 Code 面板](https://github.com/pingdotgg/t3code/blob/7c2a5c2a38cc6ca3162586cd658c1a08f548a16e/apps/web/src/components/chat/ComposerModelEffort.tsx#L599-L671) · [收起状态](https://github.com/pingdotgg/t3code/blob/7c2a5c2a38cc6ca3162586cd658c1a08f548a16e/apps/web/src/components/chat/ComposerModelEffort.tsx#L151-L173) | 面板底部按能力平铺速度，布尔能力也转为两段，图标区分两种加速。 | 主要参考。常用档位直接点选，省去再次打开菜单。 |
| [Alma 官方截图](https://alma.now/assets/site/desk-herdr-light.webp) · [Herdr 说明](https://alma.now/docs/zh/features/herdr) | 输入框下方用同一入口展示模型和推理强度。公开资料未确认独立速度选项。 | 收起后保持一行，不再加一个按钮。 |

## 能力来源与边界

- [Codex 速度说明](https://developers.openai.com/codex/speed/)。本机 codex-cli 0.177.4 通过稳定协议查询 model/list。GPT-6.3 Astra、6.2 Astra / Sol、6.1 Terra / Sol、6 Astra / Sol / Luna、5.6 Luna 全部返回 priority，只有 6.2 Sol 同时返回 ultrafast。结果限本次登录，不作为白名单。
- Core 使用 serviceTiers 的原始 ID、名称、说明和顺序，另取 defaultServiceTier。旧版从 additionalSpeedTiers 回读。多账号只在展示时合并，相同 ID 的说明与默认档按账号保留。见[目录协议](../../../api.md)。
- [Claude Code](https://code.claude.com/docs/en/fast-mode) 受模型、渠道和组织策略限制。仅在模型声明 supportsFastMode 时提供 Fast。本机 2.1.126 没有返回这项能力。其余 Agent 和自定义 API 暂未确认速度选项，不能靠模型名称猜测。
- 会话、任务、Bot、竞赛和恢复使用同一档位 ID。只有同一来源满足模型、强度、速度才可路由。Codex 的 `serviceTierForTurn` 传档位 ID，显式标准传 `default`，未选择沿用 Agent 配置。

## 默认配置

Agent 设置会一起保存来源、模型、推理强度和速度。项目已指定模型、连接或账号时，优先使用项目配置。其余项目在新建话题、快速创建和新建会话时继承 Agent 默认值。已有会话保留自己的选择。

## 实测

- Electron 和 iPhone 16 Pro 模拟器均连接独立数据目录的真实 Core，读取本机 Codex 目录。桌面检查了浅深色、三档切换、换到双档模型及 Esc 收起。iOS 依次点选 Ultrafast、标准和 Fast，触控区高 45pt。
- 协议集成测试在同一 Codex 测试进程内依次验证 Fast、Ultrafast、显式标准与未指定档位。未发起付费推理，实际延迟和费用未测。
