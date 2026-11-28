# HTTP API v1

All routes require `Authorization: Bearer <token>`. Request bodies are limited to 128 KiB. Successful calls return 200. Creation/run returns immediately; execution progresses through persisted events. Agent communication uses provider-specific bidirectional JSON-lines over stdio; client transport remains authenticated HTTP plus cursor polling.

| Method | Route | Body / response |
| --- | --- | --- |
| GET | `/health` | Host liveness |
| GET | `/v1/providers` | Adapter IDs, default autonomy and capabilities; not installed/authenticated status |
| GET | `/v1/snapshot` | `projects`, `topics`, `tasks`, pending `requests` |
| POST | `/v1/projects` | `{name, workdir}`; existing absolute directory |
| POST | `/v1/topics` | `{project_id, title}` |
| POST | `/v1/tasks` | `{topic_id, title, prompt, provider?, autonomy?}`; provider defaults to `codex`; Codex: `read-only` or `workspace-write`; others: `supervised` |
| GET | `/v1/tasks/{id}` | Task and Session; `session.active_turn_id` is null when idle/starting |
| POST | `/v1/tasks/{id}/run` | Start queued task; retry failed/interrupted task only if no provider ID exists |
| POST | `/v1/tasks/{id}/reply` | `{prompt}`; start next turn when idle, steer current turn when active |
| POST | `/v1/tasks/{id}/steer` | `{prompt, expected_turn_id}`; never silently starts a new turn |
| POST | `/v1/tasks/{id}/stop` | Request interruption of the active turn; completion follows via events |
| GET | `/v1/tasks/{id}/requests` | `{requests}`; pending approvals and user questions |
| POST | `/v1/tasks/{id}/requests/{request-id}/respond` | `{response: ...}`; see below |
| GET | `/v1/events?after=0` | `{events, next_cursor}`; ascending IDs, up to 500 per page |

## Session and turn lifecycle

A Task has exactly one logical Session and one provider thread ID. Its CLI process remains alive between turns. The following wire method names describe Codex; see [provider protocols](providers.md) for other adapters. In-turn steering is Codex-only; active `/reply` and `/steer` return 409 on other providers, without queuing or restarting. `/reply` uses `turn/start` for an idle thread, `turn/steer` for an active one. If a client needs a strict precondition, use `/steer` with `session.active_turn_id`. Until startup supplies that ID, steering can return 409. A stale/rejected steer stays rejected; Cala does not silently turn it into a new turn.

Task states:

```text
queued → running ⇄ waiting_for_approval / needs_input
            ↓
   completed / failed / interrupted
```

`needs_input` now means a live provider question, not an inferred JSON outcome in assistant text. Both waiting states retain the workdir lock. `completed` means the provider reported a successful turn, not independent acceptance testing. No output schema or appended system-style instruction is forced on user prompts.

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

401 = missing/invalid token; 404 = missing task read; 400 = invalid input; 409 = stale turn, pending/request conflict, provider rejection, closed runtime or workdir conflict. 504 means control delivery is unknown: refresh state and do not automatically retry. Lifecycle timeouts count active execution time between human waits; waiting for a human is not timed out. RPC acknowledgements have a separate 30-second deadline.

Creation requests and steering do not yet have client idempotency keys. A transport failure may occur after provider receipt; never automatically resend a timed-out message.
