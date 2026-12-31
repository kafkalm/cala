# HTTP API v1

Except for host identification at `GET /v1/pairing/host` and the one-time exchange at `POST /v1/pairing/claim`, all routes require `Authorization: Bearer <token>`. Request bodies are limited to 128 KiB. Successful calls return 200. Creation/run returns immediately; execution progresses through persisted events. Agent communication uses agent-specific bidirectional JSON-lines over stdio; client transport remains authenticated HTTP plus cursor polling.

Host-only management routes return 403 for a valid paired device and 401 for missing, invalid or revoked credentials. A paired client keeps its session after a 403.

| Method | Route | Body / response |
| --- | --- | --- |
| GET | `/health` | Host liveness |
| GET | `/v1/git/worktrees` | Execution host settings `{root:string|null, default_root:string, fetch_before_create:boolean, merged_branch_expiry_days:number}`. |
| PATCH | `/v1/git/worktrees` | Send any subset of `root` (absolute path or empty string to reset), `fetch_before_create` (boolean), `merged_branch_expiry_days` (3, 7, 14, 30 or 0 for never). Returns the saved settings. |
| GET | `/v1/git/worktrees/expiry?days=7` | Preview local branches whose checkout has already been removed. Returns `{cleanup:[…]}` without changing the setting or deleting branches. |
| GET | `/v1/git/worktrees/usage` | On-demand `{count,bytes,topics:[{id,title,project,status,count,bytes}],cleanup}` for managed checkouts on the execution host. Topics are sorted by bytes descending and include previous roots and race checkouts. Settings opens with `?cached=true` to reuse per-checkout measurements. Each checkout has a five-minute cooldown after a successful scan. macOS tracks changes via FSEvents and remeasures changed checkouts on the first request after cooldown. Other hosts reuse measurements for up to 15 minutes if Topic activity and root modification time are unchanged. Omit `cached` to force a refresh even during cooldown. While scanning, returns `{scanning:true,count,entries}` with completed checkouts and the running number of filesystem entries visited, including the current checkout. Continue with `?poll=true` until `bytes` is present. Unix counts allocated blocks once per hard-linked file. Does not follow symlinks or include the shared Git object database. |
| GET | `/v1/git/versions` | Check the execution host’s Git package manager. Returns `supported`, current and optional target version, command and operation. |
| POST | `/v1/git/update` | Update Git through its detected package manager, then recheck the version. The host tracks the job across page changes. |
| GET | `/v1/git` | Live execution-host probe: `{installed:boolean, version:string|null, platform:string}`. Also available through `/v1/hosts/{id}/git`. |
| GET / POST | `/v1/providers` | List or create named model providers on this host. See [Model providers](#model-providers). |
| GET | `/v1/providers/usage` | [Subscription quotas and locally recorded API usage](#provider-usage) on this execution host. |
| PATCH / DELETE | `/v1/providers/{id}` | Rename, rotate the API key or remove a saved provider. |
| GET | `/v1/agents` | Adapter IDs, custom display name, source (`builtin`, `registry`, `local`), transport (`app-server`, `stream-json`, `acp`), defaults and capabilities. Use installations for executable status. |
| GET | `/v1/agents/registry` | Official ACP entries for this executor, excluding built-in presets. Returns `platform` and `agents` with ID, version, distribution, author, repository and registration status. |
| POST | `/v1/agents/registrations` | Send `{"source":"registry","id":"…","version":"…"}` or `{"source":"local","name":"My Agent","command":"/path/to/executable","arguments":"acp","environment":{"NO_COLOR":"1"}}`. Omit `version` to install the latest registry release. An explicit version must match the registry. Arguments and environment are optional and use the same launch settings as subsequent edits. Installation responses expose variable names only. Returns `{id,installed:true}` only after ACP v1 initialization. |
| DELETE | `/v1/agents/registrations/{id}` | Remove a registered agent and its managed package on this executor. Keeps historical sessions and local programs. |
| GET | `/v1/snapshot` | All local projects, topics, tasks and open requests. The legacy CLI view includes archived topics. Use `?active=true` for an active board. |
| GET | `/v1/spaces/{id}/archive` | Archived titles on this executor, 50 per page. Filter by `project_id` or `q` and continue with the last row’s `before_ms` and `before_id` when `more` is true. |
| POST | `/v1/projects` | `{name, icon?, workdir?, clone_url?, space_id?, default_agent?, default_model?, default_reasoning_effort?, default_service_tier?, default_provider_id?}`. With `clone_url`, Core runs Git clone before registering the project. HTTP(S), SSH and `git@host:path` addresses use the host’s Git credentials. Omit `workdir` for a managed checkout or supply an absolute, unused destination under an existing directory. Without `clone_url`, an explicit `workdir` selects an existing folder. |
| PATCH | `/v1/projects/{id}` | Update `icon`, `default_agent`, `default_model`, `default_reasoning_effort`, `default_service_tier`, `default_provider_id`. All appear in Project snapshots. |
| GET | `/v1/project-sessions` | Supply `project_id` or the exact original `workdir`. Returns an array of `{project_id, task_id, title, agent, native_session_id, cwd}` ordered by latest session open. Includes archived Tasks and prior Agents after handoff. |
| GET | `/v1/project-sessions?project_id=…&history=linked` | Search Cala sessions using optional `search` and `cursor`. Returns `{items,next}`. Pass an item's `ready` for paginated read-only history. |
| GET | `/v1/project-sessions?project_id=…&history=codex` | Search the current account on this executor in the project and its Git worktrees. Pass `thread` and `account` together for `{messages,next,files}`. Only completed replies have a selectable `turn`. |
| GET | `/v1/project-sessions?project_id=…&history=local` | Search installed Claude, OpenCode, Pi, DeepSeek Harness and Antigravity profiles on the executor. Optional `search` and `cursor`. Returns `{items,next,unavailable}` with up to 20 items, excluding already linked sessions. |
| GET | `/v1/project-sessions?project_id=…&history=AGENT&thread=…&account=…` | Pass the item's `agent` as `history` (`claude`, `opencode`, `pi`, `dsh` or `agy`). Returns `{messages,next,files}`. Use `next` as `cursor` for earlier messages. Only completed answers have a selectable opaque `turn`. |
| POST | `/v1/topics/start` | Use `from_session: {agent?,thread,account,turn,cursor?,commit}` from the selected reply and file preview with `project_id`, `title` and `prompt`. Core rechecks the account, project, selected reply and commit. Codex (default) forks natively. The other five start a fresh session with the visible conversation through that answer, bounded to 48,000 characters. All use a separate checkout at the displayed commit. Uncommitted changes stay in the original directory. |
| POST | `/v1/topics` | `{project_id, title, prompt?, orchestrate?}`. Save a draft. |
| POST / DELETE | `/v1/topics/{id}/archive` | Archive / restore. Returns `{id,status,archived_at}`. Repeating archive preserves its timestamp. Restore before starting another turn. |
| POST | `/v1/topics/start` | Default create-and-start operation. Same fields as topic creation plus optional agent/model/permission_mode/commander. With `auto_title: true`, the supplied title is provisional. Core asks the entry Agent to name the Topic from the original prompt in the background and keeps any manual rename. Returns `{topic, task}`. |
| POST | `/v1/topics/{id}/run` | `{}` or `{agent?, provider_id?, model?, permission_mode?, commander?}`. Starts the entry Task and returns it. |
| GET | `/v1/agents/{agent}/models` | Discover selectable models on this execution host. |
| POST | `/v1/tasks` | `{topic_id, title, prompt, child?, parent_task_id?, collaborate?, commander?, agent?, provider_id?, model?, permission_mode?}`. With `collaborate=true`, `commander` overrides the project default for this session only. The worker defaults to the project Agent. |
| GET | `/v1/tasks/{id}` | Task and Session. `session.active_turn_id` is null when idle or starting. Use `?metrics=true` for just the current turn ID, context usage and output rate fields under `session`. |
| GET / PATCH | `/v1/session-retention` | Executor trash policy and recoverable sessions. PATCH `{"trash_days":7}` (1–3650). Recalculates deadlines from deletion time. |
| POST | `/v1/session-trash/purge` | Permanently mark a trashed Task or Session with `{"task_id":"ID"}`, or empty the executor’s trash with `{"all":true}`. Returns `queued`. Restore is immediately unavailable. Physical removal runs in batches. |
| DELETE | `/v1/tasks/{id}` | Hide an idle ordinary session or child until its retention deadline (default 30 days). By default requires no children or dependent forks. GET with `?delete_preview=true` returns `{sessions:[{id,title,fork,schedule_count,blocked}],revision}` in creation order. DELETE with `?cascade=true&expected=REVISION` includes all visible descendants and dependent forks once and returns the affected `sessions` too. A changed selection (when expected is supplied) or any blocked member rejects the entire write with 409. Excludes race entries, commanders and workers. Accepts Task or Session ID. Returns `{task_id,deleted:true}`. Keeps the Topic, files and native transcripts. Deleting the entry resets `entry_task_id` to null. Core purges expired sessions in batches. Archiving never starts this timer. The original Topic prompt and previously recorded operation receipts can still contain the initial request. |
| GET | `/v1/tasks?topic_id={topic}&deleted=true` | Recoverable sessions only. Returns IDs, title, status, `deleted_at` and `purge_at` in Unix seconds. |
| POST | `/v1/tasks/{id}/restore` | Restore by Task or Session ID. Restore parents first. Keeps any replacement entry and never starts a turn. Returns `{task_id,restored:true}`. |
| POST | `/v1/tasks/{id}/run` | Start queued task; retry failed/interrupted task only if no native session ID exists |
| POST | `/v1/tasks/{id}/reply` | `{prompt,expected_idle?,attachments?}` starts the next turn when idle. An active turn can accept steering unless `expected_idle` is true. |
| POST | `/v1/tasks/{id}/session/restore` | Compatibility endpoint. Returns false without starting an agent or touching the checkout. |
| POST | `/v1/tasks/read` | Send a map of task IDs to the `unread_event` IDs from the board snapshot. Clears only matching completions on this executor. Paired clients share read state. |
| PATCH | `/v1/topics/{id}` | Rename with `{title}`. Include both `project_id` and `previous` to check the prior title. |
| POST | `/v1/tasks/{id}/read` | Mark the session read. For a delayed acknowledgement use `/v1/tasks/read` with the observed event ID. |
| POST | `/v1/tasks/{id}/reply-review` | Send `{completed_event}` to mark the latest completed turn as Needs You. Send `{review, dismissed}` with the current `attention.id` and a boolean to dismiss or restore a reminder. A stale ID fails. Send `{current:true,dismissed}` to act on the current reminder. No message is sent. |
| POST | `/v1/tasks/{id}/steer` | `{prompt, expected_turn_id}`; never silently starts a new turn |
| POST | `/v1/tasks/{id}/interrupt` | Interrupt the active turn. Observe the interrupted status through events or the Task endpoint. |
| POST | `/v1/tasks/{id}/resume` | Continue an interrupted Task in its original Session. Other states return 409. |
| GET | `/v1/device/processes` | Host only. Local Core inventory `{processes:[{pid,name,group,cpu,rss_kib,owner?,stop?,ports?}],sessions:{[owner]:{title,topic,space}}}` across all spaces. Pass `?ports=true` for listening TCP ports. Groups are `cala`, `agent`, and `terminal`. CPU is per core. Electron adds its own processes and browser pages locally. |
| POST | `/v1/device/processes/stop` | Host only. Send `{owner,request:{pid,target,tree:false,force?}}` with the row’s owner and stop key. An empty owner denotes a global terminal. Same instance checks and force confirmation as the task endpoint. |
| GET | `/v1/tasks/{id}/session/processes` | Executor snapshot `{processes:[{pid,parent,kind,name,cpu,rss_kib,ports,stop,tree,count}]}`. TCP ports are collected for controllable children. Nullable opaque keys `stop` and `tree` select one process or its exact subtree of `count` processes (including itself). Parents precede children. Each registered root has `parent:null` and its subtree has kind `agent`, `side` or `terminal`. Only executable basenames are returned. CPU is the host's `ps %cpu` and RSS is in KiB. An idle released session with no other roots returns an empty list. [Scope and measurements](session-processes.md). |
| POST | `/v1/tasks/{id}/session/processes/stop` | Send `{pid,target,tree,force?}`. For `tree:false`, use the row’s `stop` key as `target`. For `tree:true`, use its `tree` key. Omit `force` on the first request. Returns `{force:null}` on exit. A non-null `force` token can be sent with the same selection after separate confirmation. On 409 refresh and reselect. A subtree may have partially exited. Remote writes require a UUID Idempotency-Key, distinct for each confirmed action. |
| GET / PUT / PATCH | `/v1/tasks/{id}/session/config` | Read settings, replace the selection (PUT), or update provider, model, effort, speed and context window independently (PATCH) for the next turn. |
| GET | `/v1/tasks/{id}/requests` | `{requests}`; pending approvals and user questions |
| POST | `/v1/tasks/{id}/requests/{request-id}/respond` | `{response: ...}`; see below |
| GET | `/v1/events?task_id=ID&tail=true` | Most recent 100 task events in ascending order. Use exclusive `before=ID` for older pages, or `after=ID` to follow new events. The response echoes `task_id`. A `reset` flag means the saved cursor is beyond the current task history. Use `requests=true` to read open requests in the same call. An unanchored reconnect with `after` and `resume=true` returns `rebased:true` and the latest 100 events if more than 100 were missed. Earlier events remain accessible with `before`. |
| GET | `/v1/events?after=0` | `{events, next_cursor}`; ascending IDs, up to 500 per page |

## 选择执行设备

设备选择器展示本机和 `GET /v1/peers` 返回的已配对 Core。选择本机时使用 `/v1`。选择远端时使用 `/v1/hosts/{host_id}` 作为以下调用的前缀：

1. `GET {prefix}/snapshot` 选择目标机上的 Project。模型目录同样从目标机的 `GET {prefix}/agents/{agent}/models` 获取。
2. 默认调用 `POST {prefix}/topics/start` 一次，保存 Topic 并提交入口 Task 的启动意图。仅存草稿时调用 `POST {prefix}/topics`，以后可以单独运行。
3. 返回的 `task.id` 用于中断和继续。后续操作始终使用同一执行机的前缀。

远端每个 POST 都需要独立的 UUID 作为 `Idempotency-Key`，重试该操作时复用。已有 Topic 使用创建它的主机。当前跨机引用是 `(host_id, topic_id)`，仓库、worktree 和 Session 均留在执行机。尚无在既有 Topic 下把单个 Task 派到另一台机器的映射。

## Topic 创建与运行

| 用户操作 | 前端依次调用 |
| --- | --- |
| 保存想法 | `POST /v1/topics` |
| 创建并开始 | `POST /v1/topics/start` 一次，返回 Topic 和入口 Task |
| 稍后开始 | 对已保存的 Topic 调用同一个 run 接口 |
| 会话发起协作 | `POST /v1/tasks` 默认创建顶层会话。当前会话在同 Topic 创建从属任务时传 `child: true`（CLI 用 `cala task create --child`），Core 记录 `session.child` 事件（`task_id` 指向子任务）。子任务返回 `parent_task_id`，仍独立运行、等待和追问。 |
| 手动添加并启动一项 Task | `POST /v1/tasks`，然后 `POST /v1/tasks/{id}/run` |

仅保存草稿后 `entry_task_id` 为 null，首个 run 用 prompt（省略时用 title）创建入口 Task 和 Session。重复或并发请求返回同一个入口 Task；已经启动的 Task 不会再执行一轮。入口 ID 会出现在 Topic 快照里。如果 run 失败，保留已创建的 Topic。指挥模式在 Topic 上设 `orchestrate: true`，协作时顶层字段指定执行者，`commander` 对象指定指挥者。两者都支持 `agent`、`provider_id`、`model`、`reasoning_effort` 和 `permission_mode`。省略 `commander` 时读取项目配置，兼容旧字段 `commander_permission_mode`。支持代我审批的 Agent 默认使用 `approve_for_me`。

合并接口在同一 SQLite 事务保存 Topic、Task、Session、运行意图和成功回执。响应表示已受理；Agent 后续执行结果通过 Task 或事件读取。网络重试复用同一个 Idempotency-Key。中断针对单个 Task；收到 interrupt 回执后，等状态变为 interrupted 再 resume。继续会开启下一轮，使用同一个 Cala Session、原生会话和工作区，已失效的审批不会自动批准。若 CLI 尚未建立原生会话，则沿用原任务指令启动。

新 Task 在使用 创建表单通过执行机 `GET /v1/projects/{id}/branches` 读取 `{current,local,remote}`，加 `?refresh=true` 查询远端最新分支列表。名称示例为 `main`、`origin/feat/cart`。向 `POST /v1/topics/start` 或 `POST /v1/tasks` 传入 `base_branch`（完整的 `refs/heads/…` 或 `refs/remotes/…`）时，以选定提交为起点。远端分支先单独拉取，失败时中止创建。新会话显式选分支时独立使用工作区，后续默认会话仍沿用 Topic。竞赛使用 `race.base_branch`，所有参赛者从同一提交开始。Fork 与指挥官派发的竞赛沿用来源工作区。

Project 默认 Agent 时继承 `default_model`，显式指定的模型优先。PATCH 传 `default_model: null` 可清空，切换默认 Agent 时省略模型也会清空。项目的默认推理强度用 `default_reasoning_effort` 设置，传 `null` 可清空。更换 Agent、连接或模型时，未指定新强度则清空原值。已有 Session 保留创建时的模型和强度。

Topic 的 `status` 由执行机 Core 计算。桌面、Web、CLI 和 Connector 读取同一字段。已归档为 `archived`，`archived_at` 为 Unix 毫秒。未归档时，任一 Task 等审批、等回复、失败或中断，对应 `needs_you`；至少有一个 Task 且全部完成，对应 `done`；其余为 `working`，包括草稿。恢复归档后立即按当前 Task 状态计算。归档时保留正在执行的任务和 worktree。

快照中未归档、已开始且使用隔离工作目录的 Topic 可带独立的 `git` 字段。没有代码变化时省略。同一 Topic 的 Task 共享 Git 状态。工作区的「未合入」只统计 `status=done` 且 `git.state` 为 `dirty`、`pending` 或 `unpushed` 的 Topic。

| `git.state` | 含义 |
| --- | --- |
| `checking` | 首次检查或执行状态变化后等待刷新 |
| `dirty` | 有未提交改动，包含暂存和未跟踪文件 |
| `pending` | 尚未确认目标分支包含当前 Topic 的改动 |
| `unpushed` | 本地主干已包含，远端主干尚未包含 |
| `merged` | 目标分支已包含当前提交或等效改动，工作目录干净 |
| `unknown` | 无法核实，例如远端不可达、分支已切换或旧分支缺少起点 |

有提交时 `oid` 为 Topic HEAD。`dirty` 状态下能识别目标分支时也会返回 `target` 和 `local`，无需拉取远端。`target` 给出目标分支名，`local` 表示仓库无远端，使用本地分支。优先使用 origin 或首个远端的默认分支，缺少默认分支引用时依次查找 main、master。无远端且没有这两个分支时使用项目检出的分支。

优先检查提交祖先关系。若提交被改写，先从本地目标分支的 reflog 定位 rebase 前后的提交。缺少记录时，在本地和远端目标分支最近 256 条非合并提交中，按作者邮箱、原始作者时间和标题筛选候选。两条路径均需核对完整改动和候选提交的可达性。最后检查 Topic 从共同祖先以来改动的所有路径是否与目标分支完全一致，覆盖部分 squash 场景。证据不足时保留未合入。核验不写入合入记录，返回的 `oid` 始终指向 Topic 自己的提交。

执行机首次读取看板时异步检查 Git，之后复用项目内存缓存。普通文件变化按 Topic 合并，只保留最后一次写入时间。运行中或已有未提交改动的 Topic 停写 2 秒、距上次检查至少 5 秒后才复查。其他 Topic 停写 500 毫秒、距上次检查至少 2 秒后复查。

持续写入期间，已显示未提交的 Topic 不再因普通写入复查。其他 Topic 若有待处理的写入，距上次检查满 30 秒后会在下次读取看板时检查，以便发现未提交改动。没有写入时，这条规则不触发检查。

索引、HEAD 和分支引用变化无需等停写，项目内文件系统事件触发的检查批次至少间隔 500 毫秒。会话结束时处理尚未检查的写入，已有最新结果时直接复用。只有目标分支变化时，复用已知的 Topic 提交判断合入状态。本地 main 单独移动时，保留远端已确认的合入结果。自动清除合入提醒前会再核验工作目录和 HEAD，有新事件或远端数据过期时保留提醒。

待核实的 Topic 独立重试，等待时间从 30 秒开始逐次翻倍，最长 5 分钟。自身发生变化可提前检查，其他 Topic 的普通文件变化不影响重试时间。监听器报告事件丢失时重新检查项目，无法启动监听时在读取看板时每 5 分钟重试。

远端推送不会直接产生本机事件。新提交、未合入、待推送或有待清除合入提醒的 Topic 共用项目的目标分支 fetch。成功后 90 秒内复用，失败后 30 秒内不重试。其余已合入的 Topic 不触发周期性 fetch。切换项目、恢复可见、重新聚焦或联网时，客户端在下次看板请求附带 `git_focus`（项目 ID 或当前 Space 的 `ALL`），已合入且远端缓存过期时也会核验一次。此参数可与 `revision` 或 `progress_key` 同用。

远端不可达时可用上次获取的跟踪引用核验并标记 `stale: true`。远端历史改写后跟踪引用也可回退，只更新对应的 `refs/remotes/…`，不改动本地分支或工作目录，不自动提交、合并或推送。此检查与下文的创建前 Fetch 开关独立。

执行机有可用 Git 时，Inspiration 与普通项目统一在目录创建时初始化 Git 并建立首个基线提交。默认 Space 在 Core 启动、其他 Space 在创建接口返回前完成初始化；已有 Space 的 Inspiration 在启动时补齐。保存 Topic 不创建 Worktree，首次执行才创建；已有提交的仓库不会自动提交后续改动。

创建表单通过执行机 `GET /v1/projects/{id}/branches` 读取 `{current,local,remote}`，加 `?refresh=true` 查询远端最新分支列表。名称示例为 `main`、`origin/feat/cart`。向 `POST /v1/topics/start` 或 `POST /v1/tasks` 传入 `base_branch`（完整的 `refs/heads/…` 或 `refs/remotes/…`）时，以选定提交为起点。远端分支先单独拉取，失败时中止创建。新会话显式选分支时独立使用工作区，后续默认会话仍沿用 Topic。竞赛使用 `race.base_branch`，所有参赛者从同一提交开始。Fork 与指挥官派发的竞赛沿用来源工作区。

Project 默认 Agent 为 `codex`。新 Topic 默认请求 Worktree，无需开关；旧客户端提交的 `worktree` / `default_worktree` 选项不再改变该行为。`default_worktree` 响应字段保留为 true 以兼容旧客户端。同一执行机上该 Topic 的 Task 和指挥官默认共享 `<root>/<repository>/<name>`，例如 `worktrees/seller_data_harness/finback`，根目录在创建 Topic 时确定，默认为 `CALA_DATA_DIR/worktrees`，首次执行创建分支 `cala/<name>`。同仓库的名称依次避开已分配的名称，必要时附加数字。Race 使用 `race-<name>-<序号>`。升级保留历史 Topic 的 `<root>/<topic-id>` 和 Session 工作目录；新 Topic 在 Git 可用时无论项目旧设置如何都使用隔离目录。

桌面端在「设置 → 设备 → Worktrees」配置所选执行机。修改根目录仅影响新 Topic。创建前 Fetch 默认关闭。启用后，首次创建分支前若存在远端则执行 Git Fetch，失败或超时（60 秒）时中止本次创建。当前分支可快进至上游时以该上游提交为起点，否则使用本地 HEAD。原项目分支和工作目录不变。已有分支的恢复和预览跳过 Fetch。

执行机缺少可用 Git 时，Project / Space / Inspiration 创建不受影响；尚未启动且没有现存 checkout 的 Task 直接在项目目录运行，并把 `task_execution.worktree` 持久化为 null。安装 Git 后，新任务自动初始化旧项目并使用 Worktree；原目录会话续聊、切换 Agent 或重启仍使用原目录，不迁移已有文件。已有 Worktree 会话缺少 Git 时提示安装，不自动切换目录。Git 检测不缓存；安装变更 PATH 后可能需要重启 Core。无 Git 时回收扫描跳过。

执行机在启动、归档和修改清理时间后触发回收，平时每 5 分钟检查一次。Core 内部管理可恢复回收。归档后立即检查，`done` 的 Topic 通常保留 2 小时。工作树所在磁盘可用空间低于 10 GiB 时，按最近活动时间从旧到新提前回收已闲置 15 分钟的目录。排队、执行、待输入或审批、竞赛未决和终端占用均阻止回收。同一 Topic 只要还有未读的会话结果或 Cala Bot 关注通知，工作树及其缓存就会保留，即使已归档或磁盘空间不足。全部已读后，下一次检查按原策略判断。子会话、协作执行任务和未采用的竞赛结果不单独计为未读。

执行机会按实际目录合并重复引用。已到期且仅被空闲 Agent 占用时，先请求进程提前检查，等进程退出再重查目录。终端、工作中的进程、挂起的切换或压缩、额度等待都会保留目录。主动文件访问、实时差异和终端退出会续期。归档后再次使用按普通保留期保护。用量响应中的 `cleanup` 列出最近一轮检查的目录、Topic、原因与时间，不包含命令或聊天内容。

普通回收保留本地分支。未提交的改动通过 `refs/cala/snapshots/cala/<name>` 保存文件和暂存区，恢复时校验原分支，成功后移除快照引用。继续执行或访问工作区文件会按原路径恢复，查看会话历史不触发恢复。detached HEAD、Git 锁或未结束的合并等情况跳过。切换到其他本地分支后，只有工作区干净时才清理带工具标记且被 Git 忽略的 Cargo 缓存和 node_modules。不会移除换过分支的目录。

原分支干净但含其他忽略文件时，先清理已识别缓存。只剩未知忽略项时，Core 可用该工作树私有的稀疏检出规则收起跟踪文件。忽略文件留在原处。首次主动访问会展开文件，历史探测返回 `checkout_absent`。用量中的 `cleanup[].reason` 以 `cache_removed`、`shrunk`、`cold`、`removed` 区分清缓存、本轮收起、已收起和移除。收起的目录仍计数。发生回收或恢复后，该目录下次扫描跳过五分钟冷却。

`PATCH /v1/git/worktrees` 的 `merged_branch_expiry_days` 控制该执行机所有项目的[本地分支永久清理](design/proposals/session-reclamation/expiry.md)。新建数据库默认 7 天，已有数据库升级默认永不。目录已移除、Topic 和分支均已空闲满所选天数、没有快照或其他占用时，按远端默认分支核对当前提交。缩短期限会影响已存在的分支。归档和低磁盘空间不会缩短此期限。`GET /v1/git/worktrees/expiry?days=7` 的 `cleanup` 以 `would_expire` 标记预览命中，`GET /v1/git/worktrees/usage` 的 `cleanup` 以 `expired` 标记本轮已删除的分支。两者均返回 `branch`、`mode`、`reason`，确认合并时附 `oid`、`target`、`evidence`。续聊从最新远端默认分支重建。

创建 Project 时在 Git 可用的前提下自动准备 Git：普通目录执行 `git init`，无提交的仓库按现有 `.gitignore` 纳入文件并创建首次基线提交（空目录允许空提交，作者为 Cala）。不覆盖源文件，不自动推送；已有提交的仓库不自动暂存或提交任何修改。仓库子目录复用所属仓库，不嵌套初始化。运行时同样准备 Git，以覆盖旧项目和非界面创建入口；同一仓库的并发初始化串行执行。

模型选择器请求目标执行机的模型接口。返回 `{"agent":"codex","status":"available","models":[{"id":"…","name":"…"}]}`。Codex 来自 app-server 的 model/list，Claude 来自 CLI initialize 的 models。OpenCode 从 `opencode models` 读取完整的 provider/model 标识。通用 ACP 客户端优先读取 `configOptions` 的模型选项，旧版读取 `models.availableModels`。未返回目录的 ACP 或 Claude 客户端返回 `status: "unsupported", models: []`。CLI 失败返回 503，超时返回 504。仅展示接口返回的选项，省略 model 即使用 CLI 默认值。

模型目录的可选字段 `service_tiers` 按 Agent 顺序列出速度选项，例如 `[{"id":"priority","name":"Fast","description":"2x speed"},{"id":"ultrafast","name":"Ultrafast"}]`。名称用于展示，ID 保留协议原值。无额外档位时隐藏速度选择。`default_service_tier` 为 Agent 声明的默认档位，可为空。多账号的模型行只汇总能力，实际组合须同时检查同一条 `accounts[]` 的 `service_tiers` 和 `reasoning_efforts`。默认档位不一致时按具体账号判断。目录本身不会启用加速。

Agent 选择中的 `service_tier` 保存档位 ID，适用于任务、会话配置、竞赛和 Bot。项目默认值使用 `default_service_tier`。未指定项目连接、账号或模型时，项目快照会在 `agent_default` 中返回已保存的 Agent 选择，新话题和新会话按这组值初始化。项目的显式设置优先。显式选择标准档发送 `"default"`，未指定档位时沿用 Agent 配置。Codex 通过每轮 `turn/start` 的 `serviceTierForTurn` 接收选择。Claude Code 在启动时通过 `--settings` 设置 `fastMode`。

## Topic 竞赛

新建 Topic 通过 `POST /v1/topics/start` 加上 `race`，已有 Topic 向 `POST /v1/topics/{id}/races` 提交 `{prompt, attachments?, race}`。两者都返回 `{topic, task, race}`，其中 `race` 为本轮 ID。表单开关只改变本次提交内容。

- 可选 `POST /v1/race-criteria` 提交 `{request_id,project_id,agent,prompt,branches,attachments?,topic_id?,base_branch?,fork_from?,fork_at?,commander?,history?,feedback?}`。当前支持独立只读调用的 Codex。后续轮次携带之前的 `history:[{user,message,criteria}]` 和本轮 `feedback`。每轮返回 `{base,message,criteria:[{title,description}]}`。空数组表示仍在澄清，有内容时为完整的新版本。讨论不创建参赛任务。用 `DELETE /v1/race-criteria/{request_id}` 取消当前轮。
- 直接开赛省略 `race.acceptance`。确认开赛时传 `race.acceptance:{base,agent,criteria}`，使用最新回复的起点和非空标准。起点变化时需重新核对。验收标准随会话上下文交给各参赛方，用户原文保持不变。
- 竞赛摘要中的 `acceptance` 包含 `{total,checks:{[root]:{passed,state,version}}}`。`GET /v1/races/{id}/checks/{root}` 返回 `{criteria,version?,state?,results}`。状态为 `checking`、`passed`、`failed` 或 `review`。每条结果为 `{index,state,evidence}`，序号从 1 开始。整次中断或无法验收时返回 `{reason,evidence?}`。续跑只重验对应候选。
- 采用前重新核对候选工作区。响应带有 `acceptance` 原因时，用户可审阅后显式确认。执行者竞赛中，指挥只能从全部通过且仍有效的候选中自动选择。没有合格候选时交回用户。
- `race.kind` 为 `individual` 时，`contestants` 至少包含两项 `{agent}`。选 `team` 时每项是 `{agent, worker}`，分别指定指挥和执行配置。
- `worker` 仅适用于已有 Topic。每项是 `{agent}`，另在 `race` 上传指挥任务 ID `commander` 和布尔值 `automatic`，后者表示由指挥选择。
- 快照中 `topic.races` 按创建顺序返回。指挥任务的 `worker_config` 提供预设执行配置，即使尚未分派任务也可用于下一轮。
- 快照的 `task.race_state` 为 `candidate` 时，任务在独立候选工作区执行。为 `inactive` 时，会话仅供回看。普通任务和已采用的顶层工作区省略此字段。候选工作区和历史记录不提供 Topic 的 Git 状态。
- `GET /v1/races/{id}` 按报名顺序返回各方的 `{id, status, summary, event}`。可选 `?summary=true` 返回 `{race_id, entries, decision}`。预览回复中的本机图片时，使用对应项的会话 ID 和完成事件 `event`。
- 向 `POST /v1/races/{id}/adopt` 提交 `{task_id, continue_prompt?}` 可采用结果。收到 `changed: true` 后由用户确认再传 `confirm: true`。顶层采用成功会在选中会话按原要求继续一轮，客户端可用 `continue_prompt` 指定本地化消息。重复提交同一选择、选择 `"original"` 或采用子竞赛均不会触发额外一轮。
- 顶层每项独占一个 Git worktree，协作时指挥和所属执行任务共享该项的 worktree。竞赛期间仍可在同一 Topic 新建普通或协作会话，沿用原工作区。确认采用后，Core 将后续任务指向选中的工作区。子任务竞赛的采用会把改动应用到指挥工作区，发生冲突时保留原文件。指挥通过 `cala race start` 发起子任务竞赛，用 `cala race get` 评审，再用 `cala race choose` 选择结果。

## Commander and worker

Set the Project commander with `PUT /v1/projects/{id}/orchestrator`, for example `{"agent":"agy","model":"<model-id>"}`. The model is optional. GET the same route to read the setting; PUT JSON `null` to clear it.

Create a commander from a Topic with `orchestrate: true`, or use `POST /v1/orchestrations` to configure an explicit queued commander for a Topic. Start it with `POST /v1/tasks/{commander_task_id}/run`. Example body for creation:

```json
{"topic_id":"<topic>","title":"Fix imports","prompt":"Fix the import and verify it",
 "commander":{"agent":"agy"},"worker":{"agent":"codex","permission_mode":"ask_for_approval"}}
```

Every assignment creates a peer Task directly in the commander's Topic, sharing its checkout. The dispatch receipt records who assigned the work. Rework uses the Task ID from an earlier assignment by this commander and continues the same Cala Session. Independent assignments can run concurrently. When a completed Codex worker has a next-turn account selection, rework applies it on the same dispatch. Disabling automatic account switching while a worker waits for its quota reset closes the receipt as `interrupted` and cancels the timer.

| Request | Result |
| --- | --- |
| `GET /v1/orchestrations/{id}` | Commander status in `phase`, ordered `dispatched_task_ids`, result on completion |
| `GET /v1/orchestrations?topic_id=<id>` | Orchestrations for the Topic |
| `POST /v1/tasks/{id}/dispatches` | `cala task dispatch --request fix "Fix the import"` sends `{"request_id":"fix","instructions":"Fix the import"}` |
| `POST /v1/tasks/{id}/dispatches/rework` | `cala task rework WORKER --request test "Cover the empty-file case"` sends `{"request_id":"test","task_id":"<worker>","instructions":"Cover the empty-file case"}` |
| `GET /v1/tasks/{id}/delegations/{request_id}` | Receipt with `request_id, commander_task_id, task_id, session_id, status, result` |

HTTP and the [CLI](cli.md) return a receipt immediately. Add `--wait` to wait for a terminal result. A local timeout stops waiting and leaves the assignment running. Resume with `cala task result REQUEST --wait`. Replaying an identical request returns the original receipt. A conflicting key, unknown rework target, target from another dispatch, or busy target returns 409. Stopping the commander leaves dispatched Tasks individually controllable.

### Recovering a pending send

For a reply, steering message or queued send with an unknown outcome, read `GET /v1/operations/{operation_id}` on the original executor using the original idempotency key. Check for a finished receipt with a matching Task or turn before clearing the submitted draft. A pending, missing or unreachable receipt leaves the send unresolved. Clients never automatically resubmit it.

For ordinary `POST /v1/tasks/{id}/reply` and `/steer` requests, the executor retains the result and idempotency key for seven days after a final 2xx (except 202) or 4xx response. Expiration runs at startup and hourly. A missing receipt can mean the key has expired. Reposting an expired key may execute the action again. This policy excludes Bot flows, pending or uncertain outcomes, server errors, undated legacy records and other operations. See the [retention policy](design/proposals/workspace-continuity/07-retention.md).

### Worker races

`POST /v1/tasks/{id}/races` starts competing workers for a running Commander. The body includes `request_id`, `instructions` and at least two `agents`, each with an `agent` and optional `model`. The response contains `race_id` and `request_id`. Reuse the request ID only for the same assignment and ordered candidates.

Use `GET /v1/races/{id}?summary=true` for `{race_id, entries, decision}`. The default GET retains the entry array. `POST /v1/races/{id}/adopt` takes `{"task_id":"<winner>"}` or `{"task_id":"original"}`. For a top-level winner the Core starts one follow-up turn in the winning session. An optional `continue_prompt` supplies the localized instruction. Repeating a decision, keeping the original, and resolving a worker race never start extra turns. A Commander can inspect its own races and can select a winner only when automatic selection is enabled. The same routes are available under a paired host’s prefix.

## Forking a session

For one independent checkout, pass `fork_from` (the source task ID) and optionally `fork_at` (the inclusive event ID of any completed reply in that task) to `POST /v1/tasks`. Run the returned task as usual. For multiple checkouts, use the same fields inside `race` on `POST /v1/topics/{id}/races`. Each contestant can supply a `prompt` before the common instructions. An empty shared prompt requires instructions on every entry. Forks use an existing Topic and leave the parent and the adoption decision untouched.

Core captures the **current** parent checkout once, including dirty tracked and non-ignored untracked files. Selecting an earlier reply limits conversation history only. Each child returns `fork_from` and `fork_at`. Unknown, non-completion and other tasks’ event IDs are rejected. Without `fork_at`, the source must be completed and the latest reply is used. An authenticated running session can also fork itself at the current event by omitting `fork_at`. Single forks appear as children. Contestants stay in the race group. Changes are relative to the captured Git tree.

For a completed Codex turn on the same account, Core requests `thread/fork` with the recorded thread and inclusive last turn. Other agents, live callers and rejected native forks use the bounded handoff below. Parent history pages use the parent task ID and `before=fork_at+1` (exclusive). Follow-up turns resume the child thread.

## Switching the Agent

`POST /v1/tasks/{id}/switch-agent` starts a fresh native conversation with the selected agent in the existing worktree. Supply a unique `request_id`, the target `agent`, and an optional provider_id, model and prompt. Change agent, Codex account or explicit model. A agent change restores its default permission mode. Example:

```json
{"request_id":"review-1","agent":"claude","prompt":"Review the changes and finish the tests."}
```

The async receipt contains `task_id, request_id, agent, status`. Poll `GET /v1/tasks/{id}/switch-agent?request_id=...` on the execution host (also available through the peer proxy). A transport idempotency key replays the original delivery result. The GET reads the current switch state: `pending` waits for the resident CLI to retire, `prepared` means the agent was selected, `injected` means Codex accepted native history, and `delivered` means the new turn started. Interrupted pending requests may be submitted again with a new key. A subsequent switch can supersede prepared history. Observe Task status and events for execution success or failure.

Processing a switch terminates the former CLI, expires its outstanding approvals and records `session.agent_switched`. The new native ID appears in `session.ready`; the logical Session ID stays stable. Ordinary replies continue the current native conversation. Switching back opens a fresh conversation with the accumulated history. A failed launch leaves a recoverable Task; use `/run` if the native ID is null, otherwise `/reply`. Core restart preserves the selected agent, history and switch receipts.

The handoff prioritizes the original goal, user corrections, and recent final replies in chronological order. Cala sends at most 48,000 characters of history text, including up to 2,000 characters from the latest tool record in the last turn. The new request is delivered separately. Compatible Codex versions receive native history items. Other adapters receive attributed text. Reasoning and attachment contents are excluded.

The excerpt does not change stored history. Use `cala task read --limit 20` and follow the next-page command for the original records. A shortened tool record includes an `original` command to retrieve just that event.

`GET /v1/tasks/{id}/session/history?q=TEXT` returns `{matches:[{event,count}]}` for case-insensitive literal matches in user messages and final replies, newest message first.

`GET /v1/tasks/{id}/session/history?after=0&limit=30` returns `{entries,next_after}`. Entries carry `event_id,role,text,agent`; pass the returned cursor to continue. The limit accepts 1–100. Add `turns=true` for completed replies only. Use the returned `event_id` as `fork_at`. The raw event stream remains available for UI rendering and diagnostics.

## Core schedules

The execution host schedules ordinary Agent turns. CLI, app and Bot callers use the same Core API. The schedule owner limits where a turn can run.

| Owner field | `execution` | Optional existing target |
| --- | --- | --- |
| `project` | `new_session` | `target_topic` in that project |
| `project` | `continue_session` | `target_task` in that project |
| `topic` | `new_session` | The owner supplies the worktree |
| `topic` | `continue_session` | `target_task` in that Topic |
| `task` (Task or Session ID) | `continue_session` by default | The owner supplies the Session |

The first run creates any missing Topic or Session and saves the reusable ID atomically with its first turn. New Sessions use the project defaults unless overridden with `agent`, `provider_id`, `model`, `reasoning_effort` or `service_tier`. Continuing an existing Session uses its own settings. `new_topic` is reserved. A missing or archived target leaves the plan visible with `blockedReason=target`. Restore or rebind it explicitly. Archiving the owner Topic or trashing the owner Session suspends the plan. Restoration skips missed ticks.

| Method | Route | Purpose |
| --- | --- | --- |
| GET | `/v1/schedules` | Filter by `project`, `topic`, `task`, `archived`, `q`, `before`, `limit`. Set `core_only=true` to exclude legacy Bot plans. With `task`, set `include_targets=true` to also list plans that reuse the Session. With `archived=false` the response includes `archivedCount`. |
| POST | `/v1/schedules` | Create with an owner field, execution, name, prompt and timing. Edit with `id` and changed fields. Include `updated` to reject concurrent edits. Set `enabled` to pause or resume. |
| GET | `/v1/schedules/next` | Preview with IANA `zone` plus `every`, `cron`, `at`, or `time` with `days=1,2,3,4,5`. |
| GET, DELETE | `/v1/schedules/{id}` | Read or remove a schedule. Deletion retains turns and generated Topics. |
| POST | `/v1/schedules/{id}/run` | Run once, including when paused. Returns `run_id` and its compatibility alias `flow`. Reuse the same `Idempotency-Key` for retries of a manual run or save. |
| GET | `/v1/schedules/{id}/runs` | List runs for one plan. Use `flow` to follow one run. Legacy Bot deliveries keep their original references. |
| GET | `/v1/schedule-runs?project=ID` | List Core turns in the project at execution time, including deleted plans. |
| GET | `/v1/schedule-runs/{run_id}` | Return the exact turn, prompt, Agent configuration, pending requests or full result. For linked files use the task file endpoint with `event=end` from this response. |

For timing use `time` (HH:MM) and optional `days` (Monday 1 to Sunday 7, default daily), or `rule` with `{"every":5}` for fixed minutes, `{"cron":"0 9,18 * * MON-FRI"}` for a five-field calendar rule, or `{"at":"2030-05-02T10:30"}` for one local occurrence. The default zone is the host time zone. A manual run leaves the clock unchanged. A busy or waiting turn defers all missed ticks into one run. `next` keeps the original deadline while `deferred` is true.

Core run lists accept `state` (running, waiting, idle, error, interrupted), `from` inclusive and `to` exclusive in Unix milliseconds. Pass `next` as `before` for older results, with `limit` from 1 to 100. Run IDs use `turn-START_EVENT`. `deleted` indicates a removed plan. Times and durations are in milliseconds. Unknown legacy fields are null. `merged` counts combined ticks when available. Purging the underlying Session also purges its events and runs.

## Cala Bot

Bot memory selection ranks exact keys first, then matching words, identifiers, numbers and adjacent Han characters in visible preference text. Scope, manual search and the limits of 16 entries and 4,096 serialized bytes are unchanged.

See the [Bot API](design/proposals/cala-bot/implementation/README.md#实际接口) for memory, operations, attention, watches and activity. Window operations and human decisions use separate lifecycles.

| Method | Route | Purpose |
| --- | --- | --- |
| POST | `/v1/bot/send` | Send a message with UUID `id`, `text`, optional `home: true` or explicit `flow`, workspace context and optional `client` or `channel`. Reusing the same ID and payload returns the existing flow. |
| GET | `/v1/bot/context` | A live Feishu or Lark Bot turn can read earlier messages in its originating chat or topic. Use `scope=ambient` for group messages before the topic began. Keep the scope when paging with `cursor`. Pass `attachment=ID` alone to fetch one file listed for this request. |
| GET, PUT | `/v1/bot/agent` | Read or save the Core's Bot `{selection}` containing `agent` and optional `provider_id`, `model` and `reasoning_effort`. An unset selection reads as null. Use `initialize: true` to import a local preference only when unset. |
| GET | `/v1/workspace/activity?tab=chat` | Read one timeline across jobs. Order by `seq`. Page with `before` or `after`, or load an `anchor` entry by ID. The live page includes `active`, `jobs` and `version`. Use `track` for earlier active job IDs. |
| GET | `/v1/bot/updates?after=N&stream=S` | Wait up to six seconds for a job change, assistant text or workspace read. Omit `stream` for job changes only. Each Core owns its own cursors. |
| GET | `/v1/bot/jobs` | Return unfinished flows with their current request ID (`anchor`), title, step, counters, parent, project, schedule and result ID. Bot callers see jobs in the same space and channel. |
| POST | `/v1/bot/progress`, `/v1/bot/delegate` | A Bot turn reports `title`, `step`, optional `completed` and `total`, and optional upcoming steps in `next`. A root turn can instead start an independent child with `title` and `prompt`. |
| GET | `/v1/bot/jobs/{id}/wait?until=project` | Wait up to 12 seconds for `project`, `topic`, `task`, `file` or `done`. Check `ready` and `objects` from Core receipts. Reissue only while `pending`. A Bot can wait on earlier requests in its space, channel and host. Pass the job’s `anchor` or the previous poll’s `input` as `anchor` to keep waiting for the same request. A retry includes its earlier creation receipts. Later independent requests do not inherit them. |
| POST | `/v1/bot/jobs/{id}/forward`, `/v1/bot/jobs/{id}/stop` | A Bot can forward its current message once within the same space and duplex channel. External origins must match platform, account and conversation. A user can explicitly supplement a running request via `/v1/bot/send`. Send `{anchor}` from the selected job with either action. A stale target is rejected. Older callers omitting it target the current turn. Stop affects only the named job. |
| POST, GET | `/v1/bot/files` | Deliver `name` and either `text` or a Task ID in `task` and its relative `path`. Pass `previous` to revise the latest version. Filter by `q`, `project`, MIME prefix `type`, or `series` for all versions. |
| GET | `/v1/bot/files/{id}` | Retrieve one immutable delivery, including base64 `data`, or use `?text=true` for a text file. |
| GET, POST, DELETE | `/v1/bot/schedules` and subroutes | Compatibility aliases for Core schedules. Older creates without an owner, execution or task still create independent Bot jobs. Existing independent jobs keep their Agent, delivery and flow history. |
| GET | `/v1/bot/client-actions?client_id=UUID&wait=true` | Read `{items,active}` for this window. An active, empty queue waits up to five seconds. Omit `wait` for an immediate response. |
| POST | `/v1/bot/client-actions/{id}` | Return `client_id`, `status` and the actual outcome. Use `applied` with `actual`, `failed` with `error`, or `cancelled`. The first valid receipt settles the pending tool. Ordinary operations expire after 30 seconds. A connection dialog uses the remaining turn budget. |
| POST | `/v1/bot/actions` | Submit `{id, reply, client?}` or `{id, cancel:true}`. The first valid answer wins per request ID. For native approvals, use `{"kind":"approval","action_id":"…"}` with an offered action ID. |
| POST | `/v1/bot/question` | Bot only. Submit `{questions, prompt?, submit?}` with text, options, mode or a project/agent picker. |
| POST | `/v1/bot/link` | Bot only. Attach a verified projectId, topicId or taskId with optional requestId to this reply. |

The sending window assigns an optional `client.origin` and increasing `client.order` before collecting device capabilities. Core returns these values with the pending window action and omits them from the model prompt. The window drops delayed navigation if the user has moved on. When two jobs target the same window or setting out of order, the newer instruction wins. Different settings remain independent.

Desktop and iOS read Cala Bot activity, deliveries, schedules and memories from each authorized Core. The client combines the results by host and native ID. Detail reads, stream cursors and pagination stay with the owning Core.

On iOS the selected Core receives all Bot writes. A new message runs there, with `host` and `project` describing the current project. To reply to an existing flow or modify an item on another Core, the phone sends the owning Core’s `/v1/workspace/v2/hosts/{owner}/bot/…` route through the selected Core. The same path is used for operation receipts. Only the selected Core’s authorized Mesh can forward the write. Switching the selected Core preserves the combined timeline.

Desktop and iOS send `home: true` for unquoted chat. Core resumes the idle foreground thread for the same caller, space, executor, agent, provider, model and reasoning effort. A new request while it is busy or waiting runs independently. Stopped, failed, interrupted or non-resumable threads give way to a new home on the next unquoted request. Explicit `flow` takes precedence. With no routing policy, omitting both fields starts independent work. The response contains a unique message `id` and a potentially shared `flow`. Delegates keep their own thread and the initiating message as `anchor`.

Subscribe with the activity page's `version` as `after` and start `stream` at zero. Pass both returned cursors on the next request. On a changed `version`, reconcile the durable tail. For an `append` event add `text` to that `flow`. A `replies` map replaces the host's entire draft set, including an empty map on removal. Each full snapshot also replaces `reads`, a map from flow to successful workspace read counts as `[kind, count]` pairs in order of last use. Appends leave counts unchanged. Both drafts and counts clear when the turn ends. Missed revisions automatically return a snapshot. Drafts exclude Express markup and never enter history or offline storage. Use the same route through `/v1/workspace/v2/hosts/{host}/bot/updates` for a paired Core.

Sending to a `flow` continues its context with a new reply destination. If the flow is running or waiting for input, the new turn queues separately. A busy dispatcher can start a parallel turn. A duplex connector can set `channel.routing` to `"session"` to bind one execution flow per caller, space and channel address. Messages on that address queue in order and keep the original agent configuration. An explicit `flow` takes precedence. A running job alone never selects the target. A Cala follow-up on a Feishu flow stays in Cala. To supplement a running request and keep its original destination, pass both `flow` and `appendTo` (the current job's `anchor`). A stale anchor fails without starting a new turn. The sending client sees `queued`, `next`, `delivered` or `unsent` on the original message. A delivered input acknowledges transport only. Results appear in arrival order and progress updates leave the timeline in place. Answer a question with `/v1/bot/actions`. Approvals for an existing Task use its own request ID in the Session.

To retry a failed or interrupted job, pass its `flow` and `retryOf` set to the last observed job sequence (`latest`). Core rejects stale retries. The original targets and previous operation receipts are retained. An identical write within the failed request reuses the recorded result even if the Agent supplies a fresh operation UUID. Verify changed parameters against current state before writing.

The [window adapter](../desktop/src/shared/bot/useBotClient.tsx) sends its UUID, navigation origin, current view, supported destinations, setting choices and connection types. Core scopes each tool to that turn. A headless caller omits `client`. Reopening history cannot repeat a window operation.

## Session and turn lifecycle

A Task has exactly one logical Session and a current agent thread ID. The executor can release an idle CLI process and restore the original native thread on demand. The following wire method names describe Codex; see [agent protocols](agents.md) for other adapters. During a scheduled turn, the session detail and metrics expose `session.active_schedule`. The composer queues new messages for a separate idle-only user turn. Direct steering and answers do not grant the current turn permission to manage schedules. In-turn steering is Codex-only; active `/reply` and `/steer` return 409 on other agents, without queuing or restarting. `/reply` uses `turn/start` for an idle thread, `turn/steer` for an active one. For a queued next-turn message, `/reply` accepts `expected_idle: true`: an active Task returns 409 instead of steering. Clients retain that message for explicit retry. If a client needs a strict precondition, use `/steer` with `session.active_turn_id`. Until startup supplies that ID, steering can return 409. A stale/rejected steer stays rejected; Cala does not silently turn it into a new turn.

Reading a conversation does not start a process. For eligible Codex, Claude and Pi replies the executor restores the checkout, checks the native thread and imports any intervening messages before accepting the turn. A different thread or a changed turn invalidates preparation. The new `started` event and the success receipt for a keyed continuation commit together. Reuse the same `Idempotency-Key` only for the same request. A 202 or a lost response requires checking `GET /v1/operations/{id}`. Keep the draft while the result is unknown.

The full Task detail advertises `supports_passive_reads: true`. On those executors `GET /v1/tasks/{id}/file`, `/files` and `/changes` accept `existing_only=true` to skip checkout creation and activity updates. A missing checkout returns 404 with `checkout_absent`. Batch path discovery and skill suggestions return empty matches. An explicit file or change request without that flag can restore the checkout independently of the agent.

The process response and each active agent's resource summary can include `retirement` with `reason`, `checked_at` and optional `next_check` in Unix milliseconds. See [session processes](session-processes.md).

Task states:

```text
queued → running ⇄ waiting_for_approval / needs_input
            ↓
   completed / failed / interrupted
```

`needs_input` now means a live agent question, not an inferred JSON outcome in assistant text. Both waiting states keep the current Task active. `completed` means the agent reported a successful turn, not independent acceptance testing. No output schema or appended system-style instruction is forced on user prompts.

For a successful user-facing text turn, Core uses the executor's Bot selection for one independent [reply review](design/proposals/reply-needed/README.md). The Task remains `completed` and accepts a new `/reply` immediately. While `attention.kind` is `checking`, the Topic stays `working` unless another item needs attention. A clear result removes the review. An undismissed `reply` (with an action title) or `unknown` (including a timeout) moves the Topic to `needs_you` without creating a request. An accepted new turn or agent switch invalidates the previous review ID. Reads never trigger inference.

On Core restart, running tasks automatically open a new turn in their saved agent session. Work claimed before a native session ID existed starts with the saved intent. The logical Session and worktree are retained. Queued ordinary tasks and terminal tasks stay idle. If the agent cannot resume its saved session the task fails visibly.

Tasks waiting for approval or ordinary blocking user input keep the same pending Cala request IDs and remain idle until answered via the usual respond endpoint. With several requests, the last answer releases the task. Cancel or stop ends the suspended task. A restarted CLI cannot receive an RPC addressed to the old process: the new turn gets the original question or approval scope and the human decision as context. New tool calls use the normal approval policy. A response already being written at the moment of a crash has uncertain delivery and expires. If no pending requests remain in that ambiguous wait, the task is interrupted for manual review.

## Session input suggestions

The shared composer asks the task executor for `GET /v1/tasks/{id}/skills` on `$` or `/`. The `headers` array contains the YAML blocks of local SKILL.md files in project and user skill directories, in that order. The client uses its existing Markdown metadata parser, filters locally, and keeps the list for 30 seconds. `@` reuses the task file listing and name search. Choosing a suggestion inserts a text reference in the draft.

For an existing native session, the response may also contain `commands` with `name`, nullable `description` and nullable `hint`. The latest ACP `available_commands_update` or Claude root `system/init.slash_commands` replaces the previous list. A leading `/` shows these alongside local skills. Cala handles `/side`, standalone `/clear` and standalone `/compact` first. Other commands go to the Agent as ordinary input, including their arguments.

Before creating a Topic, the same triggers use the selected executor’s `GET /v1/projects/{id}/skills?agent=…&provider_id=…` and `GET /v1/projects/{id}/files`. The project directory supplies the root until a task worktree exists. No conversation or prediction is created for this draft.

For a visible completed Codex session, `POST /v1/tasks/{id}/session/prediction` takes only `{"turn":"…"}`. The executor shares a single `thread/sample` response for the latest completed live turn. Returns `{"text":"…"}` or `{"text":null}` when unavailable. This can consume model quota. The request uses the existing conversation and a fixed prediction prompt. Draft matching happens on the client. Accepting a suggestion does not submit a turn.

## Session side chat

An existing Session accepts `/side` to open a side conversation and `/side <question>` to ask immediately. The composer handles the command before steering, queuing or replying. A bare command opens the UI without calling an Agent.

Use `/v1/tasks/{id}/session/side/{request}` on the Task's execution host. Each question has its own client-generated UUID. Paired Core routes also support the usual `/v1/hosts/{host_id}` prefix.

| Method | Behavior |
| --- | --- |
| POST | Send `{"prompt":"Why?"}`. The host supplies the context. Returns `{"accepted":true}`. |
| GET | Read `{"running":true}`, `{"text":"…"}` or `{"error":"…"}`. A removed or expired question returns 404. |
| DELETE | Stop an outstanding question or release its polling result. Completed history survives. |

Each question runs an independent Agent in a temporary directory using the current Session's provider, account and model. Core supplies the main goal and recent main history, then the newest contiguous complete side exchanges within the 128 KiB JSON context budget. Side questions consume model quota and have no Cala worker bridge. A successful answer is committed before polling returns it. Stopped and failed requests do not add turns. The polling result expires after five minutes.

Use the same task route with `history` in place of the UUID.

- `GET /v1/tasks/{id}/session/side/history` returns `{"turns":[{"id":"…","question":"…","answer":"…","agent":"…","sent_at":"…","answered_at":"…"}]}`. New IDs are request UUIDs. Replaying a completed UUID with the same question returns its prior answer. Deleting the session hides its history, restoring it brings it back, and purging removes it.
- `POST /v1/tasks/{id}/session/side/history` imports legacy exchanges as `{"offset":0,"turns":[{"question":"…","answer":"…"}]}`. Agent and timestamps are optional. Offset is the original zero-based position of the batch's first turn. Retries use those same positions. The response `{"imported":n}` counts new rows. Imports precede new answers. Clients keep their local copy until a successful readback. An import request can contain up to 8 MiB.
- Pre-upgrade clients include `history` with their question and retain the response locally until migration. Current clients store drafts locally and refresh completed history on opening the panel or finishing a question. Side exchanges stay separate from the main event stream.

## Session configuration

The composer reads two endpoints on the **execution host**.

1. `GET /v1/agents` lists the adapter defaults and supported choices. For example, the Codex entry includes the following fields.

```json
{"id":"codex","defaults":{"permission_mode":"approve_for_me"},"capabilities":{"permission_modes":["ask_for_approval","approve_for_me","full_access"],"provider_kinds":["subscription","api"],"model_catalog":true}}
```

2. `GET /v1/tasks/{id}/session/config` returns the selected settings, the last configuration accepted by the agent, and whether the selection can be edited. `effective` is null before the configured agent session opens. A native default model can remain null when the agent does not report its name.

```json
{"selected":{"agent":"codex","provider_id":"native-codex","model":"chosen-model-id","permission_mode":"approve_for_me"},"effective":{"agent":"codex","provider_id":"native-codex","model":"previous-model-id","permission_mode":"ask_for_approval"},"pending":true,"activation":"next_turn","can_update":true}
```

Populate models from `GET /v1/agents/{agent}/models`. Pass `?provider_id={id}` from `GET /v1/providers?agent={agent}`. Use IDs returned by the catalog. Each execution host shares one in-memory catalog per Agent and provider. Concurrent first reads share discovery. Core retains up to 32 catalogs by recency. It checks for updates every five minutes while in use. A full interval without a reader stops background refresh. During refresh or a transient failure it serves the last usable result. Changing credentials or the executable invalidates affected entries. An unavailable catalog, or an agent that returns `unsupported`, offers no discovered choices. A caller that knows a native model ID may supply it explicitly.

Model entries also expose `reasoning_efforts` (an array of opaque level IDs), optional `default_reasoning_effort`, `is_default`, and `resolved_model` (an alias target). These come from the provider's model metadata; absent capabilities yield an empty list, never a guessed list. The picker hides reasoning controls when no levels are declared.

Supply `reasoning_effort` with an explicit model ID when creating a Task/Topic or updating session configuration. Unsupported levels return HTTP 400. Null or omission selects the model default; switching model, account or agent clears the previous level. The choice persists across restart and applies on the next explicit turn, including delegated workers. A live Codex session applies effort-only changes through `turn/start.effort`. Returning to automatic uses the model’s advertised default. If Codex omits the default, Cala reopens the thread to clear the override. Claude receives `--effort`. Provider discovery follows [Codex model/list](https://learn.chatgpt.com/docs/app-server) and [Claude ModelInfo](https://code.claude.com/docs/en/agent-sdk/typescript#modelinfo).

For a partial update send `PATCH /v1/tasks/{id}/session/config` with any subset of `provider_id`, `model`, `reasoning_effort`, `service_tier` and `context_window`. GET and PATCH accept Task or Session IDs. Changes build on the pending selection and preserve agent and permissions. Changing provider resets model, effort, service tier and window unless supplied. Changing the model resets effort and service tier unless supplied. Use null to reset model, effort or tier. Setting explicit effort on an implicit model selects the reported model or catalog default.

For an existing Task send one `PUT /v1/tasks/{id}/session/config` with the complete selection. Its response has the same shape as GET. For `POST /v1/tasks`, supply these fields alongside `topic_id`, `title` and `prompt`. Creation inherits the Project agent/model (model only when the agent matches) and Provider. Permission mode inherits the agent’s saved launch preference. Without a saved preference, agents supporting `approve_for_me` default to it. Other agents use their first supported mode. On creation an omitted model inherits the compatible Project default. An explicit `"model": null` on creation or configuration update requests the selected Provider’s default.

```json
{"agent":"codex","provider_id":"native-codex","model":"chosen-model-id","permission_mode":"full_access"}
```

**Codex context windows**

Send `{"context_window":272000}` to set a raw token ceiling for this session, or `{"context_window":null}` for Auto. The same field works in a Task, Topic start or individual team role. A PATCH without this field keeps the previous setting on the same provider. PUT replaces the selection. A top-level session with no window uses Auto. An omitted field on a child Task or fork copies the parent’s active setting once. An explicit null starts it on Auto. A delegated worker uses the configured worker ceiling first, then the current same-agent commander ceiling. Existing siblings and workers keep their own settings.

* A Codex model with a known limit exposes `context_options`. `raw` is the maximum selectable budget and `auto_tokens` is the usable Auto budget. `percent` applies to a smaller raw window. `standard`, when present, comes from the installed Codex model template. A pool with different capacities reports options per account. The actual account determines the launch limit.
* Gateway and API limits come from model discovery. A binding `max_input_tokens` already represents usable input. For example, a total of 1,050,000 with an input limit of 922,000 yields 922,000 in Auto. Selecting 272,000 at 95% yields 258,400 usable tokens. Native Codex uses the reported model window or its matching bundled profile. Auto leaves native launch settings alone. An unknown API limit or unsupported agent offers no manual override.
* `selected.context_window` is the requested ceiling. A smaller model clamps it for that launch. Switching back restores the selection. For a manual launch, `effective.context_window` and `effective.context_limit_tokens` report the applied raw and calculated usable sizes. The live meter uses `session.context_usage.limit_tokens` from the agent. A missing or null selection means Auto.
* On the next explicit turn, Cala reopens the same Codex thread for a changed window. When the latest measurement already meets or exceeds the smaller usable limit, Cala first requests native compaction with the previous model and window. Failure or cancellation stops the new turn before sending its prompt. Retry with a larger window or Auto. Ordinary compaction remains under Codex control. Neither switching nor restoring Auto deletes transcript events or expands a previously compacted model context.

| Task state when selecting | Effect |
| --- | --- |
| Queued | Saved immediately. First run uses the selection. |
| Running, waiting for approval or waiting for an answer | Current turn and request IDs stay active. A steer, an answer and crash recovery continue with that turn's configuration. |
| Completed, interrupted or failed | Stays idle. The next accepted reply, resume or retry applies the selection. |
| Immediate Agent switch already pending | `can_update=false`; PUT returns 409. |

Codex and Claude can reopen the same native conversation for a model change. A change of agent or Codex account opens a new native conversation with Cala history. ACP model changes also use history handoff because native resume is optional. The logical Session ID and worktree are stable. `session.config_selected` records a selection; `session.ready.configuration` records the applied values. When these change, the same event includes `previous_configuration` for the session timeline. Task snapshots expose `session.next_config` and `session.effective_config`. Startup errors are reported through Task status/events. The separate `/switch-agent` action explicitly hands off **immediately** and can expire pending questions.

Use one field, `permission_mode`, for all agents. Render the supported entries in `capabilities.permission_modes`. Product questions are always delivered to the user. Each change applies only to the selected Task.

| Mode | Codex | Claude Code | OpenCode |
| --- | --- | --- | --- |
| Ask for approval | Workspace write, on-request | default | ask |
| Approve for me | Workspace write, native automatic reviewer | auto | unavailable |
| Full access | Unrestricted sandbox, never prompt for permissions | bypassPermissions | allow |

Provider installation, account and host restrictions still apply.

## Approvals and questions

Render the `interaction` field in requests, snapshots and `request.pending` events. Refresh active requests with GET after reconnecting. Answer the same request ID from any client.

```json
{"id":"r1","task_id":"t1","status":"pending","interaction":{"kind":"question","blocking":true,"questions":[{"id":"q0","header":"Scope","text":"Which platforms?","mode":"multiple","allow_text":true,"secret":false,"options":[{"id":"o0","label":"Desktop","description":"Mac and Windows","preview":null}]}]}}
```

```json
{"response":{"kind":"question","answers":[{"question_id":"q0","option_ids":["o0"],"text":"Also iOS"}]}}
```

Use request-local IDs exactly as returned. `mode` is `text`, `single`, or `multiple`. Supply one answer per question. A single-choice question accepts one option or one custom text if allowed. Multiple choice can include options and custom text. `blocking=false` lets the Task continue. A secret question requires a private surface. Cala sends its answer only to the live agent and redacts the entire grouped answer from its request record, answer event, and recovery prompt. On restart a pending secret or nonblocking request expires; the recovered Agent may ask again.

An approval interaction contains `kind:"approval"`, `detail` (the scope of the operation), and `actions:[{"id":"accept","label":"Allow once"}]`. Render the supplied actions and post e.g. `{"response":{"kind":"approval","action_id":"accept"}}`. The server validates each selection against that request. `request.answered.payload.reply` contains the submitted answer, or null for private answers. The pending request fields are `id`, `task_id`, `status`, and `interaction`. Key history by the original Cala request ID. The first valid response wins. Duplicate, wrong-task and expired responses return 409.

Approval choices follow the current request. Keep the provider’s order and labels. Send the selected ID unchanged, including IDs such as `option:…`, `decision:…`, and `suggestion:…`. An optional `effect` of `allow` or `deny` describes a structured action for display. Core resolves the ID against the original request and returns its exact payload.

- ACP passes through all supplied options, including remembered approvals and rejections. The agent owns their scope and storage.
- Codex preserves explicit `availableDecisions`, including command prefix and network rules. Older requests can carry rule proposals separately. File and permission requests support session grants. A session grant ends with that session.
- Claude exposes each suggested permission update separately. Only the selected update goes into `updatedPermissions`. One-time acceptance leaves those settings unchanged.

An approval HTTP success means the response was written to the agent, **not** that the command has executed. JSON-RPC responses have no acknowledgement; subsequent agent events show progress. Cala records `answering` before writing and `answered` after successful write. On ambiguous failure it expires the request rather than retrying approval. Provider `serverRequest/resolved` notifications also expire outstanding prompts. Unsupported server request methods receive an explicit JSON-RPC error; they are never automatically approved.

## Events and frontend integration

Events contain `id`, `task_id`, `kind`, `payload`, `created_at`. Useful kinds:

- `started`, `session.ready`, `turn.started`: startup and active turn identity.
- `agent.frame`: original app-server notifications, including `item/agentMessage/delta`, tool progress and turn lifecycle. Use agent thread/turn/item IDs to render streaming content.
- Other agents: `agent.frame` payloads use `claude/event` or `acp/event` with native frames in `params.event`. Common lifecycle and request events remain shared. `session.ready` includes agent capabilities; ACP resume support is negotiated. Claude/ACP active turn IDs are Cala-generated correlation IDs.
- `message.steered`: agent acknowledged the additional prompt.
- `request.pending`, `request.answered`, `request.expired`: render/settle review cards; any terminal task event also invalidates remaining requests for that task.
- `turn.interrupt_requested`: interruption was acknowledged; wait for `interrupted`.
- `completed`, `failed`, `interrupted`: terminal state; successful completion includes the agent turn and last completed assistant message as `summary`.
- `request.unsupported`: unsupported agent callback was rejected.

Event pages always include the complete original payload, even when a page starts partway through a stream. [Local storage optimizations](design/proposals/workspace-continuity/07-retention.md) preserve event IDs, timestamps, ordering and cursors across archival and restore. No client decompression is required.

On reconnect, load `/v1/snapshot`, then replay after the last cursor and deduplicate by event ID. Continue until the page is empty. There is no atomic snapshot/cursor handshake or SSE/WebSocket endpoint yet. Authentication is required for both sending and reading.

401 = missing/invalid token; 404 = missing task read; 400 = invalid input; 409 = stale turn, pending/request conflict, agent rejection, closed runtime or a duplicate Task start. 504 means control delivery is unknown: refresh state and do not automatically retry. Lifecycle timeouts count active execution time between human waits; waiting for a human is not timed out. RPC acknowledgements have a separate 30-second deadline.

Use a distinct `Idempotency-Key` for each write. A transport failure may occur after provider receipt. [Check the receipt](#recovering-a-pending-send) before taking any further action.

## Space icons

`GET /v1/spaces` includes `icon` (emoji string; empty keeps the default icon). `POST /v1/spaces` accepts `{name, icon?}`; `PATCH /v1/spaces/{id}` accepts `icon` alongside existing settings. Omitting `icon` on update preserves the saved icon.

## Interactive terminals

Interactive zsh sessions load the bundled [zsh-syntax-highlighting 0.8.0](https://github.com/zsh-users/zsh-syntax-highlighting/tree/0.8.0) main highlighter on the first prompt unless the user already loaded zsh-syntax-highlighting or fast-syntax-highlighting. The executor restores the original `ZDOTDIR` before reading user startup files. No dotfiles are edited. Other shells retain their own line editors.

Request a single-use WebSocket path with the normal bearer credential. Tickets expire after 30 seconds.

| POST | Initial directory |
| --- | --- |
| `/v1/terminal` | Home directory of the Core user |
| `/v1/tasks/{task}/terminal` | Task worktree or project working directory |

Home terminals create no project, task or agent session. Only task terminals pin a task worktree and appear in its process list. For a directly paired executor, the managing Core accepts `POST /v1/hosts/{host}/tasks/{task}/terminal` and relays the socket to the executor's corresponding authenticated GET upgrade.

- Connect to the returned `path` on the issuing Core over WS or WSS. Send JSON `{"cols":100,"rows":30}`. The executor starts an interactive shell with its user permissions in the selected directory and returns `{id,device,shell,cwd,home}`. Paired devices have shell access. Revoking their credentials disconnects their shells.
- Send binary input, `{"resize":{"cols":120,"rows":40}}` or the JSON string `"close"`. Output is binary with a four-byte big-endian sequence number followed by PTY bytes. Send `{"ack":number}` after processing each frame. Output pauses after 32 outstanding frames.
- After transport loss, request a new ticket on the same route with the same credential within 60 seconds and include `resume` (session id) and `after` (last received sequence) in the initial message. The executor replays later frames. Terminal events are `{"expired":true}`, `{"exit":code}` (possibly null), or `{"error":message}`.

## Task previews

Task sessions receive these preview MCP tools scoped to their own Task. Session history, assignments and races use the [injected CLI](cli.md).

| MCP tool | HTTP endpoint under `/v1/tasks/{task}` | Arguments |
| --- | --- | --- |
| `open_file` | `POST /file` | `{"path":"docs/plan.md"}` |
| `browser_open` | `POST /browser/open` | `{"url":"http://localhost:3000"}` |
| `browser_snapshot` | `POST /browser/snapshot` | `{}` |
| `browser_click` | `POST /browser/click` | `{"role":"button","name":"Save"}` |
| `browser_fill` | `POST /browser/fill` | `{"role":"textbox","name":"Title","value":"Cala"}` |
| `browser_screenshot` | `POST /browser/screenshot` | `{}` |

`open_file` returns `status: "preview_requested"` and emits `file.opened` with the Task ID, relative path and MIME type. This confirms the request only. The active workspace snapshot carries the latest live request for each Task as `file_request: { id, path }`. Desktop uses its first snapshot as a baseline and applies later requests to the matching Session without changing the selected Session.

Fetch the bytes with authenticated `GET /file?path=<encoded-relative-path>` under the same Task. A missing workspace file returns HTTP 404 and Desktop skips the preview. Resolve Markdown image paths relative to the document's directory. Supported formats are Markdown, UTF-8 text (including source files), PDF, PNG, JPEG, GIF and WebP. The single-response route supports up to 16 MiB. For larger previews, add `&stat=true` to obtain `{path, size, mime}`, then use `&offset=<byte>&length=<bytes>` to read up to 1 MiB at a time. Each request uses the same Task and reply access checks. Paths returned by another executor belong to that machine. Worktree Tasks resolve paths relative to the actual checkout and project subdirectory.

### Interactive session replies

Assistant messages can contain a top-level `visualize` fence with an optional title. The body is a self-contained HTML fragment. The closing fence activates the fragment in an isolated frame. It stays in the message history, including when the checkout is recycled. Use inline styles, scripts and SVG. Remote dependencies, network APIs and access to the workspace DOM are disabled. Interactions stay local to the frame.

Cala also recognizes a standalone Codex content reference (`U+E200`, `visualize`, `U+E202`, a JSON object with `path`, optional `title` and `mode: "wide"`, then `U+E201`). The client loads the fragment via the same task file request. In addition to workspace files, **GET only** accepts UTF-8 `.html` files up to 1 MiB under the executor’s Codex profile at `visualizations/…/<current native thread id>/`. The response is plain text. These references require the source file to remain available.

### Session file explorer

The right-hand Session file explorer uses authenticated `GET /v1/tasks/{id}/files` on the task executor. With `path` it lists one workspace-relative directory and returns `root` with project label (`project`), executor name (`device`), repository name (`name`), checkout directory (`path`), original project directory (`project_path`) and path separator (`separator`). For the root listing, `branch` is the checked-out Git branch, the short commit ID for detached HEAD, or null outside Git. Clients resolve absolute links under either directory to a relative path in the active checkout. A line fragment such as `#L42-L45` selects lines in the viewer and is excluded from the file request. With `mode=name|content&q=…` it searches non-ignored files recursively. Content search returns the first match per matching UTF-8 line in files up to 16 MiB. Results include relative paths and one-based line numbers. Read subsequent batches with `cursor`; release an unfinished search with `cursor&cancel=true`. The UI shows up to 200 entries and uses one extra entry to detect truncation.

The desktop explorer can set `hide_ignored=true` on directory listings and `path` on searches. Search results stay relative to the checkout. An optional `directory` in the terminal WebSocket hello starts a new task shell in that checkout subdirectory.

`PUT /v1/tasks/{id}/files` accepts an ordered array of edits with a workspace-relative `path`. Each `action` is `file` (optional base64 `data`), `folder`, `move` or `copy` (with `to`), `trash`, or `restore` (with `ticket`). A copy to the same path picks a free sibling name. The executor returns `changes` in order with actual destinations or trash tickets, stopping at the first `error`. Clients apply only this successful prefix. Restore tickets are held in memory and cannot overwrite an existing path. Inactive Race workspaces are read-only.

To save an existing UTF-8 workspace file, send authenticated `PUT /v1/tasks/{id}/file` with `{"path":"docs/notes.md","expected":"original text","text":"draft text"}`. The executor checks the original, preserves any UTF-8 BOM and file permissions, and replaces the file on each successful save. The shared editor flushes 800 ms after typing stops, on leaving the editor and on Ctrl/Cmd+S. A conflicting edit returns HTTP 409 (`file_changed`). Keep the draft until the user reloads or discards it. A repeat save of identical content succeeds. The file size limit is 16 MiB. Inactive Race checkouts are read-only.

The file tab uses `GET /v1/tasks/{id}/changes?head=true&path=…` to fetch the file at HEAD as `{"text":"…"}` (empty for untracked files). The client compares this with its current draft without saving.

`GET /v1/tasks/{id}/git-graph` reads local history on the task executor without creating a checkout or fetching. The default `scope=related` follows HEAD and the default branch (preferring its remote-tracking tip). `all` includes local branches, remotes and tags, and `mainline` follows HEAD's first parents. Optional `q` matches the subject, author, SHA or ref. The response contains up to 100 `commits` in date order with `id`, `parents`, `author`, `time` (Unix seconds), `subject` and `refs`. For another page send `offset=next` and `anchor` equal to the previous page's last ID. A null `next` ends the list and `{"reset":true}` requests a fresh first page.

On the same route, `commit` takes a full object ID and returns file `entries` compared with the first parent (or the empty tree for a root). Adding a relative `path` returns a bounded unified `diff` for just that file. These comparisons exclude the index and working directory.

The Topic menu reads `GET /v1/topics/{id}/changes` for the current shared checkout, including any adopted Race result. It accepts the same optional `path` as the Session review. Independent Fork and active Race reviews use their own starting snapshots.

By default `GET /v1/tasks/{id}/changes` compares the current checkout with the merge base of its HEAD and the project HEAD, including local edits and non-ignored untracked files. Tasks sharing that worktree see the same changes. Direct project sessions compare against HEAD. Each entry has a path, change status, and added/removed line counts (null for binary files or untracked files above 16 MiB, which carry `oversized: true`). Pass `?path=…` to load the unified diff for one file, up to 2 MiB and 10,000 lines.

The Session review tree requests `?scope=both` for the default `entries` and a second `uncommitted` list in one response. `?scope=uncommitted` returns only local changes in `entries` or, with `path`, the corresponding patch. It compares the checkout against its own HEAD, including staged, unstaged and non-ignored untracked files. If an unstaged edit exactly cancels a staged change, the staged patch remains visible.

A successful navigation emits `browser.opened`. Open, snapshot, click and fill return the current URL, title and accessibility snapshot. Screenshot returns an MCP-compatible image block with base64 PNG data. The Host holds one live viewport per opened Task, shared between MCP and HTTP including subsequent turns. Use `DELETE /browser` to release it. Host shutdown discards browser state. The current HTTP interface exposes snapshots, still frames and semantic controls.

Install the optional browser runtime on the Host with Node 22+:

```sh
npm ci --prefix crates/cala-core/browser
node crates/cala-core/browser/node_modules/playwright-core/cli.js install chromium
```

On Linux, use `install --with-deps chromium` when system dependencies are missing. Alternatively set `CALA_CHROMIUM_BIN` to an installed Chromium-compatible executable. For a relocated binary, set `CALA_BROWSER_WORKER` to the installed `worker.mjs` (with its Node dependencies alongside). Browser setup is only required for browser actions. Run `python3 scripts/smoke_preview.py` after building the Host to exercise real Chromium.

Paired clients can read `GET /v1/hosts/{host_id}/orchestrations?topic_id=TOPIC` for collaboration progress. To start sign-in for a named Codex subscription on its owning device, call `POST /v1/hosts/{host_id}/providers/{provider_id}/login` with an `Idempotency-Key`. A successful response `{"started":true}` means the CLI has launched on the executor. Complete browser authorization on that device and poll its `GET /v1/hosts/{host_id}/codex-accounts` for login status. This route does not provide a headless device code.

### Remote review and attachments

Use the selected executor for every call. For a paired executor prefix routes with
`/v1/hosts/{host_id}` in place of `/v1`. Send an Idempotency-Key UUID on remote writes.
Task events identify the workspace-relative file or URL to present. GET the file to
receive its original bytes and MIME type. For a dev server POST the URL (including
localhost) to the Task browser on the executor. GET `/browser/screenshot` for the
PNG image block or `/browser/snapshot` for accessible controls. POST click/fill
and read the view again. DELETE the browser to close it.

Session history reads uploaded PNG, JPEG, GIF and WebP images through `GET /v1/tasks/{id}/file?path=…` using the executor path in the task prompt or a sent message.

1. POST `/v1/attachments` with `{"name":"error.png","data":"<standard base64>"}`.
   The executor returns `{"id":"<sha256>","name":"error.png"}`. Repeated uploads
   of identical bytes and filename reuse the file. Each file may be up to 8 MiB.
2. Pass up to eight returned objects in `attachments` on Topic create/start, Task
   create, reply or steer. Select the executor before uploading. Unknown references
   are rejected. Attachments persist on that executor across Core restarts.
3. Each agent receives local file paths. PNG/JPEG/GIF/WebP additionally use native
   image input for Codex, Claude and ACP agents advertising image prompt support.
   A Feishu rich-text @mention can include inline images; a received image/file
   reply to a bot card also supplies attachments. To send a standalone file, reply to your own file message and @mention the bot with instructions. The connector downloads the
   original message resource when the executor is chosen. Existing bot installs
   need the Feishu message resource permission.

### App 内开发端口预览

App 调用**浏览设备本机的 Core**，用本机管理凭据开关预览。已有配对、局域网地址与 Tunnel 地址沿用设备设置。执行机上的网页服务可以只监听 IPv4 回环地址。

| 操作 | 本机 API |
| --- | --- |
| 打开本机 Task 的网页 | `POST /v1/tasks/{task}/port-preview`，请求体 `{"port":3000}` |
| 打开配对执行机的网页 | `POST /v1/hosts/{host}/tasks/{task}/port-preview`，请求体相同 |
| 关闭预览 | `DELETE /v1/port-previews/{id}` |

打开返回 `{"id":"…","url":"http://127.0.0.1:<临时端口>/.cala/open/<一次性票据>","expires_in":3600}`。
在同一设备的 App WebView 中导航到原样返回的 URL；票据兑换为 HttpOnly Cookie 并跳转至网页根路径。每次打开创建独立监听器，App 应为每个预览使用隔离的 WebView 存储，并在关闭页面时调用关闭接口。监听器也会在一小时后或本机 Core 退出时关闭。此接口要求浏览设备运行本地预览监听器，部署在 Mac mini 的 Core 返回的回环地址仅对 Mac mini 有效。

每个网页请求通过现有选路器取得当前可用线路，由本机 Core 向执行机认证并建立 WebSocket 字节流，执行机连接指定的本机 HTTP 端口。已有 Tunnel 需要允许 WebSocket 升级。浏览设备渲染原始 HTML，支持同源资源、表单和 WebSocket 热更新。开发服务器的绝对回环重定向会映射回预览地址；页面脚本中的硬编码地址仍由 WebView 自己解析。网络切换后，本地 URL 保持有效，新请求和重连使用新线路。已发送的表单不会自动重放，已断开的 WebSocket 由网页重新连接。

## 设备配对

每台电脑的 Cala Core 独立签发本机的配对邀请和设备凭据。Cala Pair 分配临时短码。已有 Host Bearer Token 继续可用。设备可以切换已授权主机上的所有 Space。

| API | 凭据 | 用途 |
| --- | --- | --- |
| `PUT /v1/pairing/endpoints` | Host | 保存本机地址和可选远程入口，跨重启保留 |
| `GET /v1/pairing/endpoints` | Host 或设备 | 读取 `{host_id,local_url,remote_url}`；无配置时两个 URL 均为 null |
| `GET /v1/pairing/routes` | Host | 读取本机 `{https,relay}`。每项为 null 或 `{url,managed}`，Relay 另有 `connected` 表示控制连接状态。环境变量提供的线路为只读。永不返回注册密钥。 |
| `PUT /v1/pairing/routes/{kind}` | Host | `kind` 为 `https` 或 `relay`，提交 `{url,key?}`。新增 Relay 或更换地址时须提供注册密钥。验证通过后保存并立即生效，返回线路列表。 |
| `DELETE /v1/pairing/routes/{kind}` | Host | 移除指定类型，保留另一条线路。与更新一样，线路变化后使原配对码和备用链接失效。 |
| `WS /v1/pairing/channel?probe=true` | 无 | 测试 HTTPS 入口的 WebSocket 转发，返回公开的本机 host_id 后断开。 |
| `GET/POST/DELETE /v1/pairing/code` | Host 或设备 | 查询、获取或取消当前主机的 8 位一次性配对码。桌面本机默认用 `POST ?mesh=true` 发起 Cala Mesh 邀请，省略参数保持单向兼容。相同模式复用有效码，切换模式使旧码失效。返回 `state,code,link,expires_at,host_name,kind,mesh`。正常生成短码时 `link` 为 null。仅在 Pair 关闭、登记失败或 5 秒内未取得有效短码时，`code` 为 null，`link` 返回可粘贴的一次性邀请。GET 另返回 `can_mesh`，表示能否管理 Mesh 邀请。仅本机和直接配对到本机的 Mesh 控制端具备该权限。普通配对、对等电脑、经引荐取得的凭据不能查看、更换或撤销有效的 Mesh 邀请。GET 成功配对后返回 `state: paired` 和 `paired_name`。桌面可通过 `/v1/hosts/{id}/pairing/code` 访问已连接主机，写请求携带 Idempotency-Key。 |
| `POST /v1/pairing/invites` | Host | 传 `{}` 使用已保存的地址；未配置返回 409。显式传入的地址仅对本次邀请生效 |
| `GET /v1/pairing/host` | 无 | 返回 `{"host_id":"…"}`，用于辨认地址对应的主机 |
| `POST /v1/pairing/claim` | 一次性码 | 兑换设备 Token |
| `GET /v1/devices`、`DELETE /v1/devices/{id}` | Host | 列出设备，或立即撤销其后续访问。macOS 的列表响应另含本机 `keep_awake: {enabled, failed}` |
| `PUT /v1/device/keep-awake` | Host | 仅 macOS 支持。提交 `{"enabled":true}` 或 `{"enabled":false}`，立即应用并持久化，返回 `{enabled, failed}` |

**保持电脑唤醒** 默认开启。`enabled` 表示本机偏好，`failed` 仅在需要防休眠却未能向系统申请时为真，重新提交同一值即可重试。执行机 Core 在本机有工作运行时，或配置了 HTTPS / Relay 且接通电源时，阻止系统因闲置休眠。等待审批、仅局域网配对不单独触发。关闭后立即释放，不改变屏幕熄灭策略。

**Mac mini** 首次设置时提交下面的 JSON 到 `PUT /v1/pairing/endpoints`。`local_url` 是手机可访问的地址。示例中的局域网 IP 需换成实际值。`remote_url` 要求 HTTPS，省略或传 null 会清除保存的值，恢复使用 `CALA_REMOTE_URL`（若有）。该接口只保存地址，监听接口和 Tunnel 由部署方配置。

```json
{"local_url":"http://192.168.1.20:4318","remote_url":"https://mini.example.com"}
```

**显示二维码** 时请求 `POST /v1/pairing/invites`。响应格式如下，`expires_at` 是 Unix 秒。仅将 `qr_payload` 编成 JSON 二维码，主机 Token 始终留在 Mac 上。

```json
{"expires_at":1800000000,"qr_payload":{"version":1,"host_id":"…","local_url":"http://192.168.1.20:4318","remote_url":"https://mini.example.com","code":"…"}}
```

**已配对设备重连** 时，iOS 在带配对凭据的请求中发送 `X-Cala-Device-Model`（`iPhone`、`iPhone Duo`、`iPad`）。Core 仅在型号变化时更新对应记录，设备列表默认直接显示机型（如 `iPhone Duo`），保留自定义名称及原授权。`GET /v1/devices` 返回可空的 `mobile_model`。旧客户端可省略此请求头。设备列表的 `online` 表示最近 20 秒内收到过该配对设备的认证请求，仅用于展示连接活跃状态。

**手机首次扫码** 后向匹配的主机提交 `POST /v1/pairing/claim`，请求体为 `{"code":"…","device_name":"iPhone"}`。成功返回 `{"device_id":"…","token":"…"}`。邀请码有效五分钟，只能成功兑换一次。手机保存 host_id、两个入口、device_id，并把 token 放入系统安全存储。

**Wi-Fi / 5G 切换约定（客户端负责）**

1. 同一局域网优先尝试 local_url；已知当前使用蜂窝网络时直接尝试 remote_url。网络变化或恢复前台时，用短超时请求候选地址的 `GET /v1/pairing/host`，不带凭据。超时、网络错误、响应无效或 host_id 不匹配时试另一地址。禁用自动跨站重定向。host_id 用于区分设备，公网传输依赖 HTTPS。
2. 在匹配的地址上带设备 Bearer Token 请求 `GET /health`。200 即可切换；401 表示该凭据无效，应提示重新配对。两个地址都暂不可达时保留凭据并稍后重试。
3. 重连后继续使用原来的事件游标 `GET /v1/events?after=…`，并刷新快照。发起过的写请求如果响应丢失，先读回状态再决定是否重试，避免重复建 Task。
4. 对已保存过主机配置的设备，可在已认证连接上重新读取 endpoints 并更新本地缓存。若新旧两个入口都已失效，需要重新扫码获取新地址。

### GPUI 与 iOS 工作区

GPUI 桌面端直接访问 Core。参见 [iOS 功能表](mobile-features.md)。

[原生 iOS App](../ios/README.md)独立打包 iOS 页面，通过原生 URLSession 访问配对的 Core，凭据保存在钥匙串。

在桌面「设置 → 设备 → 配对码」生成邀请。复制的 `cala://pair#…` 链接由接收端解析，片段为 Base64 编码的 JSON，包含 `name,expires_at,qr_payload`。仅输入 8 位短码时需要查询登记服务。iOS 调用 [Cala Pair](remote-pairing.md) 的 `POST /v1/pair/resolve` 取回邀请，核对主机身份后调用目标主机的 `POST /v1/pairing/claim`。可在桌面撤销设备访问。

iOS 使用配对时取得的局域网、HTTPS 或 Relay 地址访问主机，网络变化时重新选择线路。

### 自建 HTTPS 入口

将已有 HTTPS 域名反向代理到目标 Core（默认 `http://127.0.0.1:4318`），支持 WebSocket 升级。在桌面「设置 → 设备 → 外网访问」中测试并保存。也可手动写入 Core 数据目录的 `remote.env`，例如 `CALA_REMOTE_URL=https://mini.example.com`，然后重启 Core。两种方式均需生成新邀请。若同时配置了 Relay，v2 直连还需支持 `/v1/pairing/channel`。仅使用 HTTPS 时无需运行中继。

可分别通过局域网和外网请求 `GET /v1/pairing/host`，检查返回的 `host_id` 是否一致。线路配置、短码服务与邀请链接见[配对和自建线路](remote-pairing.md)。

### 多主机通信

App 用本机管理 token 访问以下接口。每个方向单独签发凭据。默认 Cala Mesh 配对确认后交换两个方向的授权。每台远端 Core 均须支持 peer protocol 2。用执行机已有的 `POST /v1/pairing/invites` 获取邀请。

| 本机接口 | 用途 |
| --- | --- |
| `POST /v1/peers/code/preview` | 提交 `{code}`，返回 `host_id,name,kind,local_name,local_kind,mesh`，不消费邀请，不建立授权。 |
| `POST /v1/peers/code` | 确认时提交 `{code,expected_host,mesh}`。Core 再次解析并核对主机和模式，变化时返回 409。Mesh 下附带一次性回邀，检查返回值 `reverse_connected` 判断是否互控。未带 `expected_host` 的旧请求沿用显式 `allow_control`。 |
| `POST /v1/peers` | 提交 `{"qr_payload":{…},"name":"Mac mini","device_name":"MacBook"}`。返回 `host_id`、设备名、连通状态和当前路径。 |
| `GET /v1/peers` | 返回 `peers[]`。状态为 connecting、online、offline 或 unauthorized，已连接的路径为 lan 或 tunnel。 |
| `DELETE /v1/peers/{host_id}` | 界面传入 `?grant_id=…` 以限定本次配对。清除本机出站授权、凭据和缓存，同一事务登记待注销记录。后台通过原配对路径按授权 ID 注销，离线或重启后继续重试。反向授权独立。 |
| `GET /v1/pairing/grants/{device_id}` | 控制端以本次授权的原凭证查询。返回主机与授权 ID，200 表示有效，410 表示主机已撤销。匹配的撤销回执触发本地清理和确认，超时或普通 401 不删除配对。 |
| `DELETE /v1/pairing/grants/{device_id}` | 释放指定授权。控制端发送仅用于注销的 `Cala-Release-Proof`（原凭证的 SHA-256 小写十六进制摘要）。成功或已不存在均返回同一 `device_id` 与 `state: released`，旧请求不会删除新配对。 |
| `GET /v1/workspace/snapshot` | 返回 `hosts[]`，本机在首位。每项包含 peer、snapshot、stale，远端另有 updated_at（Unix 秒）。首次读取且无缓存时 snapshot 可以是 null。各主机并行刷新，超过 750 ms 先返回缓存，后台刷新完成后下一次读取可见。 |
| `GET /v1/hosts/{host_id}/events?after=N` | 按执行机的游标增量拉取，返回原始 next_cursor。切换线路继续使用同一游标。 |
| `GET /v1/hosts/{host_id}/…` | 支持 snapshot、agents、providers、providers/usage、agents/{id}/models、spaces、spaces/{id}/snapshot、tasks/{id}、tasks/{id}/requests、tasks/{id}/session/history、operations/{operation_id}。 |
| `POST /v1/hosts/{host_id}/…` | 支持 topics、topics/start、topics/{id}/run、tasks、tasks/{id}/run、reply、steer、stop、interrupt、resume，以及 tasks/{id}/requests/{request_id}/respond。请求体与执行机的原 API 相同，必须带 UUID 格式的 Idempotency-Key。创建 Task 使用执行机的 topic_id。 |

**写入回执**　每次用户操作生成一个 UUID。回执保留期间，同一键和同一请求返回原结果，同一键用于不同路径或请求体返回 409。创建 Task 和成功回执一并提交。投递中断可能得到 delivery_unknown，查看历史或审批状态后再决定下一步。

转发写请求时丢失响应，本机返回 502 和 `{"state":"delivery_unknown","operation_id":"…"}`。通过同一主机的 operations 接口查询。finished 包含原 status 和 result，pending 表示执行中，delivery_unknown 表示结果仍待核对。执行机尚不可连接时返回 503。普通回复和插话的最终回执保留 7 天，404 可能表示已过期，不能据此补发。详见[保留规则](#recovering-a-pending-send)。

**选路**　Core 记住通过 LAN 配对时的网络指纹（接口与默认网关 MAC）。macOS 和 Linux 可识别该指纹，其他网络或无法识别时使用已配置的远程线路。通过 Tunnel 首次配对仅登记 Tunnel 信任。在可信局域网并行探测两条路径，给 LAN 300 ms 优先窗口。网络变化、唤醒或当前路径失败时重新选路。离线重试间隔从 1 秒退避到 30 秒。使用明文 LAN 入口时应在可信网络配对和使用；无线网络名称或网段重合不会单独触发 LAN 授权。

### SSH 执行机

使用 `cala peer ssh mac-mini` 或本机管理接口 `POST /v1/peers/ssh`，请求体为 `{"target":"mac-mini"}`。系统 OpenSSH 使用本机配置、SSH agent 或已有密钥进行非交互认证。别名可以配置 Port 和 ProxyJump。首次连接记录主机密钥，密钥变更由 OpenSSH 拒绝。

目标机需要 curl。Core 优先复用远端回环端口 4318 上兼容的服务，或启动已有的 cala-core。空主机由远端自行下载 Core，下载地址暂未预设。需要启用自动安装时，在远端 SSH 环境设置 `CALA_SSH_RELEASE_BASE_URL`。安装器从该地址的 `v<本机 Core 版本>/` 目录下载 `SHA256SUMS` 和 `cala-core-<系统>-<架构>`，校验成功后原子安装。未配置地址、下载失败或校验失败时，配对会返回具体错误。部署以 SSH 用户身份运行，启动日志在远端数据目录的 `ssh-core.log`。

配对成功后设备的 `path` 可以是 `ssh`。关闭桌面或断开 SSH 后，远端 Core 保持运行；本机 Core 重启后会重建转发。远端机器重启后，重新执行连接命令即可启动 Core。解除配对只移除本机连接，保留远端任务与数据。

### 可选 Cala Relay

Core 可以同时使用局域网、自建 Relay 和自建 HTTPS。持续连接时优先可信局域网，远程线路按可达性探测，当前线路失败时优先尝试另一条。请求、回执、事件游标和预览使用同一选路器。

**中继节点**　构建并启动 `cala-relay`。环境变量 `CALA_RELAY_HOST_KEYS` 接受逗号分隔的执行机注册密钥，每台执行机独立生成一个，例如使用 `openssl rand -hex 32`。服务默认监听 `127.0.0.1:4320`，可通过 `CALA_RELAY_LISTEN` 修改。在节点的 HTTPS 入口透传 WebSocket Upgrade、Authorization 以及路径。

**执行机**　同时指定 `CALA_RELAY_URL` 和匹配的 `CALA_RELAY_HOST_KEY`。省略两项时关闭 Relay。执行机在数据目录生成 `relay-identity.json`，重启沿用其中的身份。主机出站连接中继，空闲时仅保留控制连接。

**配对**　在原有设备邀请入口生成新码。版本 2 邀请携带中继地址、路由标识和执行机的公开证书。客户端只信任邀请中的证书，三条线路都在内层 TLS 中传输设备 Token 和业务数据。`POST /v1/peers` 的响应新增 `relay_ready`，表示配对时经过中继访问目标 Core 的认证健康检查结果。配对成功而中继暂不可达时仍可使用 LAN。已有版本 1 配对继续使用原线路，重新配对后可使用 Relay。设备列表的路径新增 `relay`。

**本地验证**　运行 `cargo build --bins`，然后运行 `python3 scripts/smoke_relay.py`。测试使用回环模拟两端和中继，覆盖证书不匹配、LAN 切换、操作回执、中继重启和网页预览。只有回环地址允许用 HTTP 作为 Relay origin。

## 群聊 Connector 的执行设备与托管

`PATCH /v1/spaces/{id}` 的 `connections.feishu` 和 `connections.slack` 可分别更新。省略保留原值，`null` 启用全部连接，`[]` 禁用该平台的所有连接。飞书和 Lark 允许一个群绑定多个项目，详见下文。Slack 仍然要求一个频道只绑定一个项目。同一执行机上的重复 Slack 外部绑定返回 409，多个执行机绑定同一频道时暂停投递。Slack 用户在 Topic 线程里发送「@机器人 回答 …」即可答题；同时有多项提问时，机器人会列出可回答的问题供选择。

Slack 的建 Topic 卡支持选择执行设备、记住对应项目、直接或指挥执行以及「仅保存 / 创建并开始」。审批和消息使用原 Task 的设备引用。托管配置、Socket Mode 清单和完整动线见[群聊执行流程](design/connector-execution.md)。

## Project Radar

Each project in a board snapshot includes `radar_pending`, the unfiltered Radar Review count for that project. Each finding with no linked Topic and no archive flag counts once, regardless of how many reports it contains.

Each Project has one Radar. All its sources share one analysis queue. Manual review is the default. **Auto Mode** uses the same `auto_start` setting for new findings and later feedback.

- A new finding starts one Topic. Existing unstarted findings stay in Review. Archived findings and archived Topics receive no automatic work.
- A new report matched to an existing Topic goes to its original entry Task, including when someone started the Topic manually. Core waits for that Task to reach `completed`. It never interrupts an active turn or answers a pending approval. Reports are delivered oldest first, up to five per turn with up to 2,000 characters each. Full reports remain available in Radar.
- Pausing Radar or restarting Core preserves queued reports. Disabling `auto_start` cancels queued starts and follow-ups. Archiving a Topic cancels its queued follow-ups. Existing turns continue. Re-enabling automation or restoring a Topic does not replay historical reports.

| Method | Path under `/v1/projects/{project}/radar` | Input or result |
| --- | --- | --- |
| GET | base path | Project policy, sources, findings, errors and pending analysis count. Active batches include their ID and elapsed time. |
| GET | `/findings` | Cursor-paged findings; `q`, `status`, `before`, `limit` |
| PATCH | base path | `{"auto_start":true}` |
| POST | `/start`, `/stop` | Set the Project Radar's persistent `running` state. Repeating a command is safe. |
| POST | `/restart` | Restart analysis for this project. Accepts an optional `analysis_id` query parameter. Returns `{"restarted":true}` when a restart or immediate retry was requested. |
| POST | `/sources` | `{"kind":"github","target":"owner/repo"}` → source ID. CLI: `cala radar github add PROJECT OWNER/REPO`, `list PROJECT`, `remove PROJECT SOURCE_ID`. |
| POST | `/sources` | `{"kind":"reddit","target":"subreddit_name"}` → source ID. Adding an existing source enables it again. |
| GET | `/channels/{kind}` | List configured sources of this kind. |
| POST | `/channels/{kind}/{target_or_id}/remove` | Remove a monitored source and retain historical evidence. Use its ID if the target matches multiple accounts. |
| PATCH | `/sources/{id}` | `{"enabled":false}` pauses collection and preserves evidence. |
| POST | `/sources/{id}/messages` | An authenticated push adapter sends `{"external_id":"123","text":"Login fails","url":"..."}`. Repeated IDs on the same source are deduplicated. |
| GET | `/findings/{id}/evidence` | Original texts, platform message IDs, source targets, and available links |
| POST | `/findings/{id}/start` | Start once. Returns `topic_id`, including on repeat calls. |
| POST | `/findings/{id}/archive`, `/findings/{id}/restore` | Archive a pending finding or restore it to manual review. |

For browsing, use `GET /radar?include_findings=false` for policy/sources without fetching all findings. `GET /radar/findings` returns `{findings,next_cursor,counts}`; `GET /radar/findings/{id}/evidence` returns `{evidence,next_cursor}`. Both accept literal keyword `q`, integer `before` and `limit` (1–100; defaults 40 findings / 30 evidence). Pass `next_cursor` as `before` when scrolling near the bottom; null means exhausted. Order is descending insertion cursor, stable when new records arrive. Counts appear only on the first findings page, respect keyword search and include all statuses. `status` accepts `pending`, `working`, `needs_you`, `done`, `archived`; linked findings reflect Topic status. Finding search covers title and evidence body. Evidence search covers body. Findings include `source_kinds`, `source_count`, `evidence_count`, `latest_at` and linked `topic_title`. Evidence includes `source_kind`, `target`, `external_id`, `url`, `text`, `received_at`. Times are Core receipt times in Unix milliseconds, not platform publication dates; historical unknown times are null. Clients should debounce search and discard stale responses, and refresh pages explicitly rather than polling the full list.

`cala radar show PROJECT`, `cala radar evidence PROJECT FINDING`, and `cala radar open PROJECT FINDING` operate on the local execution device. The evidence command reads all pages and prints the reports in chronological order. Select a paired execution device with the usual global `--host ID` flag. The same routes support the existing peer proxy and write receipts.

Use `cala radar stop PROJECT` and `cala radar start PROJECT` to pause and resume monitoring. Radar starts enabled by default. Stopping pauses polling, classification and automatic dispatch. Running Tasks continue. Pending items, source settings and cursors survive restart. Push senders receive HTTP 409 while stopped and can retry after resume.

The Radar snapshot includes `analysis_pending`, the number of unclassified reports across all sources, including the active batch and scheduled retries. This is separate from the board's review count. During analysis, `analysis_id` identifies the current attempt and `analysis_elapsed_ms` measures its duration on the Core. Clients can advance the displayed timer locally.

Use `cala radar restart PROJECT` to cancel just the active analysis. The scheduler reads the unfinished reports again. While waiting for a retry, this command makes delayed reports eligible immediately without resetting split sizes or attempt counts. Collection, source cursors, committed findings and existing Topics are unaffected. A paused Radar returns HTTP 409. An idle queue returns `{"restarted":false}`.

To scope a restart to the batch on screen, send `POST /restart?analysis_id=<id>`. For a delayed retry, send `?analysis_id=` to require that no batch is running. A mismatch returns `{"restarted":false}` and leaves the current batch alone. Omitting the parameter targets the current state at request time.

### Feishu group setup

Use `cala radar feishu add PROJECT` to monitor all bound Feishu groups using each binding’s account. With no target, the API adds all matching groups in one transaction and returns `ids` plus the first `id` for older clients. Set `account` to limit the selection to that account. For paired projects the executor asks reachable account hosts for bound groups. The owner reads history only while the binding remains active and keeps credentials on its device. Use `cala radar feishu add PROJECT oc_CHAT_ID` to add another group, `cala radar feishu list PROJECT` to list groups, and `cala radar feishu remove PROJECT oc_CHAT_ID` to stop monitoring one. The API equivalent is `POST /v1/projects/{project}/radar/sources` with `{"kind":"feishu"}` or explicit `target` and optional `account`. Repeating the call reuses the same source.

Feishu and Slack are optional extensions on the Core hosting the accounts. Setup targets the directly connected Core. Desktop Settings and the CLI can also target a paired Core using the host proxy or `cala --host ID …`. The host owns the installation, Node runtime, processes, credentials and account catalog.

| Core API | CLI |
| --- | --- |
| `GET /v1/extensions` | `cala extension list` |
| `POST /v1/extensions/{service}/install` | `cala extension install feishu` |
| `POST /v1/extensions/{service}/update` | `cala extension update slack` |
| `POST /v1/extensions/update` | `cala extension update` |
| `DELETE /v1/extensions/{service}` | `cala extension uninstall slack` |

All return a map keyed by `feishu` and `slack` with `installed`, `ready`, `external`, `current` (null for unversioned or missing packages), and `latest` (compatible with this Core release). Updating all skips absent and externally managed extensions. Uninstall stops the service and retains accounts, bindings and shared Node. After reinstall, reconnect the account explicitly. The legacy installations and install routes under `/v1/connectors` return readiness booleans.

`GET /v1/connection-catalog` lists accounts on the selected Core. Space and Project pickers use the federated catalog. Slack setup takes host or paired Core credentials. Browser and phone pairings can manage extensions on their directly connected Core, but cannot submit Slack credentials.

Settings uses `GET /v1/connection-catalog?profiles=true`. The response immediately includes the last known Feishu or Lark bot name and optional `avatar_url`. A connected worker can return `profile_pending: true` while it refreshes stale data. Clients may briefly recheck the catalog without blocking controls. A shared five-minute interval per bot covers settings requests, reconnects and failed attempts. The regular catalog and account pickers only read cached data.

Feishu and Lark share the `feishu` extension, bindings and API routes. Each account in the `feishu` catalog carries a `brand` of `feishu` or `lark`. Existing accounts keep their IDs. Start the first Feishu scan with `POST /v1/connectors/feishu/setup?draft=default` and the first Lark scan with `POST /v1/connectors/feishu/setup?draft=lark`. Additional drafts use a fresh UUID for Feishu or `lark-<UUID>` for Lark. Poll GET on the same path. DELETE cancels an ungranted scan. The connector registers the returned identity with Core after authorization. The connection catalog exposes phase and enabled status without the QR matrix. Existing accounts use `?account=ID` for POST (connect), GET (status) or DELETE (disable). Slack reports `ready` when running and gets its display name from the authenticated workspace. Explicit names take precedence.

`cala connector list`, `cala connector status SERVICE ID` and `cala connector connect SERVICE ID` operate on accounts on the selected Core. Use `feishu`, `lark` or `slack` for SERVICE. Omitting ID uses that service’s default account. Cala Bot uses `client_connect` to install and authorize inline in the requesting window. Only the native connection controls receive the QR matrix or Slack credentials. Core verifies Feishu or Lark `phase=connected` or Slack `ready=true` before acknowledging success. Settings also supports direct authorization. Core supervises enabled workers and retries failed processes with exponential backoff from one to sixty seconds. Manual disconnect persists until explicitly re-enabled.

For managed Feishu or Lark apps, request group history via `POST /v1/connectors/feishu/setup?account=ACCOUNT&radar=true` on the connector host. Use the existing setup status endpoint for QR authorization. This upgrades the same app and requests tenant scopes `im:message:readonly` and `im:message.group_msg`. Tenant approval and membership in the target group are required. The ordinary chat setup still requests mention-only access. External workers manage their own permissions. The Project Radar and Feishu account must both be enabled for polling.

#### Feishu message routing

Each Feishu or Lark row in `GET /v1/connection-catalog` and `GET /v1/workspace/connections` includes a `route` summary with `role`, `project_ids`, `visibility` and nullable `grant`. A grant adds `authorization` with `phase`, `canSend` and `message`. Only `GET /v1/connectors/feishu/route?account=ID` includes `qr`, `size` and `expires` during scanning. This detail endpoint also returns eligible `projects`, each with `id`, `name`, nullable `icon`, `space` and the account’s bound chat IDs in `groups`.

`GET /v1/connectors/feishu/groups?account=ID` lists the selected bot’s active joined groups in recent activity order. Each page returns `groups` with `target`, `name` and nullable `avatar`. Pass the returned `cursor` to load more until null. Radar snapshots include local `project_groups` (account and target) allowed in the Space and optional source names and group avatars. The existing source and binding APIs still accept chat IDs.

Chat bindings in `GET /v1/connectors/feishu/bindings`, `GET /v1/connector-channels` and `GET /v1/external-channels` include optional `name` and `avatar` fields. Route details keep `projects[].groups` as chat IDs and include known names in `group_names` keyed by bound chat ID. The worker refreshes names and avatar URLs in the background every ten minutes with the bot’s chat read permission. Failed lookups retain the previous name. Clients can display the ID until a name is available.

POST to the detail endpoint to save a role, project membership or both. Omit `role` to preserve personal settings and authorization. Omit `project_ids` to preserve projects and group bindings. Both roles accept `visibility` of `private` (default) or `original`. Direct messages from the paired owner to a personal Bot always receive a private Bot reply, regardless of visibility. They use the app scope `im:message.p2p_msg:readonly` and require no user grant. Project Bots ignore direct messages.

- `{"role":"personal","authorize":true,"replace_personal":true}` assigns the owner’s Cala Bot. Only one account per Core can hold this role. Replacing it atomically clears the old grant and returns the previous account to project-only mode with its bindings intact. Without replacement a conflicting assignment returns 400. Set `authorize` to true for a new grant, false to disable it, or null/omit to keep it. Poll GET for status. Sending as the user requires a write grant and owner confirmation.
- `{"role":"project","project_ids":[]}` explicitly clears the projects and sets the default role. Both roles accept eligible project IDs. Legacy channels and single-project routes retain their projects. Removing a project unbinds its groups for that account.

`GET /v1/connectors/feishu/bindings` returns project chat bindings, optionally filtered by `account`. POST accepts `kind: "chat"`, `project_id`, `target` and optional `account`. Each chat row identifies a unique `(project_id, kind, account, target)`. POST `/v1/connector-channels` with `{"host":"","space":"personal","project":"inspiration","platform":"feishu","account":"default","target":"oc_CHAT","action":"add"}` to enable a project Bot and append a group. Adding is the default with a target. This also works for the personal Bot. Use `remove` with the same fields to remove only that group and retain project membership. For paired devices the account host owns membership and the executor reconciles external bindings when read.

When the owner mentions the personal Bot in a group topic, the worker uses the topic’s execution session. Replies to a project card still target that task. For a mention outside a topic, the worker uses the same candidate scope as a project Bot. Even with one candidate it requests intent classification via `POST /v1/connectors/feishu/match` with `owner_intent: true`. A matching ID starts a project task. Clear project work with several plausible projects returns `{"pick":true}`. Other requests, empty scopes and classification failures go to the personal conversation. Owner DMs and explicit `/ai` stay personal. Other members can only invoke project work.

When a tenant member mentions a project Bot, only projects bound to that group on that Bot are candidates. An unbound group uses all available projects on the Bot. A single candidate starts immediately. With several candidates the worker asks the selected Agent to match the request and quoted context. On uncertainty only the sender may pick from the card (up to four buttons, otherwise a dropdown). Selection updates that card in place and never changes bindings. Replies to a task card continue its task in the original group.

Personal workers send `channel: {address: {platform, account, conversation}, methods, questions, approval, routing?}` and optional `chat` context. Feishu derives the conversation from the app, chat and thread. Group topics set `routing: "session"` for both mentions and `/ai`. Each topic keeps the agent selected when it was first bound. Desktop and iOS keep their own shared home.

The [Channel adapter](../connectors/shared/channel.js) derives methods from implemented handlers. `send` and `receive` together enable duplex. Either alone is one-way. `update`, `append`, `stop`, `context` and confirmed `publish` are independent. In-turn interactions require duplex and paired display and decoding handlers. `questions` lists supported shapes (`text`, `single`, `multiple`, `form`). Multi-question prompts need `form`. Approval requires its own handler.

In a Feishu DM, reply to the running card to supplement it, or to the question card to answer it. Approvals require their own action. A completed delivery from a single delegate carries its `flow` so an explicit reply can start a new request in that context.

Workers poll `GET /v1/connectors/bot/{platform}/{account}/requests/{id}` for their original user message ID. DELETE stops only that request and its delegates. A pending result may include `context` with a read ID and cursor. The worker resolves the original chat and posts the page to `/v1/connectors/bot/context/{read}`. Earlier Feishu clients can use the legacy Feishu paths and `feishu.interactive` input.

During execution, the same poll returns the active `flow`, optional `step` and `draft`, or a pending `request`. The worker streams changing drafts, questions and the final DM reply into one private card. It submits the displayed request ID and reply to `/v1/bot/actions`. Text can answer questions. Approvals require an explicit card action. Group publication uses its own preview and confirmation.

The optional `activity` on the originating request includes `total` and up to 40 recent `items` in chronological order, even after completion. Tool items update in place from `running` to `done` or `failed`. The worker keeps this history in the owner's DM and skips card updates while the same form is awaiting a reply, so local edits survive background progress.

### Email channel

Connect the mailbox once on the Core that owns the Project. App clients use the following authenticated endpoints, also available through the paired-host proxy.

| Step | API | Client behavior |
| --- | --- | --- |
| Choose a mailbox | `GET /v1/connectors/email/accounts` → `{"accounts":["feedback@gmail.com"]}` | Pick a saved address or enter a new one. |
| Enter a new address | `GET /v1/connectors/email/discover?address=feedback%40gmail.com` → `{"provider":"gmail","host":"imap.gmail.com","port":993}` | If `supported` is false, show the required authentication method. Otherwise prompt for the mailbox credential. A non-null `host` is prefilled. Only ask for a hostname when discovery returns null. |
| Connect | `POST /v1/connectors/email/accounts` with `{"address":"feedback@gmail.com","password":"<app password>"}` → `{"address":"feedback@gmail.com","folders":["INBOX","X-Feedback"]}` | Core logs in over TLS, lists selectable folders and saves the credentials. A failed login leaves the previous connection intact. Repeat to change credentials. |
| Reuse an existing mailbox | `GET /v1/connectors/email/folders?address=feedback%40gmail.com` → `{"folders":["INBOX","X-Feedback"]}` | Select the target folder. A fresh connection already returned this list. |
| Start monitoring | `POST /v1/projects/{project}/radar/sources` with `{"kind":"email","account":"feedback@gmail.com","target":"X-Feedback"}` | Reuses the same source on retry. A stopped Project Radar resumes through its existing start command. |

Automatic settings cover Gmail, Yahoo, QQ/Foxmail, NetEase (163, 126, yeah.net), iCloud, Fastmail and AOL. Personal Outlook/Hotmail/Live/MSN domains return `auth:"oauth2",supported:false`. For unknown domains the discovery endpoint uses the system DNS resolver through the existing Node runtime to look up `_imaps._tcp` (two-second timeout). Pass the returned hostname and port into connect. If no service is advertised, show manual settings. For other domains the connect payload also requires `host`; `port` defaults to 993 and `user` defaults to the email address (local part for iCloud). Folder strings are IMAP wire names; send the selected value unchanged. The Core stores mailbox credentials locally in its mailbox settings file. Setup currently supports IMAP LOGIN over TLS with a password or app password. OAuth-only accounts require another authentication method.

CLI clients can call the same connection endpoint with `cala email connect -` (JSON request on stdin), then:

```bash
cala email list
cala radar email add PROJECT feedback@gmail.com X-Feedback
cala radar email list PROJECT
cala radar email remove PROJECT SOURCE_ID
```

The source body is `{"kind":"email","account":"feedback@example.com","target":"Feedback"}`. Omitting the CLI folder selects INBOX. Use an ASCII IMAP folder name or its server-side modified UTF-7 name. Point it at a dedicated feedback folder: all mail delivered there is eligible for Project analysis. The first successful connection records the current end of the folder. Subsequent polls read new messages without marking them read, retain their UID checkpoint across restarts and stops, and establish a fresh baseline if the mailbox UID validity changes. Each poll reads up to 16 messages, extracting the subject and text from the first 256 KiB of each message.

For X feedback, route notification emails and optional public search alert emails into this folder using your mail provider. Create the search subscriptions with your chosen search service. Original X/Twitter post links (including Google alert links with an embedded destination) become evidence links, deduplicated by post within the source. New findings from linked X mail await manual review. Delivery and coverage depend on the senders. Shortened links with opaque destinations remain ordinary mail.

### Gmail authorization and X feedback setup

The desktop client opens **Connect Gmail → Choose Google account → Allow read access**. The Core that owns the Project manages the offline grant. Configure a Google **Desktop app** OAuth client with Gmail API enabled on that Core (`CALA_GOOGLE_CLIENT_ID` and the Google-issued `CALA_GOOGLE_CLIENT_SECRET` when supplied). A public distribution needs its own registered client and applicable Google verification. Generic email discovery returns `preferred_auth: "google_oauth"` for Gmail when configured. Existing IMAP connections continue to work.

1. Bind a temporary HTTP listener on the desktop running the App, on `127.0.0.1` with an OS-assigned port. POST `/v1/connectors/gmail/start` with the resulting `redirect_uri`. Open the returned `authorization_url` in the system browser. This callback design is for desktop; mobile requires its own Google client and redirect handling.
2. Match callback state to the request. POST the returned `{state,code}` to `/v1/connectors/gmail/finish` on the same Core. It checks single-use state and PKCE and returns the Google-verified `address`. On denial, close the listener. Unfinished flows expire in ten minutes. For a remote Core the App receives the loopback callback locally and forwards the code over the authenticated paired connection.
3. GET `/v1/connectors/gmail/accounts` for saved addresses. For general email feedback, GET `/v1/connectors/gmail/labels?address=...` and use the selected label ID as the source target. POST `/v1/projects/{project}/radar/sources` with `{"kind":"gmail","account":"you@gmail.com","target":"Label_123"}`. These APIs support the usual paired-host proxy.
4. The Core polls Gmail's messages API using paginated time windows and persists the cursor with the evidence. It refreshes the access token from its local grant. Reauthorize the same address after a revocation. Stop and start use the existing Project Radar controls.

**Suggested X setup in the App** (backend available, screens pending):

1. In Project Radar select **Add source → X feedback → Gmail**. Show connected accounts first. For a new connection, disclose that Google grants mailbox-wide read access and that matching feedback will be analyzed by the Project's configured Agent, which can use a cloud provider.
2. Confirm this mailbox receives notifications for the intended X account. Provide the [X email notification settings](https://x.com/settings/email_notifications) and ask the user to enable reply/mention notifications. This preset monitors a mailbox, not a verified X handle; multiple X accounts sharing that mailbox can contribute feedback.
3. Call `GET /v1/connectors/gmail/preview?address=...`. It checks up to ten recent candidate emails from the last 30 days and returns `{"sample_url":"https://x.com/i/web/status/…"}` or `{"sample_url":null}`. Show the linked example, or **Waiting for the first notification**. Preview never queues evidence. API errors should offer retry or reconnect.
4. **Start monitoring** adds `{"kind":"gmail","account":"you@gmail.com","target":"@x-notifications"}`. If the Project Radar is stopped, show its existing Start action. Incoming notification candidates with a recognizable original post link enter normal triage. New findings from these links await manual review. Existing mail in the preview is not imported. No X API token, Gmail filter, label creation, or write permission is required. X may omit notifications; opaque tracking links and mail from unrecognized senders will be missed. For search alert emails or other sender domains, select a dedicated Gmail label instead.

### Collection and analysis

Each Core runs one Scanner for each polling channel (`feishu`, `gmail`, `imap`, `x`, `reddit`, `github`). The IMAP Scanner handles Source kind `email`. Push ingestion writes directly to the evidence queue. A Scanner polls its eligible Sources across all Projects in due-time order, with at most one in-flight scan per Source. The default is two simultaneous Sources per channel. Other Scanners continue when one is busy.

Use `cala radar scanners` to list limits and `cala radar concurrency feishu 3` to set one. The corresponding endpoints are `GET /v1/radar/scanners` and `PATCH /v1/radar/scanners/{channel}` with `{"concurrency":3}` (positive 16-bit integer). Limits belong to the execution Core, persist across restarts, and support the usual paired-host proxy. New work picks up increases within one scheduler check (normally two seconds). Lowering the limit lets current scans finish. Project Stop prevents stale results from being committed, including from a blocking IMAP call that is still returning.

The Core polls enabled sources from binding time, approximately once a minute. It stores each page and its cursor together. Collection errors are visible on the source and retry after two minutes. Platform history and rate limits apply during extended offline periods.

| Source kind | Target | Core setup |
| --- | --- | --- |
| `email` | IMAP folder | Mailbox address in `account`. See Email channel above. |
| `x` | X recent-search query | `CALA_X_BEARER_TOKEN` with access to recent search. The upstream history window is seven days. |
| `github` | `owner/repo` or an HTTPS GitHub repository URL | Polls GitHub.com every five minutes for newly opened issues and PRs and new conversation comments, starting when added. Each evidence item links to the original. Public repositories work anonymously. For private repositories or a higher shared rate limit, set `GH_TOKEN` or `GITHUB_TOKEN` on the executor with read access to the monitored repository’s issues and pull requests. Inline review comments and historical backfill are outside this source. |
| `reddit` | Subreddit name without `r/` | `CALA_REDDIT_CLIENT_ID` and `CALA_REDDIT_CLIENT_SECRET` for application OAuth, or supply `CALA_REDDIT_TOKEN`. Collects new posts. |
| `feishu` | Group chat ID (`oc_…`) | Select a Space connection with optional source field `account`; it defaults to the Space's preferred available Feishu account. Its bot must belong to the group and be granted access to group message history, including messages without a mention. Collects user text messages. |
| `push` | Adapter or feed name | Submit messages to the authenticated messages endpoint. |

Radar collects reports across sources within one Project for about two seconds from the oldest arrival. Due retries can run immediately. Each Project runs one analysis at a time so the next batch sees committed findings. Up to four Projects run in parallel. Reports are ordered by their arrival or scheduled retry time, whichever is later.

Core uses the selected model's reported context window and any smaller input limit. Native clients reuse cached discovery. If no limit is available, Core budgets 16,384 tokens. It estimates the size of the instructions, project data, candidate findings and serialized reports, allowing space for framing and a reply. A report that would exceed the remaining budget waits for the next batch. Core sends at most 12,000 characters per report and shortens an oversized first report to fit. Original evidence stays intact.

Each batch uses one prompt in a temporary Session with the current Project default Agent and model through its CLI adapter. An unset model uses the provider default. Codex uses the selected Project account. Analysis runs separately from the worktree and does not create a board Task.

The model groups reports by issue or request, matches groups to existing findings, and marks unrelated reports for dismissal. Each report retains its original source and external ID. Core saves each group together. If any report in a new group came from linked X notification mail, the whole finding awaits manual review regardless of arrival order. Matching an existing finding leaves its review policy unchanged.

Once an Agent turn starts, Radar waits for completion, a reported failure or a disconnect. It sends no probes and imposes no time limit on the turn or on gaps in output. A connected Agent that never finishes holds the Project's analysis queue. Collection continues.

Core commits valid groups immediately. Missing, duplicate or invalid decisions retry only the affected reports. An unreadable response retries the submitted batch. Each failed subset is split into batches at most half its size (rounded up), down to one report. Retries run separately from new feedback. Failed launches, connection failures and failed Agent turns also pause new analysis requests for that Project until the next attempt.

The first retry runs two minutes after a failure. The delay doubles on each successive failure up to one hour. Pending evidence, errors, retry sizes, attempt counts and the next retry time survive a Core restart. A successful decision clears the retry state for that report. Retries continue automatically while Radar is enabled. An explicit stop cancels active work and invalidates late results.

Each prompt includes up to 32 findings from the same Project, including archived and started findings. For GitHub comments, Core prioritizes findings from the same issue or PR. Recent findings fill the rest of the first eight slots. Reports take turns selecting the remaining candidates by word and CJK character overlap with the title, with recency breaking ties. Older paraphrases without shared terms can be missed.

Core owns transitions and starts a normal Topic with the Project's execution defaults. Later matches appear in the evidence list and emit a Task event `radar.feedback` even in manual mode. A Radar finding marked `working` has been handed off to its Topic. Read the Task for current execution progress.

### Topic and Task cards in snapshots

Project pickers and `cala project list` use `GET /v1/snapshot?projects_only=true` or `GET /v1/spaces/{id}/snapshot?projects_only=true`. These routes return just `{projects}` with the usual project fields, including extension settings. They skip topics, sessions, Git scans and extension execution. Older servers can return the whole snapshot, so clients extract only `projects`.

`GET /v1/snapshot` and `GET /v1/spaces/{id}/snapshot` add the following fields to the board. Each host's board in `GET /v1/workspace/snapshot` uses the same shape. No per-card request is needed. Example projection (other existing fields omitted):

```json
{
  "snapshot_at": 1730000010000,
  "device": {"host_id":"mini-id","name":"Mac mini","device_type":"macos","state":"online"},
  "topics": [{
    "id":"topic-1",
    "device":{"host_id":"mini-id","name":"Mac mini","device_type":"macos","state":"online"},
    "timing":{"started_at":1730000000000,"finished_at":null,"elapsed_ms":10000,"running_ms":7000,"waiting_ms":3000,"waiting_since":1730000007000},
    "usage":{"input_tokens":80,"output_tokens":20,"cached_input_tokens":null,"total_tokens":100},
    "attention":{"request_id":"q1","kind":"question","title":"Which target?","since":1730000007000}
  }],
  "tasks": [{
    "id":"task-1","topic_id":"topic-1","status":"needs_input",
    "session":{"effective_config":{"agent":"codex","model":"model-a","provider_id":"native-codex","permission_mode":"ask_for_approval"}},
    "timing":{"started_at":1730000000000,"finished_at":null,"elapsed_ms":10000,"running_ms":7000,"waiting_ms":3000,"waiting_since":1730000007000},
    "usage":{"input_tokens":80,"output_tokens":20,"cached_input_tokens":null,"total_tokens":100},
    "attention":{"request_id":"q1","kind":"question","title":"Which target?","since":1730000007000}
  }]
}
```

- **Device.** Every Topic belongs to one execution host. Local names come from the machine. For paired hosts the workspace view uses the local pairing name and connection state (`online`, `connecting`, `offline`, `unauthorized`). Device type is the OS reported by the execution host. If the workspace entry has `stale:true`, show the cached values as of its `snapshot_at` and freeze counters. Refreshing connectivity never changes Task status.
- **Agent.** Use `session.effective_config.agent/model` for the current or last opened native session. Core records the model reported by the CLI, or the explicitly configured model when the CLI omits it. A null effective config means no confirmed configuration is available. The Session agent/model can label the selection in that case. `next_config` describes the next turn.
- **Reasoning effort.** Read `task.session.effective_config.reasoning_effort` (optional string or null); the same field appears in `GET /v1/tasks/{id}/session/config` under `effective`. Example: `{"agent":"codex","model":"example-model","reasoning_effort":"xhigh"}` (other configuration fields omitted). Show a dash for null or absent. The `effective` value is a runtime report; choose a level with the writable `selected.reasoning_effort` field. Preserve the provider’s own level ID; levels have no common numeric unit. Codex supplies `reasoningEffort` on thread open/resume and `threadSettings.effort` on updates. A reported model reroute clears the previous level. Claude supplies `effort` when present in the main session’s `system/init`; CLI versions that omit it yield null. On ACP, the first select option in the `thought_level` category supplies its current value, including on a full config update. Numeric thinking budgets and model defaults never supply a label.
- **Timing.** Instant fields and `snapshot_at` are Unix epoch milliseconds. Durations are milliseconds. Before first start, timing fields are null. Task elapsed runs from first start to latest terminal transition (completed, failed, interrupted) or snapshot time. On resume it includes the intervening gap. While a follow-up runs, task timing retains the previous terminal transition as `last_response_at` and leaves `finished_at` null. Running and waiting measure wall time in the persisted execution state, including downtime until the next transition. Only outstanding blocking requests count as human wait. Topic elapsed spans first start to the last terminal transition when all tasks are terminal. Across overlapping intervals, any running Task makes that interval running; otherwise any blocked Task makes it waiting. Idle gaps contribute only to elapsed. `waiting_since` is the start of the current uninterrupted wait.
- **Usage.** Null means unreported, zero means reported zero. Each field sums known values only. Codex uses the cumulative watermark per native thread, so replayed events and resumed turns do not add the same tokens twice. Claude counts each reported message ID once, including subagents, and includes cache reads and writes in input. Antigravity reports cumulative turn usage. The final Claude or ACP usage replaces live counts. An interruption without a final reading preserves the last known counts. Context-window occupancy, costs and unreported subagent usage are excluded. Topic usage adds its Tasks' known totals. Model/account changes retain earlier reports.
- **Attention.** The earliest outstanding blocking request supplies its ID, normalized interaction kind, first question or approval summary, and creation time. The same request can appear on both the Task and Topic. Resolving it clears or advances the summary. With no such request the value is null, including failed Tasks. For remote Tasks check the host state independently.

### Model providers

Providers belong to the execution host. Settings manages them. For a picker, call `GET /v1/providers?agent=codex`. Omitting the filter returns all providers on the host. CLI equivalents are `cala provider list --agent codex` and `cala models codex --provider ID`. Use the returned IDs as opaque values for model discovery, Project defaults, creating Tasks, next-turn configuration or immediate handoff.

| kind | User setup | Further fields |
| --- | --- | --- |
| `subscription` | Use a CLI login. A built-in default is available for each Agent. Additional named profiles are available for providers with a subscription account pool. | Responses include `builtin`. A managed profile exposes `login` in `actions`. |
| `api` | Supply an API key. | `openai`, `anthropic`, `openrouter` and `deepseek` use fixed endpoints. Use `custom` for a compatible gateway. |

The kind identifies the access path. A default login can exist before sign-in, and a key can belong to a prepaid plan. Neither is proof of a billing entitlement.

```json
{"providers":[{"id":"native-codex","name":"Default login","kind":"subscription","builtin":true,"agents":["codex"],"actions":[]}]}
```

Subscription settings use `/v1/subscriptions/{source}/accounts` for ChatGPT (`chatgpt`), Claude (`claude`), Antigravity (`agy`), Pi (`pi`), OpenCode (`opencode`) and DSH (`dsh`). When multiple accounts are signed in, only the first signed-in account in priority order has `preferred:true`. Match each `connection_id` to the provider usage row.

The desktop settings and Setup dialogs use this sequence relative to the accounts endpoint.

1. POST `/new/login` starts native authorization in an isolated profile on the executor and returns a temporary `login_id`. A terminal flow can return `interactive_command`.
2. GET `/{login_id}/login` while the dialog is open. The client checks again on focus. Show `native.email` and `native.plan` when provided. Enable Save only when `native.ready` is true. A failed login permits retry.
3. On Save, POST `{"name":"Work","login_id":"…"}` to the accounts endpoint. Core checks the source and login again, then creates the account with the chosen alias at the end of the priority list. Drafts are excluded from account lists, model discovery and routing. The older `{name}` request still creates an unsigned profile.
4. On Cancel, DELETE `/{login_id}/login` to discard the temporary profile. Unsaved drafts expire after 15 minutes. A launched external terminal can remain open.

For saved accounts, PATCH `/{id}` with `{"name":"Work"}` to rename a non-default profile and its model connection without changing its ID, priority or credentials. DELETE `/{id}` removes a named account and its model connection and removes managed credentials. The isolated Antigravity home is removed as a unit. Built-ins and accounts still in use return 409. POST `/{id}/login` launches the native CLI on that host. DELETE the same login endpoint to stop a managed pending attempt without signing out. The browser does not report tab closure to Core. Core-managed login processes time out after five minutes.

For built-in providers that advertise native account setup, `POST /v1/providers/{id}/login` launches the adapter’s account tool in a terminal on the executor. `started` confirms launch only. If present, `interactive_command` tells the user what to type in that tool.

Create a named Codex profile with `POST /v1/providers {"kind":"subscription","agent":"codex","name":"Work"}`. On the executor, `POST /v1/providers/{id}/login` starts its native login flow. An action advertises a management operation, not a login, entitlement or balance check. Default login uses the CLI environment on the executor. Account administration and quota fallback use the Codex account-policy endpoints separately.

| Operation | Request |
| --- | --- |
| Save a custom API | `POST /v1/providers` with `{"kind":"api","source":"custom","protocol":"openai-responses","base_url":"https://gateway.example/v1","api_key":"<key>"}`. Omit `name` to use the hostname. |
| Reuse a custom gateway | `POST /v1/providers` with `{"kind":"api","source":"custom","protocol":"messages","reuse_key_from":"ID","name":"Gateway Claude"}`. Core copies the saved key locally and derives the URL from the original gateway. Independent rotations. Omit both `reuse_key_from` and `api_key` for private user input (include `base_url` for custom APIs). Sessions wait for the response. Local Bot gets HTTP 428, then resumes with `provider_id` without repeating the write. Sessions and Bot cannot set `project_id`. |
| Save OpenRouter | `POST /v1/providers` with `{"kind":"api","source":"openrouter","api_key":"<key>"}`. Optional `name` defaults to OpenRouter. |
| List providers | `GET /v1/providers` returns `{"providers":[{"id":"…","name":"Work OpenRouter","kind":"api","source":"openrouter","base_url":"https://openrouter.ai/api/v1","agents":["codex","claude","pi","dsh"],"actions":["rename","rotate_key","delete"]}]}` |
| List models | `GET /v1/agents/codex/models?provider_id=ID` or substitute `claude`, `pi` or `dsh`. Returns selectable models with `id`, `name`, `reasoning_efforts` and optional `verified`. Upstream API failures return 502 when no usable catalog is cached. |
| Set Project default | `PATCH /v1/projects/PROJECT` with `{"default_agent":"codex","default_provider_id":"ID","default_model":"openrouter/auto"}` |
| Start Topic with defaults | `POST /v1/topics/start` with `{"project_id":"PROJECT","title":"Review the parser"}` |
| Override in a Session | `PUT /v1/tasks/TASK/session/config` with `{"agent":"claude","provider_id":"ID","model":"openrouter/auto","permission_mode":"ask_for_approval"}` |
| Rename or rotate key | `PATCH /v1/providers/ID` with `name` or `api_key`. Running turns retain their credentials; a new turn reloads a rotated key. |
| Delete | `DELETE /v1/providers/ID`. Returns 409 while selected by a Project, Session, pending configuration or worker template. |

**Custom gateways.** In Setup or Settings, select Add API → Other. Use an HTTP(S) base URL without credentials, query or fragment. Choose a protocol supported by the gateway and Agent.

| Protocol | Agents | Request path | Model list |
| --- | --- | --- | --- |
| `openai-responses` | Codex, Pi, DSH | `/responses` | `/models` |
| `messages` | Claude Code, Pi, DSH | `/v1/messages` | `/v1/models` |
| `openai-completions` | Pi, DSH | `/chat/completions` | `/models` |

For Messages, Cala removes a trailing `/v1` from the base URL. For both OpenAI protocols, include the version path in the base URL if the gateway requires one. Saving checks the URL locally. If discovery is unavailable, enter the model ID in the model picker. Changing `base_url` via PATCH requires a new `api_key` in the same request. The protocol stays fixed.

**OpenRouter setup.** From a terminal run `cala provider add openrouter`, paste the key into the hidden prompt, and press Enter. A custom name is optional. Use `cala --host HOST provider add openrouter` to save on a paired executor. In scripts the same command accepts one raw key line from stdin. The Core verifies new and replacement keys with [OpenRouter’s current key endpoint](https://openrouter.ai/docs/api/api-reference/api-keys/get-current-api-key) before writing. This makes no model request. A rejected or management key returns 422, rate limiting returns 429, timeout returns 504, and an unavailable or malformed upstream returns 502. A failed check leaves the previous connection and key intact. Success confirms the credential at that moment; model entitlement and available credit are separate. Renaming an existing connection works offline.

For scripts that explicitly request both operations, `--project PROJECT_ID` (optional `project_id` on create) also assigns the new connection as that Project’s default. This preserves its Agent and clears its previous model selection. An incompatible Agent returns 409 and nothing is saved.

**Agent compatibility.** OpenRouter uses Responses for Codex, Messages for Claude Code and Chat Completions for Pi and DeepSeek Harness (DSH). Codex also supports OpenAI, and Claude Code supports Anthropic. Pi and DSH support both, plus DeepSeek via `cala provider add deepseek`. OpenCode and Antigravity use their own CLI settings.

If no model is selected, OpenRouter receives `openrouter/auto`. For other API connections, Pi and DSH use the first compatible model returned by the provider. An explicit model ID skips discovery at launch.

**API model discovery.** For OpenRouter, Core requests the [account catalog](https://openrouter.ai/openapi.json) at `/models/user` with `client=codex` or `client=claude_code`. Pi and DSH omit the client filter. All API connections, including custom gateways, use the configured credentials. Core checks declared endpoint support, text input and output, and tool calling. Model vendors can differ from the Agent vendor. When a gateway supplies only IDs, Core removes recognizable non-agent families and keeps unknown aliases selectable. Custom connections also accept a manually entered ID. Discovery sends no generation requests.

After a successful turn, Core remembers the model ID for that Agent and connection. Previously successful models that remain in the catalog appear first with `verified: true`. This records past use and cannot guarantee future availability or every tool call. Rotating a key or replacing a gateway clears that history. An empty API result replaces the previous list. Upstream 401 and 403 responses invalidate the list and surface as 502 to the client.

**Defaults.** GET, PUT and DELETE `/v1/agents/{agent}/defaults` read, replace or clear the execution host's default connection, model and reasoning effort. PUT accepts `{"provider_id":"native-codex","model":"gpt-example"}`; GET returns `{agent,selection}`. New tasks resolve explicit selections, then matching pinned project settings, then the device's agent default, then native settings. A task stores the resolved selection when it is created. Explicit null for a model chooses the agent default model.

When switching agents without an explicit connection, a compatible connection follows the task. An incompatible connection selects the target agent’s defaults. The session configuration response includes `account_fallback` for the selected pairing.

**Credentials.** Keys are write-only, saved in the executor's Cala data directory (`model-keys/`, files mode 0600 on Unix). Snapshot, API, receipts and Session history carry metadata or IDs. With a paired host use the existing `/v1/hosts/HOST/…` routes. CLI shortcuts are `cala provider list`, `cala provider add -`, `cala provider update ID -` and `cala provider remove ID`. The dash reads JSON from stdin.

OpenRouter's integration details are documented in the [Codex guide](https://openrouter.ai/blog/tutorials/codex-cli-openrouter/) and [Claude Code guide](https://openrouter.ai/docs/guides/coding-agents/claude-code-integration).

#### Provider usage

For a Settings usage view or the `cala provider usage` command, request `GET /v1/providers/usage` on demand. Use `cala --host HOST provider usage` or `GET /v1/hosts/{host_id}/providers/usage` for a paired executor. Only personal Mesh clients can read this remote endpoint. Guest and bot routes exclude it. Settings requests use `?settings=true` to limit the read to ChatGPT and Claude accounts and API providers. Use `source=chatgpt`, `source=claude`, or `source=api` for independent cards. Native quota readers use their provider ID (e.g. `?source=native-agy`) without the settings filter. Add `&refresh=true` to refresh immediately. The result has `host_id` and a `providers` array with the same IDs, names and kinds as the picker. The executor caches each provider in memory for 5 minutes after a refresh completes. Concurrent requests share a refresh. Changes to the provider list or its displayed metadata trigger an earlier refresh. External sign-in changes and new usage can take up to one cache interval to appear on the next read. Opening the picker alone does not refresh quotas. Query each executor whose providers you want to display. Two hosts using the same subscription share its provider-side quota.

- Subscription rows add `quota`. Each reported window has a label, a utilization percentage when provided, and an optional reset time (Unix milliseconds). Keep windows separate. A missing percentage is unknown.
  `quota.status` is `available` for a live read, `unavailable` when there is no usable measurement, and `unsupported` when the adapter has no quota reader. `observed_at_ms` dates the reading. Windows carry `id`, `label`, `used_percent`, `remaining_percent`, `window_minutes`, `resets_at_ms` and the optional provider-reported `status`.
- API rows add `usage`. Token counts and USD amounts cover Cala activity recorded on that executor. No API balance lookup is made. Each field sums reported values. An idle account returns zero. An active account without a reading returns null for that field.

| Subscription | Coverage |
|---|---|
| Codex | Live App Server query using each default or named ChatGPT login. |
| Claude Code | Core runs `claude -p /usage --output-format json --verbose` under each signed-in profile. Missing readings return `unavailable`. No session is required. |
| Antigravity (`native-agy`) | Reads quota windows via `agy usage --json` and an optional account email via `agy login --status` on the executor. Each enabled, measured pool window reports its used percentage and reset time when known. An unavailable CLI, failed query, or empty reading returns `unavailable`. Uses the shared 10-minute cache. |
| OpenCode Go | Live Go usage for an identifiable v1 file-based Go credential. A conflicting credential override makes the reading unavailable. The v2 credential store is unsupported. |

Example fields from two rows:

```json
[
  {"kind":"subscription","quota":{"status":"available","observed_at_ms":1796000000000,"windows":[{"id":"codex/primary","label":"Codex · primary","used_percent":23,"remaining_percent":77,"window_minutes":300,"resets_at_ms":1796003600000,"status":null}]}},
  {"kind":"api","usage":{"input_tokens":10000,"cached_input_tokens":2000,"output_tokens":3000,"total_tokens":13000,"cost_usd":0.024,"cost_source":"estimated"}}
]
```

`cost_source` is `reported`, `estimated`, `mixed` or null. Each turn uses its execution-time provider and model. Duplicate [OpenRouter charges](https://openrouter.ai/docs/guides/overview/models) count once per message ID. If there is no reported charge, Core checks the connection’s model catalog, the [Claude cumulative estimate](https://code.claude.com/docs/en/agent-sdk/cost-tracking#track-costs-in-streaming-input-mode) delta, then the public API price for a matching native or direct connection. Unpriced turns contribute no amount. An active period with no priced turns returns null.

Each executor checks the public [OpenAI](https://developers.openai.com/api/docs/pricing.md), [Anthropic](https://platform.claude.com/docs/en/about-claude/pricing.md) and [Gemini](https://aistudio.google.com/docs/pricing.md) price documents every 24 hours. Core sends no account or usage data with these requests. A failed check retains local prices and retries in an hour. Configured API connections refresh their own prices during model discovery.

At settlement Core selects the price effective at **turn start** once and saves the resulting USD amount in the daily total. Reports sum those saved amounts. New prices never revalue settled usage. The first upgrade imports the old Codex rates and each connection’s last cached price. No earlier price changes can be reconstructed from that cache. Newly observed rates apply from retrieval onward. A future effective date parsed from a Gemini price row applies at midnight UTC on that date. Reopening the database, refreshing the catalog and deleting a connection preserve previous versions.

Estimates are in USD and can differ from invoices. Text input, cached reads and output use the applicable model rates. Claude cache creation uses the reported 5-minute and 1-hour split, defaulting to 5 minutes when only a total is available. Core uses the reported service tier when supported and otherwise assumes standard pricing. For context thresholds it uses individual Codex requests when their counters match the turn total, otherwise the turn counters. Subscription fees, separate storage time, paid tools, multimedia rates and discounts are outside the estimate.

For an open Task, `GET /v1/tasks/{id}` returns `session.context_usage`, for example `{"used_tokens":32000,"limit_tokens":200000,"remaining_percent":89}`. Null means the current native conversation has no usable sample. Render the integer `remaining_percent` supplied by Core (0–100), or null when capacity is unknown. The example uses Codex. Claude and ACP report 84% for the same counts. See [Agent context measurements](agents.md#native-session-context) for the per-Agent semantics.

#### Context breakdown

`GET /v1/tasks/{id}/session/context` returns the current `used_tokens`, `limit_tokens` and `remaining_percent` alongside estimated `parts: [{kind, tokens}]`. Fetch on opening the meter. Part shares divide by raw used tokens. The meter retains the Agent’s window percentage, including Codex’s 12k baseline. A missing measurement, unsupported Agent or unavailable history returns JSON `null`. The same read is available through `/v1/hosts/{host_id}/tasks/{id}/session/context`.

For Codex, Core reads the account’s local rollout through the matching usage record, replacing prior items at compaction. It counts visible text with o200k_base. Kinds are `system`, `developer`, `memory`, `instructions` (project), `tools` (definitions), `messages`, `calls`, `results`, `skills` and `other`. The Skills subtotal includes `catalog_tokens` across `catalogs` listing blocks (including updates) and explicitly injected `skills: [{name, tokens}]`. The `catalog_entries: [{name, occurrences, tokens}]` detail partitions the listed portion of `catalog_tokens` by exact name. Each occurrence counts one catalog line, including repeats and alternate installation paths. Shared headers, roots and unrecognized lines account for the remaining catalog tokens. Add the matching explicit body tokens to a name’s listing tokens to get its total. Reading a file through a shell counts as tool output. Claude uses the live Agent’s `get_context_usage` categories excluding free space and the reserved compaction buffer. Unattributed tokens remain in `other`. Estimates above the measured total scale down proportionally. The response omits prompt and tool content.

#### Manual context compaction

`GET /v1/agents` advertises `capabilities.manual_compact`. This catalog flag denotes adapter support. Use the Task endpoint below for the installed Agent and current conversation. Codex calls native app-server `thread/compact/start`. Claude uses the standalone SDK command only when `initialize.commands` includes `compact` and requires a root `compact_boundary` before reporting success. ACP (including agy) uses the current session’s `available_commands_update` list. When it advertises `compact`, Core invokes it via ACP’s slash-command transport and waits for `end_turn`. A missing or withdrawn command yields `unsupported`.

Read `GET /v1/tasks/{id}/session/compact` when opening the context usage control or reconnecting. It returns availability and the latest durable operation for this Task:

```json
{"supported":true,"can_compact":true,"reason":null,"operation":{"id":"be0c95ff-f094-4ac8-9774-b735a4548922","status":"succeeded","error":null}}
```

An idle native session can compact. Core can also restore a released session that negotiated resume during this run. After Core restarts, start a normal turn before requesting manual compaction. Before the first request, `operation` is null. When unavailable, `reason` is one of `unsupported`, `compacting`, `waiting_for_user`, `running`, `no_session`, `session_offline` or `switch_pending`. Active work and unanswered requests keep their state.

Send `POST /v1/tasks/{id}/session/compact` with an empty body and a UUID in the `Idempotency-Key` header. The accepted response is the operation:

```json
{"id":"be0c95ff-f094-4ac8-9774-b735a4548922","status":"running","error":null}
```

Reuse the key on transport retries. The mutation receipt replays the accepted result. A simultaneous retry can receive HTTP 202 with the receipt still pending. Read the GET endpoint for the current result (`running`, `succeeded`, `cancelled`, or `failed` with an error string). A distinct request while unavailable returns HTTP 409 with the reason; a full control queue returns `session_busy`. A client disconnect leaves compaction running. If Core restarts before native completion is confirmed, the operation becomes failed. After success, the old context sample is cleared until the Agent reports a fresh measurement.

Use `POST /v1/tasks/{id}/interrupt?compact_id={operation_id}` to stop a specific manual compaction. A stale ID returns 409 and cannot interrupt a later turn. The `stopping` acknowledgement is provisional. Read the operation for its final result. An interrupted compaction leaves the task status unchanged.

Paired devices use the same GET/POST under `/v1/hosts/{host_id}/tasks/{id}/session/compact`. CLI equivalents are `cala task compact <id>` and `cala task compact-status <id>`.



### Workspace Monitor telemetry

`GET /v1/spaces/{id}/monitor?from_ms=START&to_ms=END[&project_id=PROJECT][&calendar_zone=IANA_ZONE]` returns one execution host’s contribution. Use the existing paired route `/v1/hosts/{host_id}/spaces/{id}/monitor` with the same query for another host.

```json
{"host_id":"mini","from_ms":1796054400000,"to_ms":1796140800000,"total_tokens":8200,"output_tokens_per_second":40.0,"model_api_usage":{"output_tokens":200,"duration_ms":5000},"rate_measured_turns":1,"turns":3}
```

- **Dates** use the execution host’s IANA time zone at first initialization or upgrade. That zone stays fixed in `pairing_host.usage_zone`. The client sends local midnight boundaries and `calendar_zone` so each host can match its stored civil dates. Core echoes the client’s boundaries. Without a zone, the half-open interval selects stored day starts. Intraday filtering and retroactive time-zone changes are unavailable at daily granularity.
- **Total tokens** sums settled usage and reported usage from active turns in the selected Space and optional Project. Codex cumulative thread counters contribute differences. Claude and ACP contribute distinct native totals. A day without turns returns zero. A day with turns but no usable counts returns null. Active turns with readings count once in the report.
- **Output rate**: `session.output_rate` on Task detail and `output_rate` on Monitor contain `{basis,output_tokens,duration_ms}`. The scalar `output_tokens_per_second` is their quotient in seconds. Null means the counters or matching interval are unavailable. Zero output over a measured interval is zero. Successful Task turns only, never a manual compact, failed/interrupted turn or context-size delta.
- **Timing bases.** Claude uses native `model_api` (SDK API time). Codex and agy use `observed_active_turn`: Core measures prompt dispatch through completion, including first-token latency, subtracting the union of observed tool execution and blocking user-request intervals. Codex differences the turn's thread output watermark against its initial pre-call baseline; agy uses the ACP prompt result's reported output. OpenCode reads the current session's final tool-free assistant step in its local database: `native_response` uses first-token to stream-end when both stamps exist, otherwise `native_model_step` uses step creation to completion. Native OpenCode step counts include output and reasoning. If native history is unavailable, OpenCode uses ACP final-message output. A tool-free turn uses the observed turn interval; after tools it uses only the interval following the last observed tool batch (`observed_final_step`).
- **Scope and aggregation.** Session resets on next turn. New adapter samples persist with the completion event; older Claude results remain readable. Monitor returns `output_rate_groups` keyed by basis, each containing summed tokens, duration and measured turn count. Its headline selects the group with the most measured turns and shows that group's weighted rate. Combine hosts only within each basis before selecting a headline. `rate_measured_turns` counts turns across groups; `turns` includes unmeasured turns. `model_api_usage` contains only native API-time samples.
- **Multi-device** totals use the same bounds and one response per distinct host ID. Sum the reported counts. Device availability is reported separately. An idle host contributes no measurement for another host’s active turns. Display a dash for an unknown count or rate.


### Token activity calendar

`GET /v1/spaces/{id}/token-activity?boundaries_ms=MS0,MS1,...[&project_id=PROJECT][&calendar_zone=IANA_ZONE]` returns one execution host's daily usage. The paired route is `/v1/hosts/{host_id}/spaces/{id}/token-activity` with the same query.

Send 2–367 strictly increasing Unix-millisecond boundaries (inclusive start, exclusive end). The viewer constructs each local midnight independently, including the midnight after the last day, so a leap year and 23/25-hour DST days work without a fixed-duration assumption. With `calendar_zone`, each host maps the viewer’s dates to its own fixed time zone before it reads the daily totals. If omitted, the interval selects stored day starts by absolute timestamp. Invalid boundaries return HTTP 400.

```json
{"host_id":"mini","days":[{"from_ms":1796054400000,"to_ms":1796140800000,"total_tokens":8200,"turns":3,"cache_input_tokens":7400,"cached_input_tokens":5600,"cost_usd":0.0179}]}
```

For each day, `cache_input_tokens` includes only input with a corresponding cache-read count. Divide the sum of `cached_input_tokens` by the sum of `cache_input_tokens` across devices and days. A zero denominator has no hit rate. `cost_usd` follows [provider usage](#provider-usage), including receipt deduplication and cumulative Claude estimates. Empty days cost zero. Active days with no priced turns return null.

SQLite schema v15 backfills `token_usage_history` once. A turn’s terminal event, session checkpoint and daily increment commit in the same transaction. The day is determined by the turn’s start even if it finishes after midnight. Rows group by project, day, agent, model, account and rate basis. A checkpoint per session prevents replay from adding the same totals twice. Monitor, activity and provider reports combine these aggregates with active turns in one read transaction. Archiving a Topic keeps its historical usage.

Core owns executor selection, deduplication by `host_id`, parallel native reads, and domain aggregation through `api/federation.rs`. The desktop and mobile bridges each make one workspace request. Failed or unsupported hosts are listed with an error and excluded from the sums. The daily detail shows each executor's contribution. Projects retain their host-qualified identity: selecting one Project queries its owner; same-name Projects on separate hosts are not implicitly merged. Removing a paired host removes it from future aggregate reads; this page is not a cross-host archival ledger. Paired mobile clients read the same multi-device aggregate through their connected Core; the client does not enumerate peers itself.

The dashboard shows total tokens, turns, cache hit rate and estimated USD cost. The calendar and trend share daily token counts. Selecting a day uses the current report. The dashboard requests `group_by=none` and derives Agent and model distributions from `devices[].report.days[].breakdown`. Switching distributions requires no network request.

### Unified workspace reads

- `GET /v1/workspace/spaces/{id}/snapshot`: merged host-qualified projects, active (unarchived) topics, their tasks and requests, plus device availability. Cached snapshots remain explicitly stale. The separate archive uses `/v1/spaces/{id}/archive` on the executor.
- `GET /v1/workspace/spaces/{id}/monitor?from_ms=...&to_ms=...`: combined tokens and weighted output rate within a compatible measurement basis.
- `GET /v1/workspace/spaces/{id}/token-activity?boundaries_ms=...&group_by=none|agent|model`: combined daily `days`, per-group `groups: [{id,label,days}]`, and per-executor `devices`. Grouping does not change total calendar usage.
- `GET /v1/workspace/connections`: connection catalog with native IDs, host-qualified selection keys and device availability.

A workspace client can use `?cards=true` to fetch compact headings. A task on an online host with a prompt over 512 bytes can include `prompt_heading` (up to 64 characters of its first line) in place of `prompt`. Queued tasks and stale hosts keep the original. A topic sets `prompt_from_entry:true` only when the missing text is identical to the entry task’s prompt. Fetch `GET /v1/tasks/{entry_task_id}` from that topic’s host when an action needs the full prompt. A task heading must never be submitted as the original prompt.

For polling, keep the last full snapshot and pass its optional opaque cursor back to the same host, space and projection. Discard the cursor after a local mutation or if the client no longer has the matching base. A full response replaces the previous snapshot and both cursors.

- An idle board can supply `revision`. Pass `?revision=...` to accept `{"unchanged":true}`. Direct owner reads support multiple idle hosts when all are available. Scoped and relayed reads must recheck permissions.
- Only complete card snapshots with `cards=true` negotiate gzip from 16 KiB. Other compressed routes retain the 128 KiB threshold.
- A local board with up to 128 running or waiting topics can supply `progress_key`. Pass `?progress_key=...` to accept `{"progress":{"snapshot_at":...,"tasks":{...},"topics":{...}}}`. Both maps use IDs as keys. Replace only the specified timing, usage and task `preview` fields (`{kind, action?, text, at?, event_id?}`). Within a race, compare `preview.event_id` to find the latest visible activity. Usage updates do not advance it. A change beyond agent frames, a different active set, or an invalid cursor triggers a full response.
- Cursors are optional. A host with externally updated card data may need a fresh projection. Clients must also accept a normal snapshot on every poll.
- Clients advertising gzip can receive compressed responses on local and workspace snapshot, event and token calendar reads at or above 128 KiB. The decompressed JSON has the same schema.

Monitor and activity accept optional `project_id` and `host_id`; a project without an executor selects the local host. Host and paired-device credentials read the same multi-device scope through these GET-only endpoints, including an explicitly selected remote project. Existing remote proxy and device-management permissions remain unchanged. Core forwards only to native endpoints, so federation never recursively counts another host's peers.

Core records the execution’s agent and model at settlement using `turn.started`, `session.ready` and reroute events. Cumulative counters contribute only their differences. Older rows without attribution appear under `Unknown`.

### Card extensions

The [extension protocol](design/proposals/card-extensions/protocol.md) covers local programs, input fields and examples. Each Core defines the default visibility, placement and order across its projects. An explicit project catalog replaces those defaults until reset. Multi-session progress, task operations and approvals remain available when all extensions are disabled.

| Endpoint | Behavior |
| --- | --- |
| `POST /v1/card-extensions/inspect` | Host only. Send `{kind,value}` with `github` and a public repo, or `zip` / `directory` and an absolute path on the host. Returns public manifest fields, preview examples and a temporary ticket. No program is run. |
| `POST /v1/card-extensions/install` | Host only. Send `{ticket}` within 15 minutes to install the inspected package or link a development folder. Returns the new entry disabled. An existing ID is never replaced. |
| `GET /v1/card-extensions/defaults` | Read the Core defaults, initially all six built-ins enabled and programs disabled. |
| `PUT /v1/card-extensions/defaults` | Save the same full array as the project PUT. Changes apply to all inheriting projects, including new ones. |
| `GET /v1/projects/{id}/card-extensions?include_defaults=true` | Return `{defaults,custom}`. A null `custom` means the project follows the Core defaults. |
| `DELETE /v1/projects/{id}/card-extensions` | Remove the override and follow the Core defaults. Only the host can reset when doing so changes a locked program's enabled state. |
| `GET /v1/projects/{id}/card-extensions` | Effective ordered catalog of built-ins and locally installed programs. Programs default to disabled. Topic manifests can declare a default `zone` (returned as `default_zone`). A locked entry can be reordered but its enabled state must be changed on the host. |
| `PUT /v1/projects/{id}/card-extensions` | Override the full catalog order and toggles with an array of `{id, enabled, zone?}`. Set `zone` to `below_title` or `footer`. Omit it to use the default. Source providers follow the placement of `sources`. No executable commands are accepted. Only one enabled source provider per origin. |
| `GET /v1/topics/{id}/card-extensions` | Return `{items}` for sources and program results from the latest board read. The client combines these with native metadata from the snapshot. |
| `GET /v1/workspace/topics/{id}/card-extensions?host_id=…` | Read the same items through the connected Core. |
| `POST /v1/topics/{id}/card-extensions/refresh` | Send `{extension}` with the program ID to retry its project cache on the next board read, subject to rate limits. |

The built-in `sources` entry resolves linked GitHub.com pull requests and issues in the background on board reads. Results share the original link and item ID. The executor uses `GH_TOKEN`, `GITHUB_TOKEN` or a signed-in GitHub CLI for checks and reviews, falling back to basic public status without credentials. Successful results are cached for five minutes. An enabled source program for `https://github.com` takes precedence over built-in queries. Disabling `sources` suspends all source lookups.

Snapshots expose ordered enabled IDs in `projects[].card_extensions`, a map of placement overrides and manifest defaults in `projects[].card_extension_zones`, and optional `topics[].card_extensions` with `{items,total,alerts,by_extension,revision}`. Each `by_extension[id]` supplies `{total,alerts}` for that extension across all pages, so clients count hidden results separately in each zone. The opaque revision covers the full result, including hidden items. Counts include only sources and external items. Candidates include the first three items per extension. Details and original evidence are read separately.

### Topic sources

Board/workspace snapshots include `topics[].source_summary`: `primary`, `target_count`, `evidence_count`, and up to three `platforms`. This projection contains metadata only, never full evidence bodies. Topics without sources have `primary:null` and no source row in the UI.

- `GET /v1/topics/{id}/sources?offset=0&target=...`: native source groups; optional opaque `target` loads that group's original evidence. Returns `items`, `next_offset`, `target_count`, `evidence_count`; 20 items per page.
- `GET /v1/workspace/topics/{id}/sources?host_id=...&offset=0&target=...`: same read through the connected Core. Paired mobile credentials can read remote evidence without generic proxy/write privileges.
- `POST /v1/topics/{id}/sources` with `{url,label?}`: add an HTTP(S) association. Repeating an existing target is a no-op.
- `DELETE /v1/topics/{id}/sources/{source_id}`: remove only a manually added association belonging to this Topic. Never edits/deletes the external item.

An item has `id` (opaque group key), `item_id`, `platform`, `label`, `open_url`, `fallback_url`, `evidence_count`, and nullable `manual_id`. The list adds `excerpt`. `added_at` is ingestion time, not the original publication date. Unknown original author/time are omitted in the UI.

Radar provenance is projected from findings and evidence; disabling a Radar source preserves existing provenance. GitHub comment anchors remain intact for individual evidence but group under one Issue/PR. Direct Feishu/Slack Topic creation can supply `source:{platform,account,target,external_id,url?,excerpt}` to the existing Topic create/start endpoints; the Topic and provenance are committed atomically. Connectors retain the actual message ID/timestamp through draft and device selection. Slack resolves its permalink when available; Feishu retains the quote and an explicit Open chat fallback. A copied exact Feishu message URL can be added manually. This does not invent a message permalink from a message ID.

Schema v4 adds `topic_links` for manual/direct-chat provenance and shared source projection views; existing Topics and Radar evidence remain intact. The desktop's existing scoped remote mutation path handles manual links. Paired mobile uses the same read endpoint; its existing remote mutation restriction is unchanged.


### Agent installation and shared ChatGPT source

Settings → Agents & models uses one execution host for the whole page. These routes also work under `/v1/hosts/{host_id}/...`; remote mutations use the existing Idempotency-Key receipt mechanism.

| Operation | Route |
|---|---|
| List CLI availability for race defaults without running version checks | `GET /v1/agents/installations?executables_only=true` returns `{agents: [{id, installed}]}` |
| Detect executables and installation jobs | `GET /v1/agents/installations` |
| Start official installation | `POST /v1/agents/{agent}/install` with `{}` |
| Check the installed and published versions of each component | `GET /v1/agents/{agent}/versions` returns `components:[{name,current,latest,available}]` |
| Update the detected installation | `POST /v1/agents/{agent}/update` with `{}` |
| Read installation log | `GET /v1/agents/{agent}/install/log` |
| Set session launch options | `PUT /v1/agents/{agent}/launch` with `{"arguments":"--verbose","environment":{"LOG_LEVEL":"info"},"permission_mode":"ask_for_approval"}` |
| Override executable path; empty resets detection | `PUT /v1/agents/{agent}/executable` with `{"path":"/absolute/path"}` |
| Read/write shared subscription default policy | `GET/PUT /v1/providers/chatgpt/policy`; PUT body `{"auto_switch":true}` |
| Order shared subscription accounts | `PUT /v1/providers/chatgpt/accounts/order` with the complete ordered `ids` array |

Multi-component agents return a `components` map keyed by stable component IDs. Each entry can supply a display `name` and a `guide_url`. Version results reference the same IDs in `id`. The component whose ID matches the agent appears first. Pi exposes `components.pi` and `components["openma-pi-acp"]` with individual installation status, version and commands. Pass `{"component":"pi"}` or `{"component":"openma-pi-acp"}` to install or update just that package. An empty body object targets all missing packages for install or both packages for update. Version checks include installed components only and report lookup errors independently.

Setup renders installed agents in detection order. Each row declares supported direct connections in `api_sources` and whether native quota lookup is implemented in `native_quota`. A native quota reader does not guarantee an authenticated account or available meters.

Detection includes a `defaults` map keyed by agent, read in one query. Missing keys use the built-in defaults. Clients on the same executor share in-memory display data for installations (60 seconds), published versions (30 minutes) and subscription login checks (30 seconds). These three GETs accept `?refresh=true` to force a new check. Active jobs, pending logins and actual task execution use live state. [Cache audit](agent-settings-cache.md).

Launch preferences are per execution host and Agent. Installation responses and successful writes include arguments, environment **names** and the selected and supported permission modes. A PUT replaces all options. Use `null` to retain a variable’s saved value, an empty string to set it to empty, or omit its name to delete it. Put secrets in environment values. Arguments are visible and split using shell quoting without shell execution. Arguments and variables apply to the next session process. Existing task permissions stay unchanged. New tasks use explicit permissions first, then the host default from `GET /v1/agents`.

Detection returns `agents:[{id,installed,path,version,error,installable,install_command,update_command,guide_url,api_sources,native_quota,operation,launch}]`. Operation is null or has `status:running|complete|failed`, optional `stage:installing|updating`, and optional error. Detection failure differs from a missing executable. Installation jobs belong to the Host, survive closing the page, and stream process output to a host-local log. Duplicate starts while running return the existing operation. Host restart does not resume unfinished npm commands; detect again and retry. The host runs the reported official install command with the installer’s default destination. Existing private installations remain discoverable. DSH and platforms without automated installation expose the official guide. Native CLI detection does not establish sign-in or entitlement.

`chatgpt-pool` and individual ChatGPT accounts work only with Codex. `claude-pool` and individual Claude accounts work only with Claude Code. Both use the CLI on the execution host.

Schema v7 migrates `codex_accounts` to `subscription_accounts(id,name,priority,source)`, preserving IDs and foreign keys. Source is `chatgpt` or `claude`. New pooled tasks snapshot the source policy; active account and provider ID are separate. Source changes snapshot the new policy. Explicit account pins disable automatic switching. `POST /v1/tasks/{id}/account` accepts `{account:null,auto_switch}` for pooled tasks; pinning uses Session configuration.

| Operation | Route |
|---|---|
| Read CLI login status | `GET /v1/subscriptions/{source}/accounts` |
| Start adding an account | `POST /v1/subscriptions/{source}/accounts/new/login` |
| Check or discard a login draft | `GET` or `DELETE /v1/subscriptions/{source}/accounts/{login_id}/login` |
| Save authorized account | `POST /v1/subscriptions/{source}/accounts` with `{name,login_id}` |
| Official CLI login | `POST /v1/subscriptions/{source}/accounts/{id}/login` |
| Reorder source accounts | `PUT /v1/subscriptions/{source}/accounts/order` with complete `{ids}` |
| Read/write source policy | `GET/PUT /v1/subscriptions/{source}/policy` with `{auto_switch, api_fallbacks?: string[]}` |

These routes support remote Host forwarding. Account rows contain `id`, `connection_id`, `is_default`, `name`, `native` and `login`.

Managed native Codex profiles use `CODEX_HOME=<data>/codex-accounts/{id}` and CLI file credentials. The default account retains its existing credential store. Claude profiles use `CLAUDE_CONFIG_DIR=<data>/claude-accounts/{id}` with `claude auth login/status`; credentials and renewal stay with Claude Code, including Keychain handling. Default Claude uses the existing CLI directory. See [official multi-account authentication](https://code.claude.com/docs/en/authentication#log-in-with-multiple-accounts). Cala does not extract Claude tokens. Missing native login never silently falls back to API billing.

For a subscription pool, `GET /v1/agents/{agent}/models?provider_id={pool}` merges signed-in catalogs by model ID in account priority order. Each model includes the union of `reasoning_efforts` and `accounts: [{id, reasoning_efforts}]`. Only accounts advertising the requested model and explicit effort qualify. A namespaced API entry may return a `match_id` for comparing with the subscription model. The original `id` is used in API requests.

After an explicit quota rejection, a pooled Task with automatic switching enabled tries the other compatible accounts in order, then the first matching API in the source's current `api_fallbacks`. This list defaults to empty. Omit it on PUT to retain the list, or send an empty array to clear it. Every listed connection must support the source's Agent. A switch starts a new session with bounded Cala history in the same worktree and preserves the requested reasoning effort. A switch to an API records that concrete connection and its model ID. Direct API sessions do not rotate. If no route qualifies, an advertised reset time allows persistent quota waiting, otherwise the Task is interrupted. Authentication and general execution errors do not trigger rotation.

`GET /v1/provider-presets` lists direct API connections. API billing is separate from CLI subscriptions.

## Device appearance metadata

`GET /v1/device/info` returns `{platform, kind, model}` for the execution host. `platform` is the Core OS, `kind` is `laptop | mini | desktop | server | generic`, and `model` is a hardware name or null. Board snapshots carry the same hardware category in `device.kind` on the board and its Topics. It can be absent or null while detection is pending or on older hosts. `device.device_type` continues to identify the OS. The authenticated proxy `/v1/hosts/{host_id}/device/info` exposes the same metadata for a paired Core. The shared desktop/Web operation is `deviceInfo`.

Core detects once per process: macOS uses the hardware model name, Linux uses DMI product/chassis data, and Windows uses CIM model/chassis data. The response excludes serial numbers and hardware identifiers. OS alone never implies a chassis: unknown or unsupported hardware uses `generic`; older Core versions without this route also receive the generic frontend illustration. Windows/Linux detection is covered by classification tests; actual platform probing was verified on macOS only.
