# HTTP API v1

Every route requires `Authorization: Bearer <token>`. JSON request bodies are limited to 128 KiB. Responses are JSON; errors use `{"error":"..."}` (framework JSON parsing errors can be plain text). Successful mutations return 200 in this prototype.

| Method | Route | Body / response |
| --- | --- | --- |
| GET | `/health` | Host liveness |
| GET | `/v1/snapshot` | `projects`, `topics`, `tasks`; every task embeds its Session |
| POST | `/v1/projects` | `{name, workdir}`; existing absolute directory, canonicalized |
| POST | `/v1/topics` | `{project_id, title}` |
| POST | `/v1/tasks` | `{topic_id, title, prompt, autonomy?}`; `read-only` or `workspace-write` |
| GET | `/v1/tasks/{id}` | Task and Session metadata; result is in events |
| POST | `/v1/tasks/{id}/run` | Start queued task; retry failed/interrupted task only if no provider ID exists |
| POST | `/v1/tasks/{id}/reply` | `{prompt}`; requires existing provider Session |
| GET | `/v1/events?after=0` | `{events, next_cursor}`; strictly ascending global IDs, up to 500 |

Task states: `queued → running → completed / needs_input / failed / interrupted`. A reply transitions a non-running task back to `running`. A task may have multiple turns but never multiple Sessions. Codex turn completion is interpreted through the required structured `{outcome, summary}` response; `completed` is the agent's reported outcome, not independent acceptance testing.

Events contain `id`, `task_id`, `kind`, `payload`, `created_at`. Kinds are `started`, `provider`, and terminal state names. `provider` payload preserves the CLI JSON event, including intermediate output and usage. Terminal payload contains `{outcome,summary}`, `{error}`, or `{reason}`. Started events record the user prompt. These are private project data.

Clients poll after their last cursor; continue requesting pages until empty. Multiple clients may use the same token and cursor independently. Use `GET /v1/snapshot` for the latest state, and replay events for history. Snapshot is consistent within a host; there is no atomic snapshot/cursor handshake yet. Responses to duplicate concurrent starts are 409; clients should refresh task state after a timeout before retrying.

Authentication failures return 401, missing task reads 404, invalid bodies/foreign references 400, and execution state/workdir conflicts 409. This prototype does not offer idempotency keys for creation requests.
