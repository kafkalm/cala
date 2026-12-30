# Cala GPUI 桌面开发

桌面客户端在这个独立的 Rust 工作区开发。Core 仍负责工作区、任务、Git、设备和操作回执。GPUI 负责窗口、交互、排版和本地草稿。

## 开始开发

从仓库根目录运行。需要稳定版 Rust、Node.js 22.13+（建议 24 LTS）和[平台构建依赖](../../scripts/desktop/README.md#构建)。

```sh
npm ci --ignore-scripts --prefix desktop
bash scripts/desktop/dev.sh check
bash scripts/desktop/dev.sh run
```

首行只在首次准备或 npm 锁文件更新后需要。构建读取桌面翻译、表情、图标和 Mermaid。Core 可独立运行 `cargo build --locked --bin cala-core` 构建。`npm --prefix desktop start` 与 `bash scripts/desktop/dev.sh run` 使用同一条 GPUI 启动路径。任务浏览器另需 `npm ci --prefix crates/cala-core/browser` 和本机可用的 Chrome 或 Chromium。

**`run` 默认操作真实数据。** 本机已有 Core 时会复用，开发版重编不会替换运行中的 Core。验证新 Core 用 `ui`，它会建立隔离工作区、单独的用户目录和端口。旧版 Electron 本地草稿和布局不会自动导入。

同一个数据目录只运行一个 GPUI 进程。macOS 关窗后仍可从 Dock 重开，换版本前用 ⌘Q 完全退出旧进程。侧聊历史由会话执行端的 Core 保存。旧的 `desktop.json` 内嵌历史会先拆到 `desktop-side/`，首次打开对应侧聊时分批导入 Core，回读确认后才删除该会话的旧文件。升级前请备份两者。详见[升级和回退](../../docs/testing-and-release.md#升级和回退)。

## 改哪里

```mermaid
flowchart TB
    App["application · 窗口、平台、退出"] --> Shell["shell · 导航、渲染、轮询"]
    Shell --> Board["board · 看板与列表位置"]
    Shell --> Chat["session · 会话、双栏、竞赛"]
    Shell --> Forms["forms / settings · 表单与选择器"]
    Forms --> UI["ui · 共享控件、颜色、排版"]
    Board --> UI
    Chat --> UI
    Forms --> Files["attachment · 文件选择与上传"]
    Chat --> Files
    Chat --> Rail["directory / rail · 全屏会话栏"]
    Chat --> Tools["tools · 工作区与标签"]
    Tools --> Explorer["explorer · 文件树"]
    Tools --> Terminal["terminal · 终端"]
    Explorer --> API
    Terminal --> API
    Forms --> Drafts["草稿与偏好"]
    Chat --> Drafts
    Drafts --> Disk["desktop.json"]
    Chat --> History["侧聊 · 当前会话的可见问答"]
    History --> API
    Shell --> Sync["workspace · 快照、后台请求、查询缓存"]
    Forms --> Sync
    Chat --> Sync
    Sync --> API["api · 本地、跨设备、回执"]
    Files --> API
    API <--> Core["Cala Core"]
```

| 需求 | 从这里开始 | 修改边界 |
| --- | --- | --- |
| 窗口与导航 | [application](src/application.rs) · [shell](src/shell.rs) | 启动和订阅在 [bootstrap](src/shell/bootstrap.rs)，绘制在 [render](src/shell/render.rs)，轮询调度在 [poll](src/shell/poll.rs) |
| 话题卡片 | [cards](src/cards.rs) · [heading](src/cards/heading.rs) | 仅标题文字延迟 280 ms 折叠。双击恢复首击前状态并全屏打开。箭头和键盘立即切换。标题与会话行共用窄栏阈值 |
| 看板滚动和更新 | [board/layout](src/board/layout.rs) · [workspace/sync](src/workspace/sync.rs) | 一列拥有自己的卡片和列表。卡片重排后按话题 ID 恢复锚点，停在顶部时显示新内容 |
| 主会话与对比 | [session](src/session.rs) · [parallel](src/parallel.rs) · [race](src/race.rs) | 输入、附件和阅读位置属于会话。切栏先保存，预加载只读，回调用会话 ID 找回原对象 |
| 话题搜索和会话目录 | [directory](src/directory.rs) · [rail](src/directory/rail.rs) | 两处共用索引和四个筛选项。先按关键词计数，再筛选。未读只改变排序。列表的行距计入测量高度，键盘焦点按会话 ID 跟随 |
| 全屏与文件树 | [rail](src/directory/rail.rs) · [tools](src/tools.rs) · [explorer](src/explorer.rs) | 用工作区宽度决定是否默认展开。会话布局用扣除左栏后的 `stage_width`。标题栏打开工具菜单，快捷键与菜单首项共用 `toggle_tools` |
| 删除与恢复 | [deletion](src/git/deletion.rs) · [retention](src/settings/worktree/retention.rs) | Core 提供删除范围和版本。确认前可取消，成功后才清理本地队列与标签 |
| 定时任务 | [scope](src/schedules.rs) · [editor](src/bot/schedules.rs) · [delivery](src/delivery/receipts.rs) | Topic、会话和 Bot 共用规则编辑器。Esc 先取消输入法组词，再逐层退出。跨空间先等目标快照。当前轮属于计划时，追加消息排队 |
| Bot 发送与重试 | [sending](src/bot/sending.rs) · [回执](src/api/receipts.rs) | 草稿可以随设备切换。发送时固定项目、空间、会话和引用，成功后只清除对应输入 |
| 历史与代码 | [transcript](src/transcript.rs) · [conversation](src/conversation.rs) · [syntax](src/syntax.rs) | 先合并事件和补页，再绘制可见内容。代码块与编辑器共用语法库 |
| 输入控件 | [ui/form](src/ui/form.rs) · [forms](src/forms.rs) | 字段、回车、输入法、焦点和按钮放在共享层，页面决定业务校验和请求 |
| 模型与权限 | [picker](src/forms/picker.rs) · [speed](src/forms/picker/speed.rs) · [window](src/forms/picker/window.rs) | `commit_agent_choice` 分派保存目标。`Kind::picker_only` 决定 Esc 关闭弹层还是退回表单 |
| 创建与发送 | [submission](src/forms/creation/submission.rs) · [delivery](src/delivery.rs) · [发送回执](src/delivery/receipts.rs) · [请求回执](src/api/receipts.rs) | 一次提交冻结模式、目标和分叉点。消息队列按任务排序，创建与启动各用一个操作编号 |
| 附件与草稿 | [attachment](src/attachment.rs) · [session/files](src/session/files.rs) · [drafts](src/session/drafts.rs) | 新建和发送复用选择与上传。普通和竞赛输入框同时显示待上传文件和撤回消息中已上传的附件 |
| 侧聊 | [side/request](src/side/request.rs) · [边界样例](../../scripts/desktop/side-cases.json) | 按主机与会话读取 Core 历史，提问只提交当前问题。Core 选择最近的完整问答。桌面只保存草稿和标签状态，导入旧记录后需回读确认 |
| 工具与系统能力 | [tools](src/tools.rs) · [terminal](src/terminal.rs) · [surface](src/surface.rs) | 平台差异放在宿主适配层。网页和 PDF 在需要时挂载 |

[lib.rs](src/lib.rs) 组装每个窗口的 `Cala`。多个模块仍通过 `impl Cala` 编排 GPUI 调用。新页面的状态跟随页面生命周期，能直接测试的判断放在对应模块的普通 Rust 类型里。只有需要跨页面共享的对象才挂到窗口上。

## 开发规范

改动前先找上表中已有的入口，对照[数据归属评审](../../docs/desktop-gpui/ownership.md)。评审时先回答三个问题。谁拥有这份状态？用户切走后结果写到哪里？重试或重启会发生什么？

| 改动 | 约定 | 验证 |
| --- | --- | --- |
| 文件与包 | 按变化原因拆同目录的子模块。让请求构造、状态转换和合并规则可以脱离窗口测试。内部类型优先私有或 `pub(super)`。已有第二个调用方且语义相同时再提取共享逻辑。独立构建、跨包调用或平台依赖隔离有实际收益时再拆 crate | 新规则能用输入和预期结果写单测。改一个业务判断无需同步修改多个视图 |
| 页面与资源 | 常规跳转走 `go`，工具和会话自行管理焦点时复用 `change_page`。按带主机信息的会话 ID 管理在途结果和终端。保留必要的资源，离开话题、删会话、关标签时释放对应部分 | 从远端设置走快捷键和原生菜单。切换 A → B → A，验证进程、输入和焦点 |
| 列表与输入 | 选择跟随稳定 ID。后台刷新丢失投递目标时保留输入并等待重选。明确的筛选操作可重设候选。列表展示的提醒状态和 Core 的执行状态分开判断 | 改变排序、让目标下线或归档，再按回车。检查 Core 收到的目标、次数和内容 |
| 异步与重试 | 读请求按写入位置用 `latest_job`。写请求冻结目标和正文，持久化队列或创建草稿时先存回执编号。回执未明沿用原编号，明确拒绝后再换号。表单可用 `RetryKey`，会话消息走 `delivery` | 分别截断响应、模拟明确拒绝和写盘失败。要能确认没有重复创建、越过队头或清掉后续输入 |
| 本地数据 | 兼容旧结构并用旧样本回读。历史和临时缓存不随每次按键写入。落盘失败保留原数据和重试入口。密码、令牌不进入草稿、日志或截图 | 未等自动保存就退出并重开。分别验证正常、损坏和迁移中断的文件 |
| 界面与性能 | 字号、字重、图标、输入法、滚动条先复用 `ui` 和共享资源。缓存只随相关输入失效。给交互项稳定且独立的 ID，避免整组共用 hover 或动画状态 | 实际尺寸检查中英文、窄窗和长内容。滚动、增量更新和单项悬停时确认相邻项保持稳定 |

提交前运行受影响的交互场景和完整 Rust 单测。新增回归用例优先按可访问名称操作，用状态等待替代固定延时。断言最终落盘或 Core 结果，尤其是迟到回调和重启。只有截图或几何位置本身是验收对象时，才依赖对应的窗口条件。性能结论注明数据量、构建模式、焦点和可见性。

## 两个常见改动

### 增加表单字段

以项目仓库地址为例，从 [begin_form](src/forms.rs) 找 `Kind::Project` 的字段列表。单行输入通过 `ui::form::entry` 初始化，`bind` 在忙碌和中文组词时跳过回车提交。弹窗可沿用 [账号](src/settings/accounts.rs)、[API](src/forms/provider.rs) 和 [Slack](src/settings/connections.rs) 使用的 `fields`、`field`、`input`、`sheet` 和 `submit_button`。

页面在 [navigation](src/forms/navigation.rs) 里完成布局、`valid_project` 和 `new_project`。失败保留输入和重试入口，成功后再关闭。新增翻译同步更新 [七种语言](../../desktop/src/i18n/locales)。

### 读取或修改 Core 数据

- **可覆盖的读取**用 [load / latest_job](src/workspace/jobs.rs)。键标识最终写入位置，切换设备或页面时用 [Queries](src/workspace/queries.rs) 的 `remove` 或 `remove_where` 同时取消旧结果的写入资格。显式 `insert` 也会让旧读取失效。需要区分“未加载”和“加载后为空”时用 `loaded`。
- **会产生副作用的操作**走 `job` 或 `mutate_result`，每个回执都要处理。HTTP 202、连接丢失或中转失败时保留原编号和草稿。确认请求被拒后才能按同样内容生成新编号。创建成功后，启动失败应进入已创建的任务。
- **本地输入**用 `draft_timer` 合并保存。新建表单等待 300 ms，主输入和侧聊共用 350 ms 计时。切换会话、关窗或退出时读取最后的输入并写入[偏好文件](src/preferences.rs)。密码答案不落盘。新持久化字段要能读取旧草稿。

## 增量验收

```sh
bash scripts/desktop/dev.sh list
bash scripts/desktop/dev.sh test
bash scripts/desktop/dev.sh test forms::creation:: attachment:: api::receipts::
bash scripts/desktop/dev.sh ui drafts/topic creation/pending side
```

| 改动 | macOS 定向用例 |
| --- | --- |
| 会话目录、侧栏搜索与工具区 | `topic/directory` · `rail/directory` · `fullscreen/search` · `fullscreen/preferences` |
| 普通表单、模型、中文输入 | `agents/provider` · `configuration/keys` · `preferences/composition` |
| 退出与双栏 | `drafts/topic` · `drafts/answers` · `drafts/secret` · `drafts/held` · `drafts/modes` |
| 本地存储与迁移 | `drafts/storage` · `creation/storage` · `creation/destination` · `side` · `connection/default` |
| 终端与流式历史 | `rail/terminal` · `tools/terminal` · `history/latest` |
| 转发与投递 | `forward/vanished` · `forward/reminder` · `forward/draft` · `forward/queue` |
| 设备、Bot 和计划 | `remote/receipt` · `remote/retry` · `bot/respond` · `schedules/sessionInterval` |
| 上传与撤回 | `attachments` · `creation/uploadRetry` · `creation/replaceFile` · `race/recall` |
| 创建和远端重试 | `creation/pendingRejected` · `creation/runRetry` · `remote/restore` · `remote/reconnect` |

Linux 的 `list` 按可用驱动筛选。跨平台窗口与截图使用 [Linux 专项脚本](../../scripts/desktop/README.md#linux-验收)。测试驱动从 [inspection](src/inspection.rs) 只读采集状态，用实际控件和 Core 结果断言。新增场景同时注册到 [check.cjs](../../scripts/desktop/check.cjs)。

[独立 CI](../../.github/workflows/gpui.yml) 检查 Mac、Linux 构建和完整 Rust 单测。图形交互在本机验收。`PROFILE=release` 可测优化构建。需要和 Electron 正式比对时用[固定基线流程](../../scripts/desktop/README.md#mac-增量验收)，把日常结果与参照数据分开。
