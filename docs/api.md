# HTTP API v1

All routes require `Authorization: Bearer <token>`. Request bodies are limited to 128 KiB. Successful calls return 200. Creation/run returns immediately; execution progresses through persisted events. Agent communication uses provider-specific bidirectional JSON-lines over stdio; client transport remains authenticated HTTP plus cursor polling.

| Method | Route | Body / response |
| --- | --- | --- |
| GET | `/health` | Host liveness |
| GET | `/v1/providers` | Adapter IDs, default autonomy and capabilities; not installed/authenticated status |
| GET | `/v1/snapshot` | `projects`, `topics`, `tasks`, pending `requests` |
| POST | `/v1/projects` | `{name, workdir}`; existing absolute directory |
| POST | `/v1/topics` | `{project_id, title}` |
| POST | `/v1/tasks` | `{topic_id, title, prompt, provider?, model?, autonomy?, worktree?, orchestrate?}`; provider defaults to the Space default; Codex: `read-only` or `workspace-write`; others: `supervised` |
| GET | `/v1/tasks/{id}` | Task and Session; `session.active_turn_id` is null when idle/starting |
| POST | `/v1/tasks/{id}/run` | Start queued task; retry failed/interrupted task only if no provider ID exists |
| POST | `/v1/tasks/{id}/reply` | `{prompt}`; start next turn when idle, steer current turn when active |
| POST | `/v1/tasks/{id}/steer` | `{prompt, expected_turn_id}`; never silently starts a new turn |
| POST | `/v1/tasks/{id}/stop` | Request interruption of the active turn; completion follows via events |
| GET | `/v1/tasks/{id}/requests` | `{requests}`; pending approvals and user questions |
| POST | `/v1/tasks/{id}/requests/{request-id}/respond` | `{response: ...}`; see below |
| GET | `/v1/events?after=0` | `{events, next_cursor}`; ascending IDs, up to 500 per page |

## Task worktrees and models

Set `"worktree": true` when creating a Task to run it in a linked Git checkout. The first run creates branch `cala/<uuid>` from the Project's current committed HEAD under `CALA_DATA_DIR/worktrees/<uuid>`. For a Project pointing into a repository subdirectory the CLI starts in the matching subdirectory. Uncommitted changes stay in the original checkout. Task reads and snapshots include `worktree` (absolute checkout root or null) and `session.model` (requested model ID or null). The `session.ready` event includes the actual working directory.

A plain Task still uses the Project directory. Runs, replies and reviews reuse the assigned checkout. The branch and edits are retained for review after completion. Integrate changes using normal Git commits and merges. A non-repository or a repository without a commit fails the run and records the Git error in the Task events.

Use a model ID accepted by the provider CLI on the host. An omitted model uses that CLI's default. The model selection belongs to the Session, including subsequent turns and resume. Provider/model availability depends on the host installation and login.

## Commander and worker

Set the Project commander with `PUT /v1/projects/{id}/orchestrator`, for example `{"provider":"gemini","model":"<model-id>"}`. The model is optional. GET the same route to read the setting; PUT JSON `null` to clear it.

Set `orchestrate: true` on `POST /v1/tasks` to create a queued **parent Task** with its own commander Session. The Task's provider/model/autonomy configure its future workers. The Project commander and worker settings are captured at creation. Start the parent with `POST /v1/tasks/{parent}/run`. Enabling orchestration without a configured Project commander returns 409. Ordinary Tasks default to `orchestrate: false`.

Alternatively, `POST /v1/orchestrations` creates and starts the parent directly:

```json
{
  "topic_id": "<topic-id>",
  "title": "Fix the import bug",
  "prompt": "Reproduce the bug, fix it, and run the regression test.",
  "worktree": true,
  "commander": {"provider": "gemini"},
  "worker": {"provider": "codex", "autonomy": "workspace-write"}
}
```

Clients migrating from the combined delegation POST should use the child endpoints below. Existing child IDs, Session IDs and receipt URLs remain valid.

The commander receives two stdio MCP tools. Both take `request_id` and `instructions`.

- `create_task` creates one child Task and Session in the parent's Topic and checkout. It rejects a `task_id` argument.
- `rework_task` requires the `task_id` from a previous child receipt. It starts another turn in that same child's Session. An unknown ID, another parent's child, or a busy child produces an error.

Give each new assignment or revision its own `request_id`. Replaying an identical call returns its original receipt, including after restart. Reusing a key with another tool, target, or instructions returns a conflict. Independent children can run concurrently.

| Request | Result |
| --- | --- |
| `GET /v1/orchestrations/{parent}` | Parent status in `phase`, ordered `child_task_ids`, commander summary on completion |
| `GET /v1/orchestrations?topic_id=<id>` | Orchestrations for the Topic, including older fixed-worker runs |
| `POST /v1/tasks/{parent}/children` | `create_task` payload. Enqueue a new child and return its receipt |
| `POST /v1/tasks/{parent}/children/rework` | `rework_task` payload. Enqueue a turn in the named child and return its receipt |
| `GET /v1/tasks/{parent}/delegations/{request_id}` | Get that assignment's status and terminal payload |
| `GET /v1/tasks/{child}` | Worker status, `parent_task_id` and its Session; the same fields appear in snapshots |

Call `create_task` or POST to `/children` with this payload.

```json
{"request_id":"import-fix","instructions":"Fix the import and run its regression test."}
```

Then call `rework_task` or POST to `/children/rework` with the returned child ID.

```json
{"request_id":"import-revision","task_id":"<child-id>","instructions":"Cover the empty-file case as well."}
```

HTTP returns `{request_id,parent_task_id,task_id,session_id,status,result}`. MCP waits for that worker turn and returns its terminal receipt. `result` contains the worker summary or failure details. The commander can review, delegate again, or finish. Approvals, replies, and stop requests use the target Task's existing routes. Stopping the parent leaves already dispatched children individually controllable. Host restart interrupts unfinished assignments and preserves their identities. Older fixed-worker orchestrations retain their original API representation and scheduling.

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
| `GET /v1/hosts/{host_id}/…` | 支持 snapshot、providers、spaces、spaces/{id}/snapshot、tasks/{id}、tasks/{id}/requests、tasks/{id}/session/history、operations/{operation_id}。 |
| `POST /v1/hosts/{host_id}/…` | 支持 tasks、tasks/{id}/run、reply、steer、stop，以及 tasks/{id}/requests/{request_id}/respond。请求体与执行机的原 API 相同，必须带 UUID 格式的 Idempotency-Key。创建 Task 使用执行机的 topic_id。 |

**写入回执**　每次用户操作生成一个 UUID。重试沿用它。同一键和同一 JSON 返回原结果，同一键用于不同路径或请求体返回 409。创建 Task 和成功回执一并提交。执行机调用 CLI 期间中断可能得到 delivery_unknown；查看历史或审批状态后再决定下一步。

转发写请求时丢失响应，本机返回 502 和 `{"state":"delivery_unknown","operation_id":"…"}`。通过同一主机的 operations 接口查询。finished 包含原 status 和 result，pending 表示执行中，delivery_unknown 表示执行机重启后结果仍待核对，404 表示查询时尚无记录。可以使用原键重试，目标只接收一次。执行机尚不可连接时返回 503。

**选路**　Core 记住通过 LAN 配对时的网络指纹（接口与默认网关 MAC）。macOS 和 Linux 可识别该指纹，其他网络或无法识别时使用已配置的 HTTPS 地址。通过 Tunnel 首次配对仅登记 Tunnel 信任。在可信局域网并行探测两条路径，给 LAN 300 ms 优先窗口。网络变化、唤醒或当前路径失败时重新选路。离线重试间隔从 1 秒退避到 30 秒。使用明文 LAN 入口时应在可信网络配对和使用；无线网络名称或网段重合不会单独触发 LAN 授权。
