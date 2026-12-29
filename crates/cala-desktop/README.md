# Cala GPUI 桌面开发

桌面客户端在这个独立的 Rust 工作区开发。Core 仍负责工作区、任务、Git、设备和操作回执。GPUI 负责窗口、交互、排版和本地草稿。

## 开始开发

从仓库根目录运行。需要稳定版 Rust、Node.js 22.13+（建议 24 LTS）和[平台构建依赖](../../scripts/desktop/README.md#构建)。

```sh
npm ci --ignore-scripts --prefix desktop
bash scripts/desktop/dev.sh check
bash scripts/desktop/dev.sh run
```

首行只在首次准备或 npm 锁文件更新后需要。构建读取桌面翻译、表情、图标和 Mermaid。Core 内嵌的桌面资源缺失或改动时，`run`、`build`、`ui` 会更新它们。`npm --prefix desktop start` 与 `bash scripts/desktop/dev.sh run` 使用同一条 GPUI 启动路径。任务浏览器另需 `npm ci --prefix crates/cala-core/browser` 和本机可用的 Chrome 或 Chromium。

**`run` 默认操作真实数据。** 本机已有 Core 时会复用，开发版重编不会替换运行中的 Core。验证新 Core 用 `ui`，它会建立隔离工作区、单独的用户目录和端口。旧版 Electron 本地草稿和布局不会自动导入。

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
| 历史与代码 | [transcript](src/transcript.rs) · [conversation](src/conversation.rs) · [syntax](src/syntax.rs) | 先合并事件和补页，再绘制可见内容。代码块与编辑器共用语法库 |
| 输入控件 | [ui/form](src/ui/form.rs) · [forms](src/forms.rs) | 字段、回车、输入法、焦点和按钮放在共享层，页面决定业务校验和请求 |
| 模型与权限 | [picker](src/forms/picker.rs) · [speed](src/forms/picker/speed.rs) · [window](src/forms/picker/window.rs) | `commit_agent_choice` 分派保存目标。`Kind::picker_only` 决定 Esc 关闭弹层还是退回表单 |
| 创建与发送 | [submission](src/forms/creation/submission.rs) · [delivery](src/delivery.rs) · [发送回执](src/delivery/receipts.rs) · [请求回执](src/api/receipts.rs) | 一次提交冻结模式、目标和分叉点。消息队列按任务排序，创建与启动各用一个操作编号 |
| 附件与草稿 | [attachment](src/attachment.rs) · [session/files](src/session/files.rs) · [drafts](src/session/drafts.rs) | 新建和发送复用选择与上传。普通和竞赛输入框同时显示待上传文件和撤回消息中已上传的附件 |
| 侧聊 | [side/request](src/side/request.rs) · [边界样例](../../scripts/desktop/side-cases.json) | 以整个 JSON 请求序列化后的字节数计限。保留当前问题，向前纳入连续完整问答，本机历史不删 |
| 工具与系统能力 | [tools](src/tools.rs) · [terminal](src/terminal.rs) · [surface](src/surface.rs) | 平台差异放在宿主适配层。网页和 PDF 在需要时挂载 |

[lib.rs](src/lib.rs) 组装每个窗口的 `Cala`。多个模块仍通过 `impl Cala` 编排 GPUI 调用。新页面的状态跟随页面生命周期，能直接测试的判断放在对应模块的普通 Rust 类型里。只有需要跨页面共享的对象才挂到窗口上。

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
bash scripts/desktop/dev.sh test forms::creation:: attachment:: api::receipts::
bash scripts/desktop/dev.sh ui drafts/topic creation/pending side
```

| 改动 | macOS 定向用例 |
| --- | --- |
| 会话目录、侧栏搜索与工具区 | `topic/directory` · `rail/directory` · `fullscreen/search` · `fullscreen/preferences` |
| 普通表单、模型、中文输入 | `agents/provider` · `configuration/keys` · `preferences/composition` |
| 退出与双栏 | `drafts/topic` · `drafts/answers` · `drafts/secret` · `drafts/held` · `drafts/modes` |
| 上传与撤回 | `attachments` · `creation/uploadRetry` · `creation/replaceFile` · `race/recall` |
| 创建和远端重试 | `creation/pendingRejected` · `creation/runRetry` · `remote/restore` · `remote/reconnect` |

Linux 的 `list` 按可用驱动筛选。跨平台窗口与截图使用 [Linux 专项脚本](../../scripts/desktop/README.md#linux-验收)。测试驱动从 [inspection](src/inspection.rs) 只读采集状态，用实际控件和 Core 结果断言。新增场景同时注册到 [check.cjs](../../scripts/desktop/check.cjs)。

[独立 CI](../../.github/workflows/gpui.yml) 检查 Mac、Linux 构建和定向逻辑。图形交互在本机验收。`PROFILE=release` 可测优化构建。需要和 Electron 正式比对时用[固定基线流程](../../scripts/desktop/README.md#mac-增量验收)，把日常结果与参照数据分开。
