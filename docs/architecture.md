# Backend architecture

See the [backend module and directory plan](backend-plan.md) for the proposed structure and migration order.

One Rust host owns state and Agent processes. Apps and messaging channels are clients. Closing a client does not stop agent work.

```text
Official apps / messaging channels (planned)
                   ↕ HTTP + persisted event polling
                Cala Host
                   ↕
      Project → Topic → Task → Session
                                  ↕
                       persistent provider connection
                                  ↕ JSON-lines over stdio
                         Codex / Claude / OpenCode / Antigravity
```

## Modules

- `project/`, `topic/`, and `task/` own their records and repositories. Task owns session identity, requests, workdir claims and restart recovery.
- `sqlite.rs` initializes and opens the current database schema. `queries/` reads snapshots and paginated events.
- `api/` handles HTTP. `commands.rs` submits work to resident sessions. `main.rs` and `config.rs` assemble the server.
- `runtime/session.rs` drives a session actor and its execution deadline. `agents/` translates CLI protocols, validates approvals and manages stdio transport.

The Task's logical Session ID, provider thread ID, active turn ID and approval request IDs are separate. Each ordinary Session owns its CLI exclusively, even when several Tasks share one worktree. A quiet, resumable Session can release the CLI and keep its command queue. The next turn restores its native thread. Only Cala Bot can lend a compatible idle process to another flow.

Cala Bot keeps the foreground conversation and background work in separate process pools. The SQLite home mapping survives Core restarts. Each turn receives fresh CLI credentials and window context. Delegates own separate threads, can finish out of order and stay anchored to the original user message. The next foreground turn gets a bounded summary of new delegated output through the context channel.

Each Core publishes job revisions and transient assistant text on separate watch channels. Desktop and iOS subscribe per available Mesh host through authenticated long polls. Text wakes only stream subscribers. A reader that skips revisions receives a new draft snapshot. Only the completed, validated reply enters the timeline.

[`processes.rs`](../crates/cala-core/src/processes.rs) registers executor-local Agent, side chat and terminal roots for their lifetimes. Task process queries and idle checks share a process table. Only a fresh scan can authorize retirement. See [process ownership, safeguards and benchmarks](session-processes.md).

## Protocol

The sequence below is Codex-specific. [Agent adapters](agents.md) documents the other protocols. ACP prompt responses arrive at completion, so the actor keeps handling notifications and approvals while the prompt RPC remains outstanding. Claude results and ACP completion responses become common lifecycle frames.

1. Spawn `codex app-server --listen stdio://` with piped stdin/stdout/stderr.
2. `initialize` → `initialized`.
3. `thread/start`, or `thread/resume` using the saved provider ID after runtime loss.
4. `turn/start` for a new prompt; `turn/steer` with the expected turn ID while working.
5. Receive incremental events and provider-initiated requests on the same connection.
6. Correlate human responses using the original RPC request ID; `turn/interrupt` stops a turn.
7. `turn/completed` settles only the matching parent thread and active turn. Child-thread completion cannot settle the parent Task.

The Codex adapter converts the Session’s `permission_mode` into the sandbox, approval policy and reviewer for the native thread. See [Agent adapters](agents.md#permissions).

Command, file-change and permission approvals plus structured user questions are supported. Persistent/session-wide grants are excluded; permission grants must match the requested profile and last only for the turn. Unknown provider requests receive an explicit unsupported-method error. Experimental capabilities are enabled for user-input callbacks; unsupported protocol versions fail visibly rather than falling back to `exec`.

## Durability and failures

SQLite enforces the hierarchy and one Session per Task. A transaction checks and claims the individual Task. Distinct Tasks may run concurrently in the same working directory. Human waits pause the execution budget. RPC calls have independent deadlines.

Requests are persisted before exposure to clients. Responses transition pending → answering → answered. The actor serializes two clients' answers. A provider response write has no application-level acknowledgement; ambiguous failures are not replayed. Completed/interrupted/failed turns expire remaining requests. Startup preserves pending requests and resumes running Tasks in the same provider Session. While a recovered Task waits, Core holds no live CLI for it. Responses are validated and committed against the original Cala request ID; the last answer starts a continuation turn with the recorded decisions.

An exclusive data-directory lock prevents two hosts using the same database. Graceful shutdown drops the transports and kills Unix process groups, then saves interruption state. Forced host death can leave an OS-orphaned provider process; automatic crash reconciliation remains future work. Windows process-tree ownership also remains future work.

## Verification and boundaries

Protocol fields were checked against locally generated schemas from codex-cli 0.167.0 and the [official app-server documentation](https://developers.openai.com/codex/app-server). The real CLI initialize/initialized handshake was checked with an isolated CODEX_HOME without invoking a model. The HTTP test peer exercises resident-session turns, steering, approvals, questions, interruption, foreign-thread notifications, failed RPCs, crashes, and restart recovery. These deterministic tests are not a live model/approval end-to-end acceptance test.

The original `exec --json` adapter and forced output-schema result file are removed. Client transport still uses HTTP + event polling; frontend packaging is independent. Missing capabilities include idle-process eviction, task creation idempotency, message receipt reconciliation after a crash, full MCP elicitation handling, event retention and pagination for snapshots. Do not infer support for all of Codex's app-server methods.
