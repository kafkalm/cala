# Cala 前端体验评审

2026-12-03 · Electron、Web 演示、iOS

本文保留当时的评审结论。此后桌面改用 GPUI，手机使用 iOS App，Web 工作区已移除。当前入口与目录见[前端说明](../../desktop/README.md)。

## 最值得先做的三件事

| 优先级 | 建议 | 用户能感受到什么 |
| --- | --- | --- |
| P1 | 给桌面看板可见的「新建 Topic」入口，恢复窄窗设置导航。 | 第一次打开就知道怎么开始。Cala 与编辑器并排时依然能进入设备、连接和 Providers。 |
| P1 | 把「需要你」的请求和动作提到 Task 标题下。提交后在原处给出回执。 | 打开就知道哪里需要我，进去正好看到要决定的地方，处理完有明确结果。 |
| P1 | 打磨看板、Session 和返回的连续性，用 Quiet Tide 外壳承载过渡。 | 快速切换任务、返回看板、读长会话时，都能接着刚才的位置。 |

![仓库中的中文桌面演示截图](../readme/workspace-zh-CN.png)

仓库截图里的琥珀色已经定位了「需要你」。请求入口仍排在执行机、进度和模型信息之后。先调整顺序，就能让主动作更容易扫到。

## 功能走查

「截图」为仓库已有画面，「源码」为本轮读到的状态路径，「模拟器记录」为仓库已有的验收结果。验收栏是下一轮的通过条件。

| 功能 | 证据与建议 | 怎么验收 |
| --- | --- | --- |
| 首次打开与 Space 切换 | **截图／源码。** 桌面看板只通过 Go To 暴露新建 Topic，移动端在项目里有独立按钮。建议让桌面看板直接复用创建入口，已有项目预选当前项目。全新 Space 露出已有「新建项目」动作。 [桌面顶栏与创建入口](https://github.com/kafkalm/cala/blob/125f72da87f23c471a261d3007d0a620a3b960f6/desktop/src/desktop/spaces/Workspace.tsx) | 新用户可在项目看板直接打开创建表单。空 Space 和已有项目各走一次。 |
| 项目、分组、移动、表单、Emoji | **源码。** 创建表单收集了项目 Emoji，创建接口调用未传递这个字段，导航回到默认图标。沿用已有项目图标存储，让选择立即生效。长名称优先保住状态和动作位。 [创建表单](https://github.com/kafkalm/cala/blob/125f72da87f23c471a261d3007d0a620a3b960f6/desktop/src/desktop/projects/ProjectSetup.tsx) · [保存入口](../../desktop/src/shared/spaces/useWorkspace.tsx) · [导航](https://github.com/kafkalm/cala/blob/125f72da87f23c471a261d3007d0a620a3b960f6/desktop/src/desktop/projects/ProjectNavigation.tsx) | 选图标、提交、重开工作区后仍是所选图标。中文、英文长名下计数和菜单不跳位。 |
| Go To、搜索、归档 | **源码。** 定位固定等待 80 ms，并强制平滑滚动。等目标节点就绪后定位，按系统动效偏好滚动。 [Go To](../../desktop/src/shared/navigation/useGoTo.tsx) · [定位](../../desktop/src/shared/spaces/useWorkspace.tsx) | 搜到其他项目、列表末尾及已归档结果。Enter 一次到达正确对象，减少动态效果时无平滑滚动。 |
| 看板与卡片 | **截图／源码。** 先看清 Topic、正在做什么、需要决定什么。待处理动作提到标题下，设备、Agent、耗时和 token 放进稳定的次级行。 [任务卡片](../../desktop/src/shared/topics/TopicExecutionCard.tsx) | 在 8 张混合状态卡片里，首次使用者能直接指出待处理项并复述具体动作。明暗主题层级一致。 |
| 新建 Topic、加 Task、Agent、附件 | **源码。** 保持项目上下文预选。优先露出任务意图和提交动作，运行配置集中到现有配置区。失败后就地保留文本、选项和可继续用的附件。 [创建](../../desktop/src/shared/topics/TopicCreateDialog.tsx) · [Agent](../../desktop/src/shared/topics/AgentPicker.tsx) · [附件](../../desktop/src/shared/topics/CreationAttachments.tsx) | 用中英文描述创建任务，再走附件失效、上传失败和重试。可以继续使用原输入、Agent 与焦点。 |
| 需要你、失败与恢复、已完成 | **截图／源码。** 保留直达指定请求。对象格式的审批详情目前以原始 JSON 展开。优先显示决策所需的对象和变更，把原文留给展开查看。提交后用现有结果事件或一行回执接替原请求位置。 [请求跳转与响应](../../desktop/src/shared/session/SessionFrame.tsx) · [审批详情](../../desktop/src/shared/session/SessionRequest.tsx) | 审批成功、拒绝、失败重试各走一次。在完整展开前就能复述将批准的事项，提交后仍可读到结果。 |
| Session 开合、展开与返回 | **源码。** 已保存看板滚动并尝试归还焦点。补测卡片移列或打开会话的弹出菜单已经关闭的情况。兼容分支关场结束后才提交关闭，快速打开新任务存在被旧回调关掉的风险。 [滚动保存](../../desktop/src/shared/spaces/useWorkspaceScroll.ts) · [焦点](../../desktop/src/shared/session/SessionFrame.tsx) · [过渡](../../desktop/src/ui/sessionMotion.ts#L8) | 键盘打开、关闭后能接着浏览。关 A 立刻开 B，最终留在 B。展开前后保持阅读位置。 |
| 会话流、历史、日志、Delegation | **源码／模拟器记录。** 保留已读位置恢复和执行记录默认折叠。离开底部时稳住阅读位置，并能一次回到最新。进入子任务再返回能续读。 [滚动](../../desktop/src/shared/session/SessionFrame.tsx) · [日志](../../desktop/src/shared/session/SessionContent.tsx) · [Delegation](../../desktop/src/shared/session/SessionDelegations.tsx) | 读到中段时同时追加输出和加载历史，观察阅读锚点。进出子任务后仍能接着读。 |
| 输入器、发送、配置、语音 | **源码。** 普通发送、补充本轮和排队从主控件状态直接区分。窄栏优先保住输入和当前主操作。安装、录音、转写失败用就近反馈，并保住已有文本。 [输入器](../../desktop/src/shared/session/SessionFrame.tsx) · [配置](../../desktop/src/shared/session/SessionConfiguration.tsx) · [语音](../../desktop/src/shared/session/VoiceInput.tsx) | 拼音选词不会误发。分别操作补充、排队和撤回。已有草稿时走一次转写失败和恢复。 |
| 工具区、浏览器与 Markdown | **源码。** 保留分栏和工具上下文。对齐开关、选中 Tab、关闭和切换的焦点。Web 的桌面能力提示贴近对应动作。 [工具区](../../desktop/src/shared/session/SessionTools.tsx) · [分隔条](../../desktop/src/shared/session/SessionFrame.tsx) | 拖动和键盘调整分隔条。收起重开后可续用原 Tab。窄屏关闭工具返回正文时草稿仍在。 |
| Radar、列表、筛选与来源 | **源码。** 已有分页和虚拟列表。切筛选后详情可能停在列表中已不可见的旧条目。处理失配选中，刷新同一筛选时保住列表位置。来源配置失败保留可编辑输入。 [Radar 浏览](../../desktop/src/shared/projects/RadarPage.tsx) · [来源](../../desktop/src/shared/projects/RadarSourcesDialog.tsx) | 选一条新问题再切到归档，详情与结果一致。手动刷新深列表时不丢位置。 |
| 顶栏监控、连接、通用和 Space 设置 | **截图／源码。** 桌面窗口缩放时保留设置分类导航。监控的未知读数和真实 0 继续区分。 [当前入口](https://github.com/kafkalm/cala/blob/125f72da87f23c471a261d3007d0a620a3b960f6/desktop/src/desktop/App.tsx) · [设置导航](https://github.com/kafkalm/cala/blob/125f72da87f23c471a261d3007d0a620a3b960f6/desktop/src/desktop/settings/WorkspaceSettings.tsx) · [监控](https://github.com/kafkalm/cala/blob/125f72da87f23c471a261d3007d0a620a3b960f6/desktop/src/desktop/monitor/WorkspaceMonitor.tsx) | 在 1099 px 和 1100 px 可进入同一套设置。部分主机离线时仍看得懂读数，连接失败可继续操作。 |
| 设备、邀请、Provider、用量、语音设置 | **源码。** 多主机场景持续显示当前设备。切设备时让进度、错误和结果跟随设备。 [设备](../../desktop/src/shared/settings/DevicesPage.tsx) · [邀请](../../desktop/src/shared/settings/DeviceInvite.tsx) · [Provider](../../desktop/src/shared/settings/ProvidersPage.tsx) · [用量](../../desktop/src/shared/settings/ProviderUsage.tsx) · [语音](../../desktop/src/shared/settings/VoiceSettings.tsx) | 在两台主机间切换并做一次失败恢复。能区分加载、空数据、部分数据与离线缓存。 |
| 主题、语言、可达性与窄窗 | **截图／源码。** 保留主题开关的日月意象。让文字和图标立即达到新主题对比度。统一同类控件焦点、按下和禁用外观。 [主题](../../desktop/src/useTheme.ts#L43) · [材质](../../desktop/src/materials.css) · [桌面布局](https://github.com/kafkalm/cala/blob/125f72da87f23c471a261d3007d0a620a3b960f6/desktop/src/desktop/spaces/layout.css) | 用明暗主题、长中英文标题、320 px 和 1024 px 窄窗、键盘及减少动效过一遍。不挤压关键动作。 |
| iOS 配对、Tab、离线、键盘、折叠 | **源码／模拟器记录。** 保住「需要你」优先、项目返回位置、离线已读与草稿恢复。配对失败给就近重试。补测键盘打开时审批按钮可点。 [移动工作区](../../desktop/src/ios/spaces/Workspace.tsx) · [配对](../../desktop/src/ios/spaces/onboarding/PhonePairing.tsx) · [iOS 验收](../../ios/ACCEPTANCE.md) | 从邀请到第一项任务。再测离线重开、恢复、其他设备完成同一审批、键盘打开时提交及 Duo 合拢展开。 |
| Web 演示 | **截图／源码。** 用现成示例把创建、介入、完成串成一次完整体验，保留清楚的演示状态和外部操作反馈。 [当前数据接口](../../desktop/src/api/workspace.ts) · [前端说明](../../desktop/README.md) | 初次打开能完成一条示例并看到状态变化。外部动作明确提示所需桌面能力。 |

## 动效建议

时间为提案起点，最终以实机感受为准。

| 场景 | 当前 | 建议 |
| --- | --- | --- |
| Session 开、关、展开 | Scoped View Transition 开 320 ms、关 280 ms。旧分支开 300 ms、关 240 ms。当前 scoped 分支已能跳过旧过渡。 [CSS](../../desktop/src/materials.css) · [过渡代码](../../desktop/src/ui/sessionMotion.ts#L8) | 开约 250 ms，关约 180 ms，展开约 240 ms。沿用现有开场减速曲线。快速操作以最后一次意图为准。 |
| Needs You 回执 | 成功会先移除当前请求，再刷新。 [响应处理](../../desktop/src/shared/session/SessionFrame.tsx) | 结果立即更新，原处以约 140 ms 的颜色或透明度变化承接。焦点落到结果或下一项。 |
| Go To 与定位 | 面板 160 ms 淡入位移，落点另有定时等待。 [面板](../../desktop/src/shared/navigation/goTo.css) · [落点](../../desktop/src/shared/spaces/useWorkspace.tsx) | 面板保持约 150 ms。输入、方向键、高亮和结果激活立即生效。跨项目跳转直接落在目标。 |
| 主题开关 | 局部日月约 480–520 ms。全局背景和边框 1.1 s，部分文字颜色延迟 450 ms。 [开关](../../desktop/src/shared/settings/settings.css) · [全局](../../desktop/src/materials.css) | 局部保留约 420 ms 的日夜变化。外壳材质约 220 ms，正文颜色立即切换。连续点击保持可读。 |
| Radar 与小控件 | 详情 200 ms 位移淡入。常用按钮和开关多为 150–220 ms。 [Radar](../../desktop/src/shared/projects/radar.css) · [开关](../../desktop/src/materials.css) | 首次开详情约 160 ms，连选时直接刷新内容。按下、焦点、选中即时可见。减少动效下检查位移、JS 滚动和加载反馈。 |

把「看到待办 → 原处打开 → 完成 → 回到原处」打磨成标志性交互。日月开关保留为让人记住 Cala 的小细节。

## 视觉方向

Cala 字标、等宽节奏、连续玻璃外壳与琥珀色行动提示已经有自己的语言。减少彩底、描边和图标同时强调同一状态。先对齐同类卡片的标题起线、动作落点和数字列，再检查深浅主题的小字、长标题和窄窗。

![已确认的移动概念，展示需要你、项目看板和 Session](references/cala-mobile-approved.png)

上图为已确认的移动概念稿。可以用它对照三段路径里的信息顺序和上下文。

## 实施顺序

1. **主路径。** 补齐桌面创建和紧凑设置入口。完整设计「需要你 → Session → 回执 → 返回」，用同一套示例任务在 Electron、Web 和 iOS 上比较。
2. **共同细节。** 处理卡片阅读层级、焦点与滚动连续性、主题、键盘和窄窗。
3. **扩展功能。** 深入 Radar、设置、设备、Provider、语音和首次配对，重点测失败、离线、空数据和返回。

本轮检查了当前源码和仓库截图。Codex 浏览器拦截了本地文件预览。实际动效、Electron 窗口、实时 Host 与物理 iPhone 仍待实测。iOS 离线恢复、折叠、键盘行为参考仓库已有模拟器记录。
