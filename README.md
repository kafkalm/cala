# Cala

A calm workspace for agents. Give it a topic; come back when your judgment matters.

```text
Project → Topic → Task → Session
                              └── Codex / Claude Code / OpenCode / Gemini CLI

Desktop / mobile / messaging channels → one shared host
```

**Early backend prototype.** Rust + Tokio + Axum + SQLite. Native apps and visual design come later. The host runs on your computer or cloud machine; closing a client does not stop a task.

## Run

Requires Rust stable and an installed, authenticated provider CLI. For Codex, use a current CLI with `app-server`, `thread/start`, `thread/resume`, `turn/start`, and `turn/steer` support (protocol checked against 0.167.0), plus an existing Codex login. Other provider protocols and limits are listed in [providers](docs/providers.md). Execution is currently supported on macOS/Linux. Windows process-tree handling is not implemented yet; Windows/iOS/Android clients remain planned.

```sh
cargo run -p cala-core
```

Defaults: `127.0.0.1:4318`, data in `.cala/`. A random API token is generated in `.cala/token` with owner-only permissions on Unix. All routes require `Authorization: Bearer <token>`. Keep the token private: it grants access to the host's projects and execution API.

```sh
export CALA_TOKEN="$(cat .cala/token)"
curl -H "Authorization: Bearer $CALA_TOKEN" http://127.0.0.1:4318/v1/snapshot
```

### CLI

Install both binaries with `cargo install --locked --path crates/cala-core`. Start `cala-core` and use `cala` from another shell.

```sh
cala board
cala topic list "$PROJECT_ID"
cala topic start "$PROJECT_ID" "Review the failing tests"
cala task list "$TOPIC_ID"
cala task read "$TASK_ID"
cala task send "$TASK_ID" "Run the integration tests too"
cala --host "$HOST_ID" task interrupt "$TASK_ID"
```

`board` shows progress per Project across devices. For commands targeting work on a paired device, put `--host HOST_ID` before the command. Remote writes print an operation UUID to stderr. Retry the same operation with `--key UUID`.

Use global `--json` for structured results. `cala changes CURSOR` returns one page of events and the next cursor for the chosen device. A Rust TUI can reuse `cala_core::CoreClient` for HTTP requests and cursor polling. `cala help api` lists additional shortcuts, and `cala api METHOD /path [JSON|-]` covers every [Core API](docs/api.md).

### Desktop and browser preview

Start the Host from the repository root first (`cargo run -p cala-core`), then in another terminal:

```sh
npm --prefix desktop start
```

The Host creates `.cala/token` on first startup; the desktop app reads that same file. Keep the Host running while using the desktop app. For a different Host, set `CALA_URL` and `CALA_TOKEN`, or `CALA_DATA_DIR` for a local Host data directory.

`npm --prefix desktop run build` updates both preview files. Open `docs/design/workspace/preview.html` in a browser for the same UI with separate local demo data; Electron uses the real Host.

Environment:

| Variable | Default | Purpose |
| --- | --- | --- |
| `CALA_DATA_DIR` | `.cala` | Database and API token |
| `CALA_LISTEN` | `127.0.0.1:4318` | Bind address |
| `CALA_TOKEN` | Generated/persisted token | Optional override, at least 32 characters |
| `CALA_CODEX_BIN` | `codex` | Executable path; no shell command interpolation |
| `CALA_CLAUDE_BIN` | `claude` | Claude Code executable |
| `CALA_OPENCODE_BIN` | `opencode` | OpenCode executable |
| `CALA_GEMINI_BIN` | `gemini` | Gemini CLI executable |
| `CALA_RUN_TIMEOUT_SECS` | `1800` | Active execution budget; human waits pause it |

The API is designed for shared clients but does not provide public HTTPS or device pairing yet. For remote use, keep the host on a private network and put HTTPS in front of it. Never send the bearer token over public plain HTTP.

## First execution

Use the built-in `inspiration` project, or create a project with an existing absolute working directory:

```sh
curl -H "Authorization: Bearer $CALA_TOKEN" -H 'Content-Type: application/json' \
  -d '{"project_id":"inspiration","title":"Explore a calmer agent workspace"}' \
  http://127.0.0.1:4318/v1/topics
```

Use the returned topic ID:

```sh
curl -H "Authorization: Bearer $CALA_TOKEN" -H 'Content-Type: application/json' \
  -d '{"topic_id":"<topic-id>","title":"Propose a prototype","prompt":"Explore the idea and propose a small demo. Ask a specific question if human judgment is needed.","autonomy":"read-only"}' \
  http://127.0.0.1:4318/v1/tasks

curl -X POST -H "Authorization: Bearer $CALA_TOKEN" \
  http://127.0.0.1:4318/v1/tasks/<task-id>/run
```

Read results from `GET /v1/tasks/<task-id>` and `GET /v1/events?after=0`. Continue with `POST /v1/tasks/<task-id>/reply`, body `{"prompt":"Proceed with the first option"}`. Cala preserves both its own Session ID and the Codex thread ID.

Tasks inherit their Space’s default provider (initially `codex`). Choose `claude`, `opencode`, or `gemini` to use another CLI; omit `autonomy` to use its default. `GET /v1/providers` lists adapter capabilities (not installation/login status).

For Codex, `read-only` is the default sandbox; `workspace-write` enables workspace edits. Both use Codex's `on-request` approval policy with human review. Existing Codex configuration and authentication are loaded. Pending command/file/permission approvals and user questions appear in the shared API; respond from any authenticated client.

The same app-server process serves successive turns. For Codex, while a task is running, `/reply` appends a message via `turn/steer`; `/steer` additionally checks an expected turn ID. `/stop` interrupts the active turn. See the API contract for request/response examples.
See [API contract](docs/api.md), [product model](docs/product.md), and [architecture](docs/architecture.md).

A Task can opt into a Git worktree and select a provider model. An orchestrated Task lets a commander delegate work through a tool. Each assignment creates a peer Task in the current Topic, and rework continues the same worker Session. Switching providers carries Task history into a fresh native conversation. See the [orchestration API](docs/api.md#commander-and-worker).

## Checks

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --locked
python3 scripts/smoke.py
python3 scripts/smoke_agents.py
```

The smoke test uses a deterministic app-server peer and exercises both directions: multiple turns on one process, mid-turn steering, approvals, questions, interruption, errors, shared clients, and recovery. A separate real Codex handshake was verified without model invocation. **Live model execution and live approval behavior are not yet end-to-end acceptance-tested.**
If macOS reports `tapi ... unknown architecture arm64e.x1` while linking, your selected compiler and SDK disagree. Set `SDKROOT` to a matching installed Xcode SDK; do not modify system SDK files. CI uses standard Ubuntu and macOS toolchains.

## Current boundaries

- One Session per Task; a reply starts a turn when idle or steers the active turn. Retry `/run` only when no provider session was created and status is `failed` or `interrupted`.
- Multiple tasks can run concurrently in the same working directory. Each task runs one turn at a time.
- Events are persisted, paginated polling (500 per page), not SSE yet. On reconnect load the snapshot and replay from your last event cursor; deduplicate by event ID.
- Restart with the same data directory to automatically continue running tasks in their saved Session. Pending approvals and questions keep their IDs and wait for a human; an answer whose delivery was already in flight is not replayed. Graceful shutdown terminates the Unix CLI process group. After a forced process kill, an already launched external operation can outlive Core; recovery asks the agent to inspect prior effects before repeating work.
- No native UI, messaging connectors, proactive monitoring, model selection, or automatic scheduling yet. Idle Session processes currently remain alive until host shutdown/runtime failure.
- Local single-user prototype; no user/role separation. SQLite queries are synchronous and intentionally small; pagination for project/task lists and storage retention are future work.

## Feishu

[Connect a Feishu project chat and optional Base](docs/connectors/feishu-setup.md). Choose **Connect Feishu** in the desktop app and scan with Feishu. Cala Core keeps the application credentials and starts the official SDK worker.
