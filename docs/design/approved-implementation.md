# 已确认设计与当前实现

更新于 2026-12-30。已有页面以当前运行界面为准，以下图片用于追溯具体组件的设计决策。GPUI 使用原生窗口。移动端指 iOS App，独立构建 `ios/Resources/index.html`。

| 页面／组件 | 定稿 | 实现 |
| --- | --- | --- |
| Git Graph | [提交图交互稿](references/cala-git-graph.html) | 桌面会话右下角的分支打开工具标签页。默认展示当前分支和主分支，可切换全部分支、仅主线。选择提交查看文件，点击文件打开只读 Diff。 |
| 按轮次 Fork | [桌面与 iOS 回复操作区](proposals/session-fork/turn.png) | 点击已完成回复下方的 Fork，打开新建会话表单。「分叉自」显示该回复的开头。对话继承到选中回复，文件复制创建时的工作区。 |
| Topic Full-Screen 模式 | [方案与定稿](proposals/topic-fullscreen/README.md) · [桌面浅色](proposals/topic-fullscreen/desktop-light.jpg) · [桌面深色](proposals/topic-fullscreen/desktop-dark.jpg) · [入口与 iOS](proposals/topic-fullscreen/states-and-ios.jpg) | 进出全屏时保留项目栏的当前状态。中心区左侧展开默认 `240px`（可拖拽 `188–300px`、一键收起）的 Topic 会话侧栏，采用窄栏两行排布并完整呈现子会话树、竞赛组与 `>6` 条自动内联检索筛选；宽屏（`.workspace-body ≥ 1000px`）默认在右侧以「仅目录」模式展开文件树与改动文件（`240–320px`，无空白中栏）使中间会话对称居中，点开文件/终端后展开三栏审阅态，`.workspace-body < 1140px` 开标签或 Bot 时自动临时收起 Topic 栏；会话顶栏用统一工具下拉菜单收放目录与新建终端/浏览器/侧边聊天。看板卡片右上角及菜单提供「全屏打开」入口；iOS 点击会话顶栏 Topic 标题呼出原生底部会话切换面板。 |
| Unread Topic 卡片 | [桌面浅色](proposals/unread-card/desktop-light.png) · [桌面深色](proposals/unread-card/desktop-dark.png) · [iOS 浅色](proposals/unread-card/ios-light.png) · [iOS 深色](proposals/unread-card/ios-dark.png) | 去掉标题与任务名前置小蓝点及「未读」文字标签，未读与已读标题严格左对齐。已完成列未读卡（及折叠态未读卡）采用轻冷蓝底、四边对称蓝光描边与标题后置 `8px` 光晕蓝珠，已读卡微沉退后；单任务未读块浅蓝底+细蓝描边，多任务未读行加 `2.5px` 左蓝边、加粗标题与后置蓝点。标记已读平滑过渡且零高度/位置抖动。 |
| 会话回到最新消息 | [桌面端](proposals/session-latest/desktop.png) · [iPhone Duo 模拟器](proposals/session-latest/ios.png) | 向上翻阅超过 48px 时，在输入框上方显示向下箭头。生成时显示呼吸点，有新消息时显示数量。点击直达最新消息并恢复跟随。 |
| 模型速度 | [确认稿与两端实测](proposals/model-speed/README.md) | 模型列表下方按 Agent 能力显示速度分段。收起后单闪电表示 Fast，前后叠放的双闪电表示 Ultrafast。 |
| 桌面 Agent 安装 | [可安装列表](proposals/agent-install/available.png) · [本地 Agent 实测](proposals/agent-install/local-agent.png) · [图标浅色](proposals/agent-install/icons-light.png) · [图标深色](proposals/agent-install/icons-dark.png) | 设置 → Agent。搜索和安装都在「可安装」列表内完成。添加本地 Agent 时填写名称和命令，启动参数和环境变量复用已安装 Agent 的「…」表单。 |
| 设备 → 高级 → 保持电脑唤醒 | [定稿](proposals/workspace-continuity/03-awake.md) · [浅色实拍](proposals/workspace-continuity/implementation/awake-info.png) · [深色实拍](proposals/workspace-continuity/implementation/awake-dark.png) | macOS 本机默认开启。Agent 工作时，或开启外网访问且接通电源时防止自动休眠。点 ⓘ 查看条件，屏幕仍可熄灭。 |
| 竞赛 → 验收标准 | [定稿](proposals/workspace-continuity/01-race.md) · [桌面](proposals/workspace-continuity/implementation/discussion.png) · [iOS](proposals/workspace-continuity/implementation/ios-light-standards.png) | 默认直接开赛。选「先讨论验收」后，与独立 Agent 多轮定标准，确认才开赛。逐路查看依据，沿用原决定者。 |
| 会话 → 发送回执 | [定稿](proposals/workspace-continuity/02-delivery.md) | 仅恢复未决回复、插话和排队消息。结果未知时不自动重发，新草稿保留。 |
| 看板同步 | [定稿](proposals/workspace-continuity/04-board.md) | 完整卡片快照从 16 KiB 起协商 gzip，小响应和进度沿用现有逻辑。 |
| Cala Bot → 记忆 | [定稿](proposals/workspace-continuity/05-memory.md) | 中英文按正文匹配排序，保留完整键优先级、作用域和原预算。 |
| 新建话题 → 已有会话 | [定稿](proposals/workspace-continuity/06-sessions.md) · [实拍](proposals/workspace-continuity/implementation/history-sources.png) | 打开已关联会话，回看历史。六个 Agent 的本机项目对话支持预览及从已完成回复新开。 |
| 桌面终端补全 | [局部设计](proposals/session-tools/terminal-completion.png) | zsh 历史预测用灰字，右方向键接受。候选随光标上下避让，最多显示六行，方向键选择，Tab 或点击补齐，Esc 关闭。 |
| 桌面看板「新建话题」 | [浅色](proposals/new-topic-button/light.png) · [深色](proposals/new-topic-button/dark.png) | 浅色白底，深色石墨底。两种主题都用 1px 分隔线色描边，悬停时加深对比。加号和文字与「已完成」列标题同色。 |
| 桌面左侧栏项目卡片 | [浅色与悬停预览](proposals/sidebar-project-cards/light.jpg) · [深色](proposals/sidebar-project-cards/dark.jpg) · [窄栏与边界](proposals/sidebar-project-cards/states.jpg) | 空闲单行，有「需要你 / 工作中 / 未读 / 未合入」时展开第二行语义胶囊；`⋯ / ＋` 仅替换首行总数；悬停活跃项目或窄栏图标弹出实时任务预览；折叠分组聚合状态，窄栏右上角按「需要你 → 未读 → 工作中」优先级展示单个状态点。「全部项目」保持单行。 |
| 工作树清理与磁盘占用 | [桌面设置](proposals/worktree-cleanup/desktop.png) | 设置 → 设备 → 工作树。收起显示目录数量和总占用，展开按 Topic 汇总，可搜索、归档或撤销。 |
| 看板子会话卡片 | [桌面深色（收起与展开）](proposals/topic-arena/subsession-card/desktop-dark.jpg) · [桌面浅色与 iOS 深色](proposals/topic-arena/subsession-card/desktop-light-ios.jpg) | 带子会话的任务卡采用上下双区形态：上区保留主会话标题、模型与推理强度、菜单、进展与自身耗时/用量，下区以 1px 细线附着占满卡宽的「子会话」展开条（分支图标、语义进度胶囊与右侧上下箭头，iOS 保持 44pt 触控高度）。展开区递归展示子会话树，尚无子会话时不显示空展开条。 |
| 看板多会话与竞赛 | [桌面、iOS 与完成态](proposals/topic-arena/card-progress/README.md) | 会话显示两行进展。收起竞赛时跟随最近输出，单独保留待处理请求。采用后继续显示获选会话。 |
| Cala Bot 桌面右栏 | [浅色初始状态](proposals/cala-bot/05-sidebar/light.png) · [深色任务概览](proposals/cala-bot/05-sidebar/dark.png) | 顶部使用纯色。右栏底色与分隔线延伸到工具栏，收起概览时按钮保持原位。 |
| 新建项目与 Token 统计 | [桌面](proposals/token-statistics/dashboard/desktop.png) · [iOS](proposals/token-statistics/dashboard/ios.png) · [操作与数据](proposals/token-statistics/design.md) | 桌面选择本地目录或从 URL 克隆。统计页直接展示四项汇总、用量趋势、分布和活跃日历。 |
| iOS 用量 | [项目页和 Duo](proposals/token-statistics/ios/README.md) | 顶栏图标打开执行设备的账号额度和当前项目范围的 Token 统计。Cala Bot 随操作栏布局。 |
| 桌面侧栏用量 | [额度和 Token 统计](proposals/token-statistics/sidebar-usage.md) | 默认展示最多三个账号，点击额度条查看全部或管理订阅。底部仅保留 Token 统计和设置图标。 |
| 桌面语音输入 | [模型列表](proposals/voice-input/model-list.md) | Mac 系统语言、四个 Whisper 档位、自动检测及行内安装。 |
| 本机外网访问 | [桌面入口及实测](proposals/remote-services/README.md) | 设备图下方管理本机的一条 HTTPS 和一条 Relay。两种可共存，验证后立即生效。iPhone 沿用配对流程。 |
| 桌面扫码配对 | [浅色](proposals/remote-by-default/pair-wave.png) · [深色](proposals/remote-by-default/pair-wave-dark.png) · [单帧识别实验](../../scripts/optical-pair/README.md) | 2026-12-27。有效短码上方显示雾蓝海浪，深色模式提亮粒子。在 4＋4 码格上方展示手机端操作路径「在手机上打开 Cala › 连接电脑 › 扫码配对」。切换模式后图案随新码更新。链接邀请、过期和已配对状态不显示海浪。 |
| 设备配对 | [初稿](proposals/remote-by-default/pair-concept.png) · [桌面邀请](proposals/remote-by-default/pair-invite.png) · [互控确认](proposals/remote-by-default/pair-confirm.png) · [iOS 邀请](proposals/remote-by-default/pair-ios.png) · [ⓘ 控制方向动图](proposals/remote-by-default/pair-info.gif) | 2026-12-18 更新。新邀请默认选中 Cala Mesh，可切换到单向操控。电脑输码后先核对双方和控制方向。已直接加入 Mesh 的手机可以请原配对电脑生成两种邀请。 |
| 会话图片生成 | [进度组件](proposals/image-generation/progress.png) | 图片就地展示柔和流光、耗时和不定进度条，加载成功后显图。仅确认组件，外围沿用当前会话。 |
| 手机会话正文 | [浅色](proposals/session-turns/mobile-chat.png) · [深色](proposals/session-turns/mobile-chat-dark.png) | 手机端用户气泡右对齐，最大宽度为正文区的 76%，上下内边距 8 px，左右 14 px。长按调出[复制菜单](proposals/session-turns/mobile-copy.png)。Agent 正文靠左，无气泡，长按可用[系统选区](proposals/session-turns/mobile-selection.png)，底部常驻整条复制。 |
| 全部项目与本轮文件 | [桌面与 iOS](proposals/session-turns/turn-files.png) | 全部项目中新建 Topic 时选择项目。连续工具和编辑折叠为一行，展开看过程，完成后在回复下按文件汇总。 |
| 本轮执行过程 | [桌面展开](proposals/session-turns/desktop-process.png) · [手机收起](proposals/session-turns/mobile-closed.png) · [手机展开](proposals/session-turns/mobile-process.png) | 点击最终回复上方的「用时」查看起止时间、过程消息、工具和审批记录。点击命令可展开输出。每轮独立开合。执行中、失败和中断的记录直接保留在聊天里。 |
| Session 轮次跳转 | [桌面预览](proposals/session-turns/desktop.png) · [桌面跳转后](proposals/session-turns/desktop-chat.png) · [手机实测](proposals/session-turns/mobile.png) | 主聊天从第 2 条用户消息起显示右侧短线，每条对应一次提问或追加指令。悬停或按住预览问题和本轮最后一条回复，点按定位。方向键、Home、End 选择，回车跳转，Esc 收起预览。手机原生端随历史分页补充轮次。 |
| Session 侧边聊天与消息操作 | [桌面并排、手机切换](proposals/session-side/README.md) | 在已有会话输入 `/side` 或 `/side 问题`。主聊天和侧边聊天独立输入、停止、滚动。手机也可从「⋯」进入。两端消息下方显示本地时间，跨日显示日期。主聊天在最终回复的 Agent 名称旁显示本轮用时，扣除等待审批和答复的时间。 |
| 手机工作区 | [手机端功能表](../mobile-features.md) | 手机优先处理任务与反馈。会话工具从「⋯」进入，支持审阅和批注。设置里的「高级」收纳设备邀请、连接状态、项目查询和语音。项目与扩展配置保留在桌面。 |
| 桌面连接器扩展 | [设备和安装管理](proposals/workspace-polish/connector-extensions.png) | 每个服务一张卡，复用 Agent 设备选择。内置连接器随 Cala 发布，设置中隐藏版本和更新入口。右侧垃圾桶悬停和确认框均标明「卸载飞书 / Lark 连接器」或「卸载 Slack 连接器」。保留账号与绑定。 |
| 手机首次连接 | [首次引导与配对面板](proposals/mobile-pairing/README.md) · [折纸海鹦](proposals/mobile-pairing/bot-origami.png) | 在任意一幕点「连接电脑 → 扫码配对」，识别后自动连接。也可输入或粘贴 8 位码。已有配对直接进入工作区。桌面 Setup 保持原样。 |
| 工作区明暗配色 | [桌面色板](../../crates/cala-desktop/src/ui.rs) · [按钮样式](../../desktop/src/shared/settings/settings.css) · [移动端色板](mobile-palette.md) | 桌面打开页面或表单用中性表面 `settings-button`，主按钮 `settings-primary` 用 13px。底色 / 文字色为浅色 `#DDE9EA / #135F69`、深色 `#22242E / #C2CAF8`。悬停、按下时分别混入 8%、16% 文字色，取消用 `settings-cancel`。选中状态可用主题强调色。手机按移动端语义色渲染。 |
| Cala Bot | [黑羽海鹦](proposals/cala-bot/01-entry/puffin/README.md) · [唤起与双聊](proposals/cala-bot/02-activation/README.md) · [多任务并行](proposals/cala-bot/03-parallel/README.md) · [iOS 实测](proposals/cala-bot/04-ios/README.md) | [当前实现与截图](proposals/cala-bot/implementation/README.md) · 桌面顶栏默认用单色线框海鹦，打开对话或侧栏后显示彩色海鹦。iOS 从底部或侧边操作栏进入。进度在原处更新，结果按到达顺序交付。支持双聊、语音、记忆、历史决策、交付物和定时任务。CLI 操作 Core，客户端执行导航、设置和授权，提问与确认复用会话控件。 |
| 桌面顶部 ⌘K | [搜索与创建](proposals/desktop-core-flow/04-command-search-create.png) | 精确匹配优先打开；新诉求在当前项目创建 Topic。 |
| Duo 底部 Go To | [agy 分层面板](proposals/duo-outer-navigation/go-to-input-agy.png) | 搜索胶囊贴近键盘，结果和新建 Topic 在上方独立卡片。 |
| 连续侧栏／顶栏、Quiet Tide 材质 | [全局](references/quiet-tide-approved.png) | `materials.css`，背景只承托界面；保留原图标和手写 Cala，界面与聊天正文使用系统默认字体，代码与终端保持等宽 |
| 三阶段整列玻璃 | [B 版](references/kanban-approved.png) | `TopicBoard.tsx`；浅色海蓝、深色淡靛蓝 Working、暖橙 Needs You、绿色 Done |
| Topic／会话卡片 | [卡片](references/topic-cards-approved.png) | 所有 Topic 复用折叠卡片，会话状态、打开会话、新建会话；移除旧 Demo 大卡分支 |
| 卡片扩展 | [设计与双端实测](proposals/card-extensions/README.md) | [顶部标签](proposals/card-extensions/tags.png) · [展开设计稿](proposals/card-extensions/inline-design.png) · [展开实测](proposals/card-extensions/details.png) · [设置](proposals/card-extensions/reorder.png)。多会话进度由卡片顶部独立显示。六项内置扩展，标题下方和底部各自计数、原位展开。[全局默认与项目继承](proposals/card-extensions/global-defaults.png)。设置 → 通用 → 卡片扩展统一控制开关、排序和区域。项目可单独自定义。 |
| 扩展安装与预览 | [确认稿](proposals/card-extensions/extension-preview.png) · [桌面实测](proposals/card-extensions/install.png) | 支持 GitHub、ZIP 与本地目录。按行显示效果示例，组合预览随开关与排序变化。 |
| 桌面扩展列表 | [设计稿](proposals/card-extensions/extension-catalog.png) · [列表](proposals/card-extensions/settings.png) · [筛选](proposals/card-extensions/filters.png) | 桌面按来源分组、名称排序，支持搜索与状态筛选。单独调整卡片展示顺序。手机展示卡片结果与详情，布局由桌面配置。 |
| 单会话 Topic | [共用标题](proposals/workspace-polish/single-topic.png) · [双端实测](proposals/workspace-polish/README.md) | 只有一个会话且标题与 Topic 相同时，标题可折叠和复制，状态行打开会话，待处理行直达请求。多会话和竞赛保留各自入口。 |
| 未合入 | [桌面实测](proposals/delivery/unmerged.png) · [交互与 iOS](proposals/delivery/README.md) | 三列总数固定在最右侧。「未合入」紧靠已完成总数左侧，选中时用中性底色。看板、动态和项目栏共用分支图标，按 Topic 统计。 |
| Session 普通态 | [普通态](references/session-approved.png) · [标题 B 版](proposals/delivery/session-status.png) | 会话侧栏覆盖看板。标题右侧并排显示会话和 Git 状态。标题、Agent 图标与正文距左边 20px，用户气泡距右边 20px。 |
| 会话正文与输入框 | [确认稿](proposals/workspace-polish/chat-reading.png) · [桌面](proposals/workspace-polish/chat-reading-desktop.png) · [手机](proposals/session-turns/mobile-chat.png) · [字号操作](proposals/workspace-polish/chat-size.mp4) | 「设置 → 通用 → 会话字号」提供 13、14、15、16、17、18、20 px 七档，本机保存。桌面默认 15 px、1.6 倍行高，手机默认 17 px、1.5 倍行高。输入框跟随正文大小，代码保留等宽字体。 |
| 全局工具 | [内置终端](proposals/session-tools/terminal.png) | 点击桌面顶栏最右侧的工具图标，工具栏展开后占满主区域。首次打开在 Core 用户主目录启动终端，＋ 可添加终端或浏览器。收起、切换项目或 Space 保留标签、选中项、Shell 和网页，关闭标签释放对应实例。 |
| Session 终端 | [内置终端](proposals/session-tools/terminal.png) | 会话顶栏展开工具面板时显示文件树，可拖动分隔线调整宽度。Ctrl + 反引号切换终端，＋ 打开独立终端，按 Task 所在设备和工作目录启动。会话外快捷键切换全局工具。 |
| 终端配色 | [桌面端实测](references/terminal-themes.png) | 设置 → 通用 → 终端配色。复用语言选择器，默认跟随 Cala，另外提供五套配色。选择保存在本机，切换时保留当前 Shell。 |
| Session 文件复核 | [三栏与改动树](proposals/session-tools/review-tree.png) · [改动范围](proposals/session-tools/review-scopes.png) | 左侧会话、中间工具／文件、右侧目录。改动树默认显示「全部改动」，与「未提交」并排显示文件数。切换时文件树和当前文件的差异同步更新，新增和删除行数固定右对齐。 |
| Session 展开态 | [展开态](references/session-expanded-approved.png) | 同一 Session 扩至内容区；可调宽度，Electron 原生 WebView、Markdown 文件阅读 |
| 长会话列表 | [会话弹窗](proposals/topic-arena/session-directory.png) | 同级超过四项时，卡内可滚动浏览，底部固定「全部会话」入口。待处理和进行中的会话优先，保留竞赛采用入口。弹窗可检索、筛选并进入子会话或历史竞赛，返回时保留卡内滚动位置。 |
| Topic 会话层级 | [独立、协作和竞赛](proposals/topic-arena/session-tree.png) | 新建 Topic 同时创建首个会话。卡片「＋」复用创建表单，固定当前 Topic。独立、协作、独立竞赛、协作竞赛按创建顺序排列。团队各自展开，点名称进入会话。已结束的竞赛原位收起，结果不重复列出。 |
| Topic 竞赛 | [独立 / 协作与竞赛开关](proposals/topic-arena/mode-race-v2.md) · [卡片动效](proposals/topic-arena/race-compact.md) | 新建时可开启竞赛，已有 Topic 可用「＋」或更多菜单开始。名单独立滚动，2–3 项默认展开，4 项起显示字母网格。列表与会话输入框上方都可采用。[逐项耗时对齐](proposals/topic-arena/race-metrics.png) · [会话结果标记](proposals/topic-arena/race-adopted.png)。 |
| 竞赛会话对比 | [桌面与 iOS 动线](proposals/topic-arena/comparison/README.md) · [桌面 20 组](proposals/topic-arena/comparison/many-desktop.png) · [iOS 20 组](proposals/topic-arena/comparison/many-ios.png) | 未决竞赛点方案，桌面并排查看实时会话，iOS 打开点中的会话并支持左右滑动和上下对比。各栏独立输入，采用按钮固定在输入框上方。可固定一项、切换另一项。采用后展开原会话并自动继续，保留原方案和子竞赛除外。 |
| 起始分支 | [桌面与 iOS](proposals/topic-arena/branch-picker.png) | Topic 默认使用当前分支。新会话默认沿用 Topic，另选本地或远端分支时独立创建工作区。 |
| 新建 Topic／多 Agent | [单 Agent](references/topic-create-approved.png)、[多 Agent](references/topic-multi-agent-approved.png) | 单 prompt 自动取标题，Create 调用 start；设备、项目、模型、Worktree、Commander／Worker |
| 新建 Task | [参考](references/task-create-reference.png) | 单 prompt＋共用 Agent 选择器；真实 Host 创建后 run，进入对应 Session |
| 新建 Project／Project 设置 | [表单](references/project-forms-approved.png)、[分级设置](concepts/space-project-v2.png) | 新建选择本机目录或克隆仓库、Agent／模型；完整设置页维护默认配置与消息目标 |
| User 连接／Device | [定稿](references/user-device-approved.png) | `ConnectionsPage.tsx`、`DevicesPage.tsx`；分组玻璃列表、状态和实际配置操作 |
| SSH 执行机 | [设备页 SSH 表单](references/device-ssh.png) | 设备 → 配对设备 → SSH；选择主机别名或直接输入地址。 |
| Space 设置 | [定稿](concepts/space-project-v2.png) | 独立设置页面，名称／图标、全部或部分继承连接；无默认 Agent |
| 动态与看板指标 | [桌面与 iOS 实测](proposals/monitor-notifications/README.md) | 铃铛汇总当前 Space，角标只统计需要你和未读的会话。未合入、待核实、已合入按 Topic 独立展示。看板指标跟随项目筛选。 |
| 分组／表情 | 之前通过的功能设计 | 共用玻璃弹窗／Base UI 浮层，保留拖动和右键分组、表情搜索 |

## Radar（2026-12-01 确认并实现）

2026-12-29 [飞书与 Lark 选群](proposals/settings-radar/16-feishu-groups.png)。Radar 添加来源与项目绑定共用选群列表。选择机器人后按群名搜索，项目群置顶，多个项目群可一次添加。切换机器人清空选择，刷新保留搜索。

[手动审核设计稿](references/radar-manual-approved.png)：问题与反馈分栏，关键词检索、状态筛选，双列表下滑自动加载；手动／自动执行与运行／暂停独立。手动创建 Topic，自动模式执行新发现，历史待处理项保留。沿用现有 Logo 和全局栏，图中示例数据不充当真实信息。

## 以较晚确认的决定为准

- 保留岛屿背后的原版太阳／月亮切换；底部只保留设置，语言和主题在 General。
- Topic 在看板组织；一个 Task 对应一个 Session。没有 Topic 级 Session 切换器。
- 不实现设计草图中的无操作装饰、重复辅助说明、草稿或 Create and Start 按钮。
- 实际字段与状态使用已有 API。模型列表由当前设备提供，不照抄概念稿中的模型名称。
- 概念稿中的计时器、示例文件、Token 数值是示例内容，不能伪装成真实任务产物／遥测。没有数据时保留空值；真实内容在 Session 展示。
- 全局工具在 Electron 中使用原生 WebView，桌面 Web 以沙箱 iframe 打开允许嵌入的网页，地址栏支持在独立标签页打开。会话内的端口预览仍使用原生浏览器。

## 验证

- TypeScript 检查、双入口构建。
- Chrome + 隔离 Electron／Core：Topic 创建、单次 start 请求、多 Agent、远端设备／模型、嵌套 Escape、移动尺寸。
- 两端分组创建／表情、右键移动、新建 Space、指标选择、深色浮层。
- 两端 Topic 折叠、Session 打开后卡片宽度不变、展开／关闭、Markdown 文件读取。
- Electron WebView 实际导航到本机测试服务；无应用 iframe 替代实现。
- 新建 Project 实际保存默认 provider、model、Worktree；User／Device／Space 设置实际打开。

截图保存在 `workspace/approved-*-web.png` 与 `workspace/approved-*-desktop.png`。

Radar 验收：Web 预览验证关键词检索、双列表跨页自动加载、手动/自动切换、来源弹窗及浅深色；桌面连接隔离 Host 验证真实查询、归档、恢复及 Create Topic 返回看板。分页 SQL 测试覆盖插入期间游标稳定、项目隔离、正文搜索和 Topic 状态。第三方来源真实账号授权与采集不在本轮验收范围。

## Unified settings and Radar sources · 2026-12-01

- Settings always exposes Projects; project context menus locate the same settings page. General / Agent / Notifications share one form state. Radar is a separate workspace page accessible from project settings and the project board.
- Board and Session use React Activity to preserve UI state when settings are open.
- 2026-12-16 更新后，来源列表和搜索在 Radar 页内。添加来源时，平台和对应表单共用一个弹窗。保存后显示来源列表，失败保留输入。
- Shared Web and desktop verification: settings navigation, project tabs, Host save; source add, pause, detail and remove. Live Google/IMAP account authorization remains dependent on user credentials and was not performed.

### Radar 操作语义（2026-12-01）

2026-12-27 改版为两行布局与一体式主从分栏：[桌面浅色与控制浮层](proposals/settings-radar/12-radar-desktop-light.png) · [桌面深色与等待重试](proposals/settings-radar/13-radar-desktop-dark.png) · [来源页](proposals/settings-radar/14-radar-sources.png) · [iOS 端](proposals/settings-radar/15-radar-ios.png)。顶栏合并视图切换（反馈 / 来源）、实时分析胶囊与雷达总控按钮（`运行中` / `已暂停`，开启自动启动时附 `自动` 徽章）；总控浮层内仅保留「雷达运行」和「自动启动 Topic」两枚同色开关，「添加来源」归位至「来源」页工具栏。分析状态与雷达开关状态分离，分析中或等待重试时在胶囊内原地提供「重启 / 重试」，空闲隐藏且不引起页面跳动；反馈列表与详情合为一体式分栏并采用独立反馈卡片。iOS 顶栏保留雷达状态与「⋯」菜单，分析胶囊按需展示在筛选栏上方。

[看板角标](proposals/settings-radar/08-radar-count.png)跟随项目快照显示 Radar 待处理问题数，与未搜索的「待处理」列表一致。零条隐藏，超过 99 条显示 99+，悬停或用读屏软件可获取完整数量。角标与图标共用入口，不改变标题和工具栏位置。

2026-12-16 按[项目 Radar 动线](proposals/settings-radar/06-project-radar.png)更新[操作区](proposals/settings-radar/05-radar-controls.png)。按[工具栏设计稿](proposals/settings-radar/07-radar-toolbar.png)对齐标题与图标，运行状态紧邻暂停操作。自动启动开关位于反馈与来源标签旁，悬停、聚焦或轻触说明图标可查看生效范围。桌面筛选与搜索同行，手机筛选可横向滚动。从项目看板点击 Radar 图标，直接查看反馈、管理来源、暂停或恢复采集、切换手动与自动启动 Topic。添加来源默认选中 GitHub，其他平台点击一次即可切换。反馈保留五个状态分类，刷新只读取已有数据。

## 2026-12-01 · Provider usage, native context, and voice input

- Shared desktop/Web UI reads `/v1/providers/usage` on entering device model connections; quotas remain separate per window and executor. Each metric sums available readings and shows a dash when no reading exists.
- Session composer reads native `context_usage` (uses Core's `remaining_percent` unchanged), and supports Antigravity in the existing Agent picker. Permissions and Steer availability still follow Agent capabilities.
- Voice input runs multilingual `onnx-community/whisper-base` q8 locally through Transformers.js in a dedicated Worker. First use downloads model/runtime assets; browser caches are reused. Audio never goes to a transcription service. Stop appends text to the current draft; cancel/close releases microphone and worker. Recording is capped at two minutes per clip.
- Validation: TypeScript and shared preview build pass. Web verified quota windows, context 89% from 32k/200k, model download/initialization, and cancel. Real Worker transcribed the public Transformers.js JFK WAV correctly: “And so my fellow Americans ask not what your country can do for you, ask what you can do for your country.” Temporary test page removed.
- Remaining acceptance: actual microphone capture (test browser waits for permission without a controllable prompt), desktop UI runtime (native automation timed out), and Chinese speech accuracy. Desktop and Web use the same rebuilt preview artifact.

## 2026-12-01 · Explicit voice installation settings

Approved [Voice settings concept](proposals/voice-input/settings-flow-v2.png) implemented in shared components. Settings → Voice input manages Whisper Base installation, cancellation/retry, microphone selection and test playback/transcript. Missing Session resources route here; returning preserves the draft. No model/runtime fetch before Install; only size metadata is queried. Recording loads exclusively from a checked resource cache, including ONNX runtime assets. No automatic microphone activation after installation. Download progress displays actual received bytes with an indeterminate bar, rather than an invented total percentage. Model size comes from the remote file manifest.

Validation: TypeScript, shared preview/raised builds and diff checks pass. Web verified entry, cancel/retry, completed installation, persistence across reload, return with unchanged Session draft, and both themes. A fresh Worker initialized entirely from cache and transcribed the public JFK sample successfully. Test harness and sample removed. Desktop actual window opened the shared voice settings and displayed the real model size; automation intermittently failed with noWindowsAvailable, so desktop installation/recording are not marked passed. Browser live microphone capture remained at permission wait and was canceled; real microphone waveform and playback still need live-device acceptance. Apple Speech is not implemented or advertised.

## Settings information architecture — 2026-12-02

Approved organization follows input → work organization → execution → delivery.
- General owns appearance, language, send mode, and Voice input entry.
- Resources: Connections (messaging accounts), Devices (pairing and access), Providers (execution-host-scoped subscription/API connections).
- Workspace: Space and Projects. Project tabs: General, Radar, Execution, Channels. Worktree, default Agent/Provider/model and Commander belong to Execution.
- 项目设置与看板共用 Radar 控件。设置默认展示来源，点击反馈可进入项目 Radar 工作页。
- Provider source tabs filter accounts without conflating Agent executors with model connections. Credentials remain device-owned; device selection scopes all provider requests.

## 2026-12-02 · Backend contract gap adaptation

Approved [management concept](references/api-gap-management-approved.png): preserve navigation; device pairing invitations, Topic archive/restore, project account fallback. Shared components also expose GitHub Radar repositories, scanner concurrency, Codex account ordering, Topic rename/start, creation attachments, and Task fallback policy. Provider login lifecycle refreshes accounts and quota views. Session renders browser artifacts and binary PDFs; native localhost navigation uses Core port-preview tickets and closes the listener with the tab.

Validation: shared TypeScript/build and 24 automated tests passed. Web exercised rename, archive/restore and pairing QR generation. Desktop exercised real scanner settings, native browser port-preview with preserved URL path, and an actual PDF rendered by Chromium. Closing the browser tab released its listener. An isolated real Core verified attachment upload, Topic/Task attachments, rename, archive/restore and project/Task fallback policies, without starting an Agent.

Limits: the installed Core predates GitHub scanner support; live GitHub collection, external account login and cross-device pairing/failover remain integration checks. The Xcode upgrade remains paused at the user's request. Session history now shares one incremental cursor per executor and renders older content in batches of 40; initial cold-load still consumes the host event stream because the API has no Task-scoped history query. Desktop and browser artifacts are synchronized.

## 2026-12-02 · Project-scoped archive navigation

Approved [archive flow](references/project-archive-approved.png). Board order is Needs You → Working → Done. Board content header contains scope name and Base UI overflow menu → Archived. Archive opens in the main region with scope breadcrumb, Back to board, search and Restore; it is not a global toolbar button or sidebar destination. Changing sidebar project retains archive mode, updates scope and clears search. All Projects shows each Topic's project. Archive dates display only when supplied by Core; no fabricated dates.

Validation: TypeScript and shared Web/desktop build pass. Web verified project archive, other-project empty state, All Projects attribution, search/no-match, restore, and persistent sidebar selection. Desktop window automation timed out twice this turn, so this navigation's desktop runtime verification remains open; shared desktop artifact was rebuilt.


## 2026-12-02 · Cala 手机工作区

历史参考：[早期 Codex 概念稿](references/cala-mobile-approved.png)。[补充设计参考](references/cala-mobile-navigation.png)呈现后续确认的项目列表、项目快速切换和横屏 Session。

- 底部保留 Needs You 和 Projects。Needs You 汇总当前 Space 的待处理请求，直接定位对应 Session 中的请求。Working 可展开查看进行中的任务。
- Projects 先列出项目及 Needs You / Working 的 Topic 数量。进入项目后切换三个阶段，点标题快速换项目，返回保留列表滚动。设置从列表右上角进入；项目归档在看板菜单中。
- 手机 Session 铺满页面，复用对话、审批、补充消息、停止及恢复操作。每个 Task 对应一个 Session，Context 数字表示已用百分比。
- GPUI 使用原生桌面构建，缩放窗口保留项目栏和三列看板。移动端指 [iOS App](../../ios/README.md)，独立构建与验收，使用 UIKit 配色和 iOS 导航。参见 [iOS 管家](proposals/cala-bot/04-ios/README.md)。
- 视口按 [WebKit 公布的 iPhone Duo Safari 尺寸](https://webkit.org/blog/18486/webkit-features-for-safari-27-1/#viewport-sizes)验收。外屏 382×580–618 及 594×368–406，内屏 669×867–902 及 951×585–620，并覆盖分屏窗口 385×571–609。尺寸均为 CSS 像素。

**Web 与折叠布局**：Chrome 用 WebKit 公布的视口验证内外屏、横竖屏和分屏尺寸，并覆盖 320px。验证触摸操作、项目快切、浅深色、模拟安全区与 272px 键盘可视区、改尺寸时保留会话及草稿、返回保留项目列表滚动。

**Core 与桌面**：隔离 Core + 测试 Agent 验证设备配对及撤销、同一 Task 的多个待处理请求、审批、问答、派发、停止和恢复。Electron 验证三阶段看板、打开和关闭 Session、手机与 Core 两种邀请二维码。TypeScript、Core 构建、两份前端产物和 24 项现有桌面测试通过。

**待验收**：iPhone Duo 实机 Safari、系统键盘和公网 HTTPS 入口。


## 2026-12-02 · Duo 展开工作区

用户确认[展开设计](proposals/duo-expanded/concept-v1.png)后实现；替代此前展开内屏仍居中单列的方向。外屏保留手机导航，内屏按容器宽度恢复三列看板和会话／工具并排，较窄内屏使用导航抽屉。复用现有 TopicBoard、SessionPage、SessionTools 与数据层，触摸区域独立于布局宽度。

折叠保留 Session、草稿、文件标签及滚动位置；长标题与键盘弹起可同时使用。Web 与 Electron 共用产物已重建，24 项现有测试及真实 Core、Electron 和 Chrome 视口回归通过。完整检查与实际截图见[验收记录](proposals/duo-expanded/README.md#implementation-and-verification--2026-12-02)。尚未进行 Duo 实机 Safari 验收。

## 2026-12-02 · iOS App 入口

用户明确要求以已安装 App 验收后，新增轻量 UIKit/WKWebView 工程，内置原共享界面，原生层负责配对、钥匙串和网络连接。沿用已有配对与工作区设计。Duo 模拟器已完成初始化，原生集成测试和完整 App UI 验收通过，覆盖配对恢复、审批、新建任务和旋转时保留草稿。物理设备仍待验收。详见 [iOS 验收记录](../../ios/ACCEPTANCE.md)。


## 2026-12-03 · iOS App 交互验收

按用户授权补充 XCTest UI 测试。已验证 Needs You 直达 Session、审批完成、重启恢复连接、项目列表进入看板并派发任务，以及 Duo 实际折叠/展开和旋转时保持 Session 草稿。原生短键盘附件栏现在也参与 visualViewport 避让；共享桌面和浏览器构建同步生成。完整屏幕键盘回答问题流程与系统初始化状态的最终结果以 [iOS 验收记录](../../ios/ACCEPTANCE.md) 为准，不把连接层测试代替 UI 验收。

## 2026-12-03 · 桌面主流程

按[确认稿](proposals/desktop-core-flow/README.md)实现。全屏桌面从顶栏或 ⌘K 聚焦同一个搜索框。输入已有项目、Topic 或 Task 的全名时，回车打开精确匹配项。输入新诉求，默认回车创建并启动 Topic，直接进入 Session。方向键可改选，创建选项仍可打开完整表单。

待办动作紧跟 Task 标题，直接定位到对应请求或失败记录。收到执行机响应后，在原请求位置显示回执。Session 展开时看板保持原位，收回保留工具，关闭后焦点回到触发的 Task。任务已移列时，焦点跟随该 Task。


## 2026-12-07 · Token Statistics

2026-12-16 采用[统计页主体](proposals/token-statistics/statistics.png)与[新版项目和日期筛选](proposals/token-statistics/filters.png)，保留[原热力图](proposals/token-statistics/concept-v1.png)。桌面从侧栏进入，iOS 点顶栏的用量图标，再点 Token 统计。看板指标和菜单仍可用。进入时沿用当前项目，时间默认今年。项目和日期只改变本页统计，返回保留看板范围。

Data comes from the new batch `token-activity` query. Each Host replays relevant event histories once; the shared Core federation module selects/deduplicates executors and reduces native results. Snapshot, monitor, connection catalog and activity consumers no longer implement their own device fanout. The paired mobile bridge reads the same multi-device aggregate through its connected Core's read-only workspace endpoints.

桌面、Web 和 iOS 统一累计已记录的 Token、轮次和费用，按输入 Token 数加权计算缓存命中率。设备离线状态单独展示。分布图支持按 Agent 或模型切换。按执行历史汇总所选范围和单日用量，分组不改变趋势总数。详见[统计设计](proposals/token-statistics/design.md)。

2026-12-16 用隔离 Core、Electron 及配对 Chrome 验证项目搜索、快捷与自定义日期、取消、键盘导航、分组、断网重试、Radar 运行与启动策略、推送来源添加与暂停。覆盖浅色与深色、320px 与 390px 移动视口。未连接外部服务授权。

## 2026-12-07 · 默认 Worktree

按用户要求移除新建项目、项目设置与新建 Topic 的 Worktree 控制开关，复用已确认表单布局，不新增说明或替代控件。新 Topic 一律隔离；非 Git 目录由 Core 初始化并建立首个基线，旧会话保留原目录。沿用 7 天闲置清理和保留分支恢复机制，补充锁定、未结束 Git 操作及初始化/升级回归验证。

## 2026-12-07 · Topic 关联来源

按用户确认的 [v2 精修稿](proposals/topic-sources/refinement-v2.md)实现紧凑来源行、平台图标、主来源直达和独立 `+N` 入口。共享 Base UI Popover 展示原文引文；手机为底部面板。引用默认两行，溢出可展开并选中复制；未知作者和原消息时间省略。无来源不占卡片空间，通过 Topic 菜单添加。Session 页复用来源组件。

Core 统一投影 Radar 与直接群聊来源，按目标合并反馈；展开才读取正文，每页 20 条、滚动续载。手动关联可移除，自动来源保留。浏览器演示来源独立存放，点击外链显示演示反馈。真实 GitHub 链接保留 comment anchor；飞书无原消息 URL 时明确使用“打开群聊”。

验收：68 项 Core 测试通过，1 项需登录的 agy 测试保持忽略；17 项前端数据/连接器测试通过，TypeScript 与共享构建通过。真实 Electron + 两个隔离且配对的 Core 验证来源读取、原文、手动增删、外链目标和关闭；手机凭据能读远端正文，通用远端写入仍受原权限约束。Web 验证分组反馈、空状态菜单、增删、Escape 焦点归还、390px 面板与深色。未使用真实飞书/Slack 账号发送消息，连接器 permalink 行为通过模拟测试验证。

截图：[桌面实际界面](proposals/topic-sources/implemented-desktop.png)、[手机宽度](proposals/topic-sources/implemented-mobile.png)。交互参考 modern-web-guidance 的 hovercard 原则 “Only use hovercards to provide supplemental information”；必要的原文与操作采用显式点击浮层。

2026-12-07 补充：Inspiration 与普通项目统一在目录创建时初始化 Git。Core 启动补齐已有 Space 的 Inspiration；保存灵感不创建 Worktree，首次执行才创建。已有仓库的未提交改动保留。

## 2026-12-07 · Optional Git installation guidance

Devices reuses the approved settings list row for Git availability on the selected execution host. Missing Git exposes the platform-specific official installation guide and Check again. Desktop and Web share DeviceGit; preview data is explicitly labelled Demo status. No installer is executed. Verified against an isolated Core without Git, then after adding Git to its PATH, plus Web wide/narrow and light/dark layouts. Existing sessions keep their original directory; new tasks use Worktrees once Git is available.


## 桌面 Agent 按模型选择

[设置总览](proposals/agent-models/overview.png) · [模型与推理强度](proposals/agent-models/models.png)。合并执行机上各账号和兼容 API 的模型。选择推理强度后，只计算支持这个组合的来源。沿用 AgentPicker 的模型搜索、推理强度与权限菜单。右侧管理自动切换和备用 API，更多菜单保留启动参数和环境变量。示意图中的账号、模型和版本以执行机返回为准。

## 2026-12-08 · Agent 与模型

用户授权实现[统一设置页第二版](proposals/agent-models-unified-v2.png)。设备作用域覆盖安装、默认搭配与来源账号；已安装／可安装分组、安装日志、订阅账号排序、自动切换和默认保存使用桌面与 Web 共用组件。原生搭配保留直连。设计与接口差异记录在[方案](proposals/agent-models-unified.md)和 API Contract。桌面双 Host 与 Web 浅色／深色／窄窗检查通过，安装与默认配置、账号池切换及取消等待测试通过；真实订阅验收仍待 Cala 授权。[实际桌面截图](proposals/agent-models-implemented-desktop.png)。


## 2026-12-08 · Cala Setup

按用户确认的融合布局与果冻海全景实现 Setup，使用共享 React 组件替换启动权限弹窗。工具与 Agent、模型来源和可选桌面权限共用真实 Core 接口。桌面和 Web 构建同步；详细边界、验证与截图见 [实现记录](proposals/startup-guide/implementation.md)。

2026-12-11 · Agent 与模型只保留官方 CLI 订阅登录和 API 直连。ChatGPT 订阅仅用于 Codex，Claude 订阅仅用于 Claude Code。两者都支持 OpenRouter API。

## 2026-12-16 · 环境配置

沿用[连接器设计稿](proposals/startup-guide/connector-tabs.png)，按确认时的调整将第一步拆为「Agent」「工具」「连接器」三个标签，默认打开 Agent。「继续」依次前进，从连接器进入「账号与 API」。「上一步」按相反顺序返回。连接器标签右侧用[右图的浅色小胶囊](proposals/startup-guide/optional-badge.png)标明「可选」。连接器可跳过，名称旁的 ⓘ 展示用途，也可以稍后在「设置 → 连接」安装。

## 2026-12-16 · 桌面权限

[已安装时的授权方案（右图）](proposals/startup-guide/permissions.png) · [未安装时实测](proposals/startup-guide/microphone.png) · [深色实测](proposals/startup-guide/microphone-dark.png)

macOS 桌面版单独请求麦克风权限。仅在直连本机 Core 且已安装 CuaDriver 时显示「桌面操作」。按后续确认，未安装时隐藏该行，安装入口保留在「环境配置 → 工具」。配置权限时调用 CuaDriver 的原生引导，辅助功能与屏幕录制分别回读。所有授权都可跳过。

## Setup language map

- Approved [seven-language map concept](proposals/language-map/approved.png): no frequent-language row; fixed geographic markers with native language names, flags, and leader lines.
- Shared locale persistence; local Natural Earth outline; existing theme switch retained. [Scope and attribution](proposals/language-map/README.md).

## 2026-12-09 · 简洁配对与设备关系图

按用户最后确认：添加设备不使用贴图，采用简洁弹窗；设备页以统一 Cala 岛屿图标展示连接关系，不识别硬件型号。输入八位码自动连接，失败可编辑或重试，保留粘贴和 SSH 入口。设置页配对成功选中新设备，展示真实项目；首次 Remote 继续选择项目以完成初始化。

设备页同步 Core 状态（通常 5 秒，连接中 1 秒），离线分支为虚线并附文字状态；选中远端展示项目、开发工具和高级设置。窄窗改为纵向关系图。沿用 Base UI 的焦点管理，去掉抢先聚焦以恢复关闭后的焦点归还。

验收：共享构建、组件 TypeScript、3 项远程操作回归通过；真实 Chrome + Electron、三个隔离 Core 与 Cala Pair 实测八位码自动配对、项目导航、初次 Remote、生成/取消码、错误提示、焦点、390px 窄窗、浅深色、长设备名与真实断线状态。SSH 表单切换已验证，本轮未重新执行 SSH 安装。

[实际配对弹窗](proposals/remote-flow/implemented-web-code.png) · [设备关系与离线](proposals/remote-flow/implemented-web-map-offline.png) · [桌面深色](proposals/remote-flow/implemented-desktop-map.png)。

2026-12-09 补充：按用户纠正，去掉插画不等于去掉码格。配对码恢复为 4 + 4 独立视觉码格，中间短横线；底层保留单一原生文本输入，支持前导零、整码粘贴、点击数字替换、退格、全选及八位自动连接。实际 Chrome / Electron 与 390px 窄窗复测通过，初始焦点与关闭归还不变。遵循 modern-web-guidance `sms-otp-form` 的 “Always use a single `<input>` element”，未引入 SMS 服务。

设备关系图沿用已确认的[湖蓝光点动效稿](proposals/remote-flow/device-map-fiber.gif)。在线时五颗渐变光点沿授权方向移动，双向授权显示两束光。离线与减少动态效果下保留静态方向。

## 账号与 API · 更新添加流程

桌面端 Agent 设置与 Setup 共用独立弹窗，取代下方旧版「添加后单独登录」流程。列表保留来源、账号状态、优先级与操作入口。新增订阅账号时，在弹窗内发起登录，授权完成后原地显示可用的身份信息。用户点击「保存」后才加入列表并参与切换。取消时丢弃本次临时授权。添加和编辑 API、修改账号别名也使用独立弹窗。

## 2026-12-11 · 添加设备与订阅账号

Setup 只配置本机。设置 → 设备 → [添加设备](proposals/device-accounts/device.png) 使用 4 + 4 码格，支持直接粘贴，填满自动连接。反向授权默认关闭。SSH 保留在底部，返回后保留输入和开关状态。

[添加账号](proposals/device-accounts/desktopadd.png)时别名选填，按用户选择[添加后单独登录](proposals/device-accounts/desktopsaved.png)。自定义账号支持改名和[原地确认删除](proposals/device-accounts/desktopconfirm.png)。[等待授权](proposals/device-accounts/phonepending.png)时可以取消并重新登录。外部浏览器关闭标签页不会通知 CLI，Core 五分钟后停止未完成的等待。

实测 Electron、Chrome Setup、浏览器设置页缩至 390px 深色。手机紧凑导航未提供模型设置直达入口。设备配对使用真实 Core 与 Cala Pair，登录等待和取消使用隔离 Core 与可控 CLI 进程验证。

[Setup 首次配置](proposals/device-accounts/setup-first.png)与[多账号配置](proposals/device-accounts/setup-subscriptions.png)保留原有海湾背景、左侧步骤导航和底部操作区。仅在「账号与 API」内复用订阅组件。单个默认账号可直接登录。多账号可排序和自动切换，多个已登录账号只标记优先使用的一个。

[已登录账号](proposals/device-accounts/quota.png)显示邮箱和套餐，Pro 为紫色，Plus 为蓝色。[多周期额度](proposals/device-accounts/quota-accounts.png)在桌面与账号同行，每个周期显示一行。[窄屏](proposals/device-accounts/quota-mobile.png)下额度排在账号下方。重置时间按本地区域显示。多账号和双周期截图使用隔离测试账号。[真实订阅实测](proposals/device-accounts/setup-live.png)已遮盖邮箱，ChatGPT 返回周额度，Claude Max 的 `/usage` 仅确认订阅，未返回额度。

[账号与 API](proposals/device-accounts/setup-installed.png)。Setup 沿用原布局，按检测顺序显示已安装的 Agent。支持托管账号的来源显示订阅列表，其余来源通过「配置账号」打开执行设备上对应工具的授权流程。默认模型在设置中选择。API 选项取已安装 Agent 支持的并集。截图为隔离测试环境，额度为测试数据。

## 2026-12-12 · 手机跨项目看板

[确认稿](proposals/duo-outer-navigation/space-kanban.png) · [Duo 模拟器实测](proposals/duo-outer-navigation/space-kanban-duo.png)

- 手机导航顺序为「需要你」「看板」「项目」「搜索」。进入单项目后第四格切换为创建。普通手机竖屏用底栏，[Duo 内外屏](proposals/token-statistics/ios/README.md)用侧栏，Cala Bot 独立于胶囊。
- 「看板」汇总当前 Space 所有项目的未归档 Topic。初次进入优先展示有内容的「需要你」，其次为「工作中」「已完成」。窄屏可横滑或点按切列，宽屏并排。卡片显示项目图标与名称，同名的单个待处理任务可直接点橙色操作进入会话。
- 跨项目看板保留 Go To，单项目看板保留新建 Topic 按钮。两者复用同一份工作区快照和看板组件。
- [移动端色板与会话实测](mobile-palette.md)统一「需要你」、看板和会话里的审批与问答配色。

## 2026-12-13 · Duo 会话笔记本模式

[会话确认稿](proposals/duo-tabletop/session-concept.png) · [模拟器实测](proposals/duo-tabletop/README.md)

- iOS 原生端使用铰链状态和横向分隔区域定位折痕。会话记录在上屏滚动，下屏独立滚动审批和问答，输入框留在底部。
- 软件键盘占据下屏时，当前编辑的内容随可用视口上移。展开或旋转至左右折叠时恢复常规布局，沿用同一份会话表单。

## 2026-12-13 · 桌面端 Worktrees

[桌面端实测](references/worktrees-desktop.png) · 设置 → 设备 → Worktrees。仅桌面布局展示，选中执行机后可保存根目录、清空恢复默认或直接切换创建前 Fetch。移动布局保留开发工具，隐藏 Worktrees。截图使用隔离测试目录。

2026-12-31 · [工作树设置实测](references/worktree-expiry.png)。回收时间只显示「永久删除已合并的本地分支」，沿用通用设置的选择器。可恢复的目录回收由 Core 管理。

## 2026-12-14 · 已配对设备邀请新设备

[设计与实测图](proposals/remote-invite/README.md)。手机从设置直接邀请，电脑选中在线远端后邀请。2026-12-18 起，查看、切换和取消邀请的权限以[当前配对流程](../remote-pairing.md)为准。

## 2026-12-15 · 桌面项目行

[已确认的侧栏设计](proposals/project-topic-actions.png)。展开侧栏时，选中、悬停或键盘聚焦的项目行将数量替换为「⋯」和「＋」。更多操作复用项目右键菜单，加号直接打开该项目的新建 Topic 弹窗。单项目看板右上角也保留「＋」，和「⋯」、指标配置共用透明底图标按钮，悬停和聚焦时再强调。手机保留原入口。

## 2026-12-15 · 会话文件栏

[已确认的设计](proposals/session-tools/file-bar.png)。未选中标签与工作区同底色。文件栏展示执行机上的真实路径，可复制、刷新、切换 Markdown 预览与源码，保留批注。文件树显示仓库名。新工作目录按仓库名和易读英文名分层，现有会话沿用原路径。

## 2026-12-15 · 主会话图片

[已确认的桌面和手机弹窗](proposals/session-tools/image-dialog.png)。点击会话中的图片时在原会话上方居中查看，保留文件名、缩放、复位和关闭。点遮罩或按 Escape 也能回到原消息。右侧文件浏览继续使用原标签。

## 2026-12-15 · 会话文件编辑和 Diff

[已确认的编辑与对比视图](proposals/session-tools/edit-diff.png)。在当前标签切换预览、源码、编辑和 Diff，保留草稿。Diff 对比 HEAD，由自动保存或 ⌘/Ctrl+S 写回任务工作区。文件已在外部修改时保留草稿并阻止覆盖。

## 2026-12-15 · 设备操作

[已确认的设备页](proposals/remote-flow/device-actions.png)。刷新、配对码和添加设备放在标题右侧。配对码打开本机原有弹窗，添加设备仍用于连接另一台设备。只有本机时居中显示，有其他设备时沿用原来的连接图。设备页操作按钮沿用添加设备的字重。

## 2026-12-15 · 看板项目标签与 Space 名称

[项目标签定稿（左）](proposals/workspace-polish/topic-project.png)。跨项目看板在标题上方用 12px 中等字重的浅底标签标出项目，底色只包住图标和名称。标题保持 15px。按后续确认，项目名和 Topic 标题各占一行，超出显示省略号，悬停显示完整文字，标题保留选中复制。单项目看板只显示标题。

[Space 设置定稿](proposals/workspace-polish/space-name.png)。名称仅在输入框显示，清空时显示本地化的名称占位符，图标、名称框和保存按钮同排，宽度不足时保存按钮换到下方靠右。

## 2026-12-15 · 会话文件与连接

[文件检索与自动保存](proposals/session-tools/find-autosave.png)。点放大镜或按 ⌘/Ctrl+F 在当前预览、源码、编辑或 Diff 中查找。停笔 800ms 自动保存，切走时立即提交，标签显示状态。移除保存按钮，遇到外部冲突保留草稿。

[连接账号](proposals/workspace-polish/connection-dialog.png)。沿用订阅账号的分组标题，右侧放「＋ 添加机器人」。列表只显示已有机器人、连接状态和断开或重连操作。飞书与 Lark 共用扩展，选择平台后打开扫码弹窗，自动识别操作者和名称。Slack 直接打开凭据表单。用户也可直接向 Cala Bot 发起连接，在同一会话完成授权和核验，不创建 Topic。

连接设置中的机器人分组（[桌面](proposals/workspace-polish/connector-groups-desktop.png) · [iOS](proposals/workspace-polish/connector-groups-ios.png)）。飞书与 Lark 共用卡片顶部的透明图标。只显示有账号的平台，平台名用同色小标题，右侧接细分割线。组内头像和名称分别对齐，不重复平台图标或胶囊。Slack 直接列出机器人。

## 2026-12-15 · 会话补全

[已确认的输入区设计](proposals/session-tools/completion.png)。新建 Topic 和会话共用输入补全。创建前从所选设备的项目目录查找，切换项目后重置候选。在草稿中输入 `$` 或 `/` 检索技能，`@` 选任务文件。方向键切换，回车、Tab 或点按只插入，Esc 收起。Codex 回复后按轮次预测下一句，匹配输入开头时以灰字展示余下内容。Tab 或点按接受，未发送草稿留在本地。

## 2026-12-15 · 会话与 Agent

- [Agent 启动偏好](proposals/session-tools/launch.png)。确认后按反馈将默认权限并入现有模型选择器，展开区仅编辑启动参数与环境变量。按执行设备和 Agent 保存，已保存的变量只回传名称。版本号与名称左对齐，检测、更新和安装按钮桌面高 32px，模型与来源选择器高 36px，触控区至少 44px。
- [会话卡与会话标题](proposals/topic-arena/session-heading.png)。Topic 下展示会话，竞赛分组和普通会话分隔，竞赛字母跟随会话名。看板、搜索、协作、创建与进度均使用 Session ／会话。保留现有「＋」与竞赛入口，Task 仅作内部标识。
- 新建会话与新建 Topic 共用输入补全，执行设备与项目决定技能和文件的查找范围。

## 2026-12-15 · 文件右键菜单与批注

[文件编辑与预览菜单](proposals/session-tools/file-context-menu.png)。按后续确认，「查看批注」和数量保留在顶部工具栏，右键菜单只提供「添加批注」。Markdown 预览、源码、普通文本、编辑和文件内 Diff 共用操作。桌面选中后右键或按 Shift+F10，触屏选中后在底部添加。只读模式隐藏剪切和粘贴，有完整路径时可以复制路径。批注保存在当前标签，加入消息时附上原文和意见，交由用户发送。

## 2026-12-22 · 会话运行状态

[桌面与 iOS 设计稿](proposals/session-turns/live-progress.png)。执行过程在对话中用一行展示当前步骤，点击后查看详情，右上角同步显示运行动效。会话展示实际模型，切换生效后在消息中显示变化。图片直接展示，点击放大。向上滚动时自动加载历史并保留阅读位置。

## 2026-12-22 · Agent 设置与图片预览

[确认稿](proposals/agent-models/connections-preview.png)。Agent 使用机器人图标。订阅与 API 分组显示，API 行直接列出地址、适用的 Agent、本机用量和费用。点击铅笔编辑。自定义地址变更时需重新填写密钥。会话图片直接显示在半透明遮罩上，文件名、缩放和关闭按钮放在顶部悬浮工具条中。

## 2026-12-29 · 会话上下文窗口

新建话题与已有会话共用模型选择器。桌面使用新建话题的图标栏、搜索框、默认模型行和横排权限。iOS 保留纵向权限和 44 pt 点按区域。上下文窗口在模型列表及可选的速度控件下方。

默认 Auto 跟随来源。当前模型的原始窗口与 128k、200k、500k、1M 合并，去重后按数值升序排列。例如 272k 排在 200k 后面。预设和自定义值只允许收小。手动选择后同一行显示原始值和可用量。用量环以 Agent 实测为准。压缩阈值由 Codex 管理。详见 [API 说明](../api.md) 和 [CLI 用法](../cli.md)。
