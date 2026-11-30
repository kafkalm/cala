# HTTP API v1

All routes require `Authorization: Bearer <token>`. Request bodies are limited to 128 KiB. Successful calls return 200. Creation/run returns immediately; execution progresses through persisted events. Agent communication uses provider-specific bidirectional JSON-lines over stdio; client transport remains authenticated HTTP plus cursor polling.

| Method | Route | Body / response |
| --- | --- | --- |
| GET | `/health` | Host liveness |
| GET | `/v1/providers` | Adapter IDs, default autonomy and capabilities; not installed/authenticated status |
| GET | `/v1/snapshot` | `projects`, `topics`, `tasks`, pending `requests` |
| POST | `/v1/projects` | `{name, workdir?, space_id?, default_provider?, default_model?, default_worktree?}` |
| PATCH | `/v1/projects/{id}` | Update `default_provider`, `default_model` or `default_worktree`. All appear in Project snapshots. |
| POST | `/v1/topics` | `{project_id, title, prompt?, worktree?, orchestrate?}`. Save a draft. |
| POST | `/v1/topics/start` | Default create-and-start operation. Same fields as topic creation plus optional provider/model/autonomy. Returns `{topic, task}`. |
| POST | `/v1/topics/{id}/run` | `{}` or `{provider?, model?, autonomy?}`. Starts the entry Task and returns it. |
| GET | `/v1/providers/{provider}/models` | Discover selectable models on this execution host. |
| POST | `/v1/tasks` | `{topic_id, title, prompt, provider?, model?, autonomy?, worktree?, orchestrate?}`; provider defaults to the Project default; Codex: `read-only` or `workspace-write`; others: `supervised` |
| GET | `/v1/tasks/{id}` | Task and Session; `session.active_turn_id` is null when idle/starting |
| POST | `/v1/tasks/{id}/run` | Start queued task; retry failed/interrupted task only if no provider ID exists |
| POST | `/v1/tasks/{id}/reply` | `{prompt}`; start next turn when idle, steer current turn when active |
| POST | `/v1/tasks/{id}/steer` | `{prompt, expected_turn_id}`; never silently starts a new turn |
| POST | `/v1/tasks/{id}/interrupt` | Interrupt the active turn. Observe the interrupted status through events or the Task endpoint. |
| POST | `/v1/tasks/{id}/resume` | Continue an interrupted Task in its original Session. Other states return 409. |
| POST | `/v1/tasks/{id}/stop` | Request interruption of the active turn; completion follows via events |
| GET | `/v1/tasks/{id}/requests` | `{requests}`; pending approvals and user questions |
| POST | `/v1/tasks/{id}/requests/{request-id}/respond` | `{response: ...}`; see below |
| GET | `/v1/events?after=0` | `{events, next_cursor}`; ascending IDs, up to 500 per page |

## 选择执行设备

设备选择器展示本机和 `GET /v1/peers` 返回的已配对 Core。选择本机时使用 `/v1`。选择远端时使用 `/v1/hosts/{host_id}` 作为以下调用的前缀：

1. `GET {prefix}/snapshot` 选择目标机上的 Project。模型目录同样从目标机的 `GET {prefix}/providers/{provider}/models` 获取。
2. 默认调用 `POST {prefix}/topics/start` 一次，保存 Topic 并提交入口 Task 的启动意图。仅存草稿时调用 `POST {prefix}/topics`，以后可以单独运行。
3. 返回的 `task.id` 用于中断和继续。后续操作始终使用同一执行机的前缀。

远端每个 POST 都需要独立的 UUID 作为 `Idempotency-Key`，重试该操作时复用。已有 Topic 使用创建它的主机。当前跨机引用是 `(host_id, topic_id)`，仓库、worktree 和 Session 均留在执行机。尚无在既有 Topic 下把单个 Task 派到另一台机器的映射。

## Topic 创建与运行

| 用户操作 | 前端依次调用 |
| --- | --- |
| 保存想法 | `POST /v1/topics` |
| 创建并开始 | `POST /v1/topics/start` 一次，返回 Topic 和入口 Task |
| 稍后开始 | 对已保存的 Topic 调用同一个 run 接口 |
| 手动添加并启动一项 Task | `POST /v1/tasks`，然后 `POST /v1/tasks/{id}/run` |

仅保存草稿后 `entry_task_id` 为 null，首个 run 用 prompt（省略时用 title）创建入口 Task 和 Session。重复或并发请求返回同一个入口 Task；已经启动的 Task 不会再执行一轮。入口 ID 会出现在 Topic 快照里。如果 run 失败，保留已创建的 Topic。指挥模式在 Topic 上设 `orchestrate: true`，启动时读取 Project 的指挥官，run 请求中的 Agent 选项用于工人。

合并接口在同一 SQLite 事务保存 Topic、Task、Session、运行意图和成功回执。响应表示已受理；Agent 后续执行结果通过 Task 或事件读取。网络重试复用同一个 Idempotency-Key。中断针对单个 Task；收到 interrupt 回执后，等状态变为 interrupted 再 resume。继续会开启下一轮，使用同一个 Cala Session、原生会话和工作区，已失效的审批不会自动批准。若 CLI 尚未建立原生会话，则沿用原任务指令启动。

新 Task 在使用 Project 默认 Agent 时继承 `default_model`，显式指定的模型优先。PATCH 传 `default_model: null` 可清空，切换默认 Agent 时省略模型也会清空。已有 Session 保留创建时的模型。

Project 默认值为 `default_provider: "codex"` 和 `default_worktree: false`。升级时原 Space 的 Agent 一次性复制到其已有 Project。以后修改 Project 默认 Agent 影响新建的 Session。Topic 创建时继承 Project 的 worktree 开关，可以显式覆盖。开启隔离后，同一执行机上该 Topic 的所有新 Task 和指挥官共享 `CALA_DATA_DIR/worktrees/<topic-id>`，首次执行时从当前提交创建分支 `cala/<topic-id>`。已保存的旧 Task 继续使用原工作目录。兼容旧 Task 创建参数 worktree 时，其值必须与 Topic 一致。

模型选择器请求目标执行机的模型接口。返回 `{"provider":"codex","status":"available","models":[{"id":"…","name":"…"}]}`。Codex 来自 app-server 的 model/list，Claude 来自 CLI initialize 的 models。Gemini、OpenCode 和未返回目录的 Claude 版本返回 `status: "unsupported", models: []`。CLI 失败返回 503，超时返回 504。仅展示接口返回的选项，省略 model 即使用 CLI 默认值。

## Commander and worker

Set the Project commander with `PUT /v1/projects/{id}/orchestrator`, for example `{"provider":"gemini","model":"<model-id>"}`. The model is optional. GET the same route to read the setting; PUT JSON `null` to clear it.

The legacy Task-level entry point accepts `orchestrate: true` on `POST /v1/tasks` to create a queued commander Task. Its Session uses the Project commander. The Task's provider, model and autonomy configure future workers. Start it with the usual `/run` route. The explicit `POST /v1/orchestrations` endpoint also returns a queued commander. Start it with `POST /v1/tasks/{commander_task_id}/run`. Example body for creation:

```json
{"topic_id":"<topic>","title":"Fix imports","prompt":"Fix the import and verify it",
 "commander":{"provider":"gemini"},"worker":{"provider":"codex","autonomy":"workspace-write"}}
```

Every assignment creates a peer Task directly in the commander's Topic, sharing its checkout. The dispatch receipt records who assigned the work. Rework uses the Task ID from an earlier assignment by this commander and continues the same Cala Session. Independent assignments can run concurrently.

| Request | Result |
| --- | --- |
| `GET /v1/orchestrations/{id}` | Commander status in `phase`, ordered `dispatched_task_ids`, result on completion |
| `GET /v1/orchestrations?topic_id=<id>` | Orchestrations for the Topic, including legacy fixed-worker flows |
| `POST /v1/tasks/{id}/dispatches` | MCP `create_task` equivalent. Body: `{"request_id":"fix","instructions":"Fix the import"}` |
| `POST /v1/tasks/{id}/dispatches/rework` | MCP `rework_task` equivalent. Body: `{"request_id":"test","task_id":"<worker>","instructions":"Cover the empty-file case"}` |
| `GET /v1/tasks/{id}/delegations/{request_id}` | Receipt with `request_id, commander_task_id, task_id, session_id, status, result` |

HTTP returns the receipt immediately. MCP waits for its terminal result. Replaying an identical request returns the original receipt. A conflicting key, unknown rework target, target from another dispatch, or busy target returns 409. Stopping the commander leaves dispatched Tasks individually controllable. Migration preserves existing Task, Session and receipt IDs. Clients using the old children routes should use the dispatch routes above.

## Session and turn lifecycle

A Task has exactly one logical Session and one provider thread ID. Its CLI process remains alive between turns. The following wire method names describe Codex; see [provider protocols](providers.md) for other adapters. In-turn steering is Codex-only; active `/reply` and `/steer` return 409 on other providers, without queuing or restarting. `/reply` uses `turn/start` for an idle thread, `turn/steer` for an active one. If a client needs a strict precondition, use `/steer` with `session.active_turn_id`. Until startup supplies that ID, steering can return 409. A stale/rejected steer stays rejected; Cala does not silently turn it into a new turn.

Task states:

```text
queued → running ⇄ waiting_for_approval / needs_input
            ↓
   completed / failed / interrupted
```

`needs_input` now means a live provider question, not an inferred JSON outcome in assistant text. Both waiting states keep the current Task active. `completed` means the provider reported a successful turn, not independent acceptance testing. No output schema or appended system-style instruction is forced on user prompts.

Process/host restart keeps Session/provider IDs, clears the active turn, marks unfinished tasks interrupted and expires old requests. The next explicit reply reconnects with `thread/resume` and starts a turn. Old approval responses are never replayed into the new process.

## Approvals and questions

A pending request includes `id` (opaque Cala request ID), `task_id`, `method`, `params` (provider details), and `status`. Request IDs are scoped to this live runtime and the owning task; provider numeric and string IDs are preserved internally. All clients see the same request. The first valid response wins; duplicate, wrong-task and expired responses return 409.

Command/file approvals (`item/commandExecution/requestApproval`, `item/fileChange/requestApproval`):

```json
{"response":{"decision":"accept"}}
```

Supported decisions: `accept` (this request only), `decline` (refuse action), `cancel` (refuse and ask provider to interrupt). Persistent/session-wide policy amendments are deliberately not accepted.

Permissions (`item/permissions/requestApproval`): grant exactly the displayed `params.permissions` with `scope: "turn"`, or deny with an empty permissions object. Extra permissions and session scope are rejected.

```json
{"response":{"permissions":{"network":{"enabled":true}},"scope":"turn"}}
```

Only valid if that exact permission profile was requested. To deny:

```json
{"response":{"permissions":{},"scope":"turn"}}
```

User questions (`item/tool/requestUserInput`): include every requested question ID once:

```json
{"response":{"answers":{"question-id":{"answers":["My answer"]}}}}
```

An approval HTTP success means the response was written to the provider, **not** that the command has executed. JSON-RPC responses have no acknowledgement; subsequent provider events show progress. Cala records `answering` before writing and `answered` after successful write. On ambiguous failure it expires the request rather than retrying approval. Provider `serverRequest/resolved` notifications also expire outstanding prompts. Unsupported server request methods receive an explicit JSON-RPC error; they are never automatically approved.

Claude approvals use method `claude/requestApproval` and the same `{decision: "accept" | "decline" | "cancel"}` response. Claude questions use `claude/question` with `{answers: {"exact question text": "answer"}}`.

ACP approvals use `acp/requestApproval`: respond with `{option_id: "offered optionId"}` (only `allow_once` / `reject_once`), or `{cancelled: true}`. Cancellation declines the permission request; it does not universally stop the turn. Use `/stop` to request turn interruption.

## Events and frontend integration

Events contain `id`, `task_id`, `kind`, `payload`, `created_at`. Useful kinds:

- `started`, `session.ready`, `turn.started`: startup and active turn identity.
- `provider`: original app-server notifications, including `item/agentMessage/delta`, tool progress and turn lifecycle. Use provider thread/turn/item IDs to render streaming content.
- Other providers: `provider` payloads use `claude/event` or `acp/event` with native frames in `params.event`. Common lifecycle and request events remain shared. `session.ready` includes provider capabilities; ACP resume support is negotiated. Claude/ACP active turn IDs are Cala-generated correlation IDs.
- `message.steered`: provider acknowledged the additional prompt.
- `request.pending`, `request.answered`, `request.expired`: render/settle review cards; any terminal task event also invalidates remaining requests for that task.
- `turn.interrupt_requested`: interruption was acknowledged; wait for `interrupted`.
- `completed`, `failed`, `interrupted`: terminal state; successful completion includes the provider turn and last completed assistant message as `summary`.
- `request.unsupported`: unsupported provider callback was rejected.

On reconnect, load `/v1/snapshot`, then replay after the last cursor and deduplicate by event ID. Continue until the page is empty. There is no atomic snapshot/cursor handshake or SSE/WebSocket endpoint yet. Authentication is required for both sending and reading.

401 = missing/invalid token; 404 = missing task read; 400 = invalid input; 409 = stale turn, pending/request conflict, provider rejection, closed runtime or a duplicate Task start. 504 means control delivery is unknown: refresh state and do not automatically retry. Lifecycle timeouts count active execution time between human waits; waiting for a human is not timed out. RPC acknowledgements have a separate 30-second deadline.

Creation requests and steering do not yet have client idempotency keys. A transport failure may occur after provider receipt; never automatically resend a timed-out message.

## Space icons

`GET /v1/spaces` includes `icon` (emoji string; empty keeps the default icon). `POST /v1/spaces` accepts `{name, icon?}`; `PATCH /v1/spaces/{id}` accepts `icon` alongside existing settings. Omitting `icon` on update preserves the saved icon.

## 设备配对

Mac mini 上的 cala-core 是配对和设备凭据的唯一签发方。已有 Host Bearer Token 继续可用。设备属于这个单用户 Host，可切换其所有 Space。

| API | 凭据 | 用途 |
| --- | --- | --- |
| `PUT /v1/pairing/endpoints` | Host | 保存本机地址和可选远程入口，跨重启保留 |
| `GET /v1/pairing/endpoints` | Host 或设备 | 读取 `{host_id,local_url,remote_url}`；首次配置前两个 URL 均为 null |
| `POST /v1/pairing/invites` | Host | 传 `{}` 使用已保存的地址；未配置返回 409。原有显式传地址的方式仍可用，仅对本次邀请生效 |
| `GET /v1/pairing/host` | 无 | 返回 `{"host_id":"…"}`，用于辨认地址对应的主机 |
| `POST /v1/pairing/claim` | 一次性码 | 兑换设备 Token |
| `GET /v1/devices`、`DELETE /v1/devices/{id}` | Host | 列出设备，或立即撤销其后续访问 |

**Mac mini** 首次设置时提交下面的 JSON 到 `PUT /v1/pairing/endpoints`。`local_url` 是手机可访问的地址。示例中的局域网 IP 需换成实际值。`remote_url` 要求 HTTPS，省略或传 null 会清除原值。该接口只保存地址，监听接口和 Tunnel 由部署方配置。

```json
{"local_url":"http://192.168.1.20:4318","remote_url":"https://mini.example.org"}
```

**显示二维码** 时请求 `POST /v1/pairing/invites`。响应格式如下，`expires_at` 是 Unix 秒。仅将 `qr_payload` 编成 JSON 二维码，主机 Token 始终留在 Mac 上。

```json
{"expires_at":1800000000,"qr_payload":{"version":1,"host_id":"…","local_url":"http://192.168.1.20:4318","remote_url":"https://mini.example.org","code":"…"}}
```

**手机首次扫码** 后向匹配的主机提交 `POST /v1/pairing/claim`，请求体为 `{"code":"…","device_name":"iPhone"}`。成功返回 `{"device_id":"…","token":"…"}`。邀请码有效五分钟，只能成功兑换一次。手机保存 host_id、两个入口、device_id，并把 token 放入系统安全存储。旧二维码若缺少 host_id，可在首次配对时从已选入口读取。

**Wi-Fi / 5G 切换约定（客户端负责）**

1. 同一局域网优先尝试 local_url；已知当前使用蜂窝网络时直接尝试 remote_url。网络变化或恢复前台时，用短超时请求候选地址的 `GET /v1/pairing/host`，不带凭据。超时、网络错误、响应无效或 host_id 不匹配时试另一地址。禁用自动跨站重定向。host_id 用于区分设备，公网传输依赖 HTTPS。
2. 在匹配的地址上带设备 Bearer Token 请求 `GET /health`。200 即可切换；401 表示该凭据无效，应提示重新配对。两个地址都暂不可达时保留凭据并稍后重试。
3. 重连后继续使用原来的事件游标 `GET /v1/events?after=…`，并刷新快照。发起过的写请求如果响应丢失，先读回状态再决定是否重试，避免重复建 Task。
4. 对已保存过主机配置的设备，可在已认证连接上重新读取 endpoints 并更新本地缓存。若新旧两个入口都已失效，需要重新扫码获取新地址。

### 多主机通信

App 用本机管理 token 访问以下接口。配对是单向授权，每台远端 Core 均须支持 peer protocol 1。用执行机已有的 `POST /v1/pairing/invites` 获取邀请。

| 本机接口 | 用途 |
| --- | --- |
| `POST /v1/peers` | 提交 `{"qr_payload":{…},"name":"Mac mini","device_name":"MacBook"}`。返回 `host_id`、设备名、连通状态和当前路径。 |
| `GET /v1/peers` | 返回 `peers[]`。状态为 connecting、online、offline 或 unauthorized，已连接的路径为 lan 或 tunnel。 |
| `DELETE /v1/peers/{host_id}` | 清除本机保存的远端凭据和缓存。执行机可独立通过 `DELETE /v1/devices/{device_id}` 撤销授权。 |
| `GET /v1/workspace/snapshot` | 返回 `hosts[]`，本机在首位。每项包含 peer、snapshot、stale，远端另有 updated_at（Unix 秒）。首次读取且无缓存时 snapshot 可以是 null。各主机并行刷新，超过 750 ms 先返回缓存，后台刷新完成后下一次读取可见。 |
| `GET /v1/hosts/{host_id}/events?after=N` | 按执行机的游标增量拉取，返回原始 next_cursor。切换线路继续使用同一游标。 |
| `GET /v1/hosts/{host_id}/…` | 支持 snapshot、providers、providers/{id}/models、spaces、spaces/{id}/snapshot、tasks/{id}、tasks/{id}/requests、tasks/{id}/session/history、operations/{operation_id}。 |
| `POST /v1/hosts/{host_id}/…` | 支持 topics、topics/start、topics/{id}/run、tasks、tasks/{id}/run、reply、steer、stop、interrupt、resume，以及 tasks/{id}/requests/{request_id}/respond。请求体与执行机的原 API 相同，必须带 UUID 格式的 Idempotency-Key。创建 Task 使用执行机的 topic_id。 |

**写入回执**　每次用户操作生成一个 UUID。重试沿用它。同一键和同一 JSON 返回原结果，同一键用于不同路径或请求体返回 409。创建 Task 和成功回执一并提交。执行机调用 CLI 期间中断可能得到 delivery_unknown；查看历史或审批状态后再决定下一步。

转发写请求时丢失响应，本机返回 502 和 `{"state":"delivery_unknown","operation_id":"…"}`。通过同一主机的 operations 接口查询。finished 包含原 status 和 result，pending 表示执行中，delivery_unknown 表示执行机重启后结果仍待核对，404 表示查询时尚无记录。可以使用原键重试，目标只接收一次。执行机尚不可连接时返回 503。

**选路**　Core 记住通过 LAN 配对时的网络指纹（接口与默认网关 MAC）。macOS 和 Linux 可识别该指纹，其他网络或无法识别时使用已配置的 HTTPS 地址。通过 Tunnel 首次配对仅登记 Tunnel 信任。在可信局域网并行探测两条路径，给 LAN 300 ms 优先窗口。网络变化、唤醒或当前路径失败时重新选路。离线重试间隔从 1 秒退避到 30 秒。使用明文 LAN 入口时应在可信网络配对和使用；无线网络名称或网段重合不会单独触发 LAN 授权。

## 群聊 Connector 的执行设备与托管

飞书和 Slack 的建 Topic 卡支持选择执行设备、记住对应项目、直接或指挥执行以及「仅保存 / 创建并开始」。审批和消息使用原 Task 的设备引用。跨机多维表格改名使用 `PATCH /v1/hosts/{host_id}/topics/{topic_id}`，请求体为 `{project_id, previous, title}`，写入须带 Idempotency-Key。托管配置、Socket Mode 清单和完整动线见[群聊执行流程](design/connector-execution.md)。
