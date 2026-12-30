# Agent adapters

Choose an agent when creating a Task. The choice belongs to its Session and can be changed using its Task configuration. Install and log in to the CLI on the host first.

| Agent ID | Persistent transport | Multi-turn / streaming / stop / approvals | In-turn steering | Resume after restart |
| --- | --- | --- | --- | --- |
| `codex` | `codex app-server`, JSON-RPC | Yes | Yes | `thread/resume` |
| `claude` | Claude Code stream-json + control protocol | Yes | Not exposed | `--resume` |
| `opencode` | `opencode acp`, ACP v1 | Yes | Not exposed | Negotiated ACP restore |
| `agy` | `agy acp`, ACP v1 | Yes | Not exposed | Negotiated ACP restore |
| `pi` | `openma-pi-acp`, ACP v1 | Yes (native tools have no approval gate) | Not exposed | Negotiated ACP restore |
| `dsh` | `dsh --profile acp`, ACP v1 | Yes | Not exposed | Negotiated ACP restore |

Install Antigravity CLI on the executor and sign in with `agy acp --login`. Use `native-agy` for the host login. Core prefers an advertised `session/resume` and otherwise uses an advertised `session/load`. [Antigravity ACP](https://antigravity.google/docs/ide/extensions/acp/)

`GET /v1/agents` describes adapters, not local installation or authentication. `session.ready` reports negotiated resume support. Missing binaries, login failures and incompatible protocols fail the task visibly; Cala never silently starts a fresh conversation instead of resuming history.

Example task body:

```json
{"topic_id":"<topic-id>","title":"Investigate feedback","prompt":"Find the cause and propose a fix","agent":"claude"}
```

## Additional built-in ACP clients

These use the CLI's own login on the executor (`native-<id>`). Install only the clients you use. The presets use the CLI commands below. Cala forwards ACP permission requests and cancellation. The CLI controls model availability and restore support. These clients have no Cala-managed account pool or quota. Cala supplies task instructions through MCP initialization, so clients that ignore server instructions may need `cala skill` for context.

| ID | CLI | Transport |
| --- | --- | --- |
| `copilot` | [GitHub Copilot](https://www.npmjs.com/package/@github/copilot) | `copilot --acp` |
| `kimi` | [Kimi Code](https://www.npmjs.com/package/@moonshot-ai/kimi-code) | `kimi acp` |
| `qwen` | [Qwen Code](https://www.npmjs.com/package/@qwen-code/qwen-code) | `qwen --acp` |
| `cline` | [Cline](https://www.npmjs.com/package/cline) | `cline --acp` |
| `kilo` | [Kilo Code](https://www.npmjs.com/package/@kilocode/cli) | `kilo acp` |
| `kiro` | [Kiro](https://kiro.dev/cli/) | `kiro-cli acp` |
| `traecli` | [TRAE CLI](https://docs.trae.cn/cli_agent-client-protocol) | `traecli acp serve` |
| `codebuddy` | [WorkBuddy Code](https://www.codebuddy.cn/docs/cli/overview) | `codebuddy --acp` |
| `qoder` | [Qoder](https://www.npmjs.com/package/@qoder-ai/qodercli) | `qodercli --acp` |
| `grok` | [Grok Build](https://www.npmjs.com/package/@xai-official/grok) | `grok agent stdio` |
| `muse` | [Muse Code](https://dev.meta.ai/products/muse-code) | `muse acp` |
| `mimo` | [MiMo Code](https://mimo.mi.com/docs/en-US/integration/mimo-code) | `mimo acp` |
| `minimax` | [MiniMax Code](https://code.minimax.io) | `mcode acp` |
| `zcode` | [ZCode community bridge](https://github.com/Liang-HZ/zcode-acp) | `zcode-acp` |
| `hermes` | [Hermes Agent](https://hermes-agent.nousresearch.com/) | `hermes acp` |

All 15 presets support Ask for approval and Full access. Kimi, Qwen, TRAE, WorkBuddy, Grok and MiniMax also offer Approve for me through their native reviewer. Cala defaults to that mode where available, otherwise Ask, unless you saved a preference.

Kiro, ZCode and Hermes delegate approvals to the client. In Full access, Cala selects the ACP one-time grant for each tool request. Requests without that option still reach you. The other presets use native settings, so local rules and organization policies can still restrict tools.

ZCode needs ZCode Desktop on the executor. Cala checks `/Applications/ZCode.app/Contents/Resources/glm/zcode.cjs` or `ZCODE_CJS` and offers to install the community bridge with pipx or uv. For Hermes, finish `hermes setup` on the executor. If you already installed Hermes, run `hermes acp --check` and follow the [ACP dependency instructions](https://github.com/NousResearch/hermes-agent/blob/main/apps/docs/content/en/user-guide/features/acp.md#installation) if needed.

## Registering an ACP agent

`cala agent list` shows two separate properties. Source describes how Cala got the launch command. Transport describes how a session communicates. Of the 21 built-in presets, 19 use ACP, Codex uses app-server and Claude Code uses stream-json. A registered ACP client uses the same session transport as a built-in ACP client.

On desktop, go to **Settings → Agent**. Search available agents and install one, or choose **Add local agent**. Enter the executable separately from its launch arguments. The same launch fields under **…** let you change arguments and environment variables later. Saved variable values stay masked. The local command runs on the selected executor.

Built-in logos ship with Cala. Agents installed from the ACP directory use its icons. Local commands and entries with unavailable icons use the terminal symbol.

From a terminal on the host, choose either an entry from the [ACP Registry](https://agentclientprotocol.com/get-started/registry) or your own executable. Omit the version to install the latest registry release. Specify a version to require an exact match. For local commands, the last argument is one quoted string of arguments, parsed without a shell.

```sh
cala agent registry
cala agent install ID
# To require the version shown in the registry
cala agent install ID VERSION
# Alternatively, for an executable that exposes an acp subcommand
cala agent register "My Agent" /absolute/path/to/my-agent "acp"
cala agent models acp-local-my-agent
cala agent remove acp-local-my-agent
```

Registration runs the program to verify ACP v1 initialization. It does not sign the user in or send a prompt. Use the returned ID for tasks. Removing a registration keeps task history, deletes its Cala-managed package if present, and leaves local executables untouched. Register the same ID again to access its original CLI sessions if the client still supports restoring them.

## Adding an adapter

Register the module in [agents/adapters/mod.rs](../crates/cala-core/src/agents/adapters/mod.rs). The adapter owns executable discovery metadata, installation and updates, permission modes, launch arguments, model discovery, API compatibility, metering and optional native quota. The first mode is the initial default. The executor stores per-Agent overrides in `agents/{agent}/launch.json`, alongside launch arguments and environment values. The API only returns the variable names. Radar keeps the initial permission mode. Reuse the ACP transport for ACP v1 clients.

[Subscription sources](../crates/cala-core/src/subscriptions.rs) own managed profiles, identity, credentials, quota and failover. A CLI with its own login can expose models and quota without implementing managed accounts. Setup uses the installation report and provider catalog to decide which controls to show.

## Permissions

Core maps the Session’s `permission_mode` to the selected Agent when starting its CLI. Query `GET /v1/agents` for the available modes.

| Mode | Codex sandbox / policy / reviewer | Claude | OpenCode | Antigravity |
| --- | --- | --- | --- | --- |
| `ask_for_approval` | workspace-write / on-request / user | default | ask | ACP `default` |
| `approve_for_me` | workspace-write / on-request / auto_review | auto | unsupported | ACP `auto` |
| `full_access` | danger-full-access / never / user | bypassPermissions | allow | `--dangerously-skip-permissions` |

Adapters translate native questions and permission requests to Cala interactions. See the [Session API](api.md) for answer payloads.

## Lifecycle details

Core injects the [Cala CLI](cli.md) and the relevant section of its [built-in skill](../skills/cala/SKILL.md) into each Task or Bot process on launch and resume. Run `cala context` to inspect the active role and IDs. For history, use `cala task read`. Commanders also use `cala task dispatch`, `cala task rework` and `cala race`. No separate tool server or global skill installation is needed for these operations.

### Local MCP transport

Each Core hosts one [MCP endpoint](../crates/cala-core/src/agent_mcp.rs) on a loopback port. Codex and Claude Code use Streamable HTTP directly. ACP clients use HTTP when they advertise `mcpCapabilities.http` during initialization. Other ACP clients launch `cala-mcp`, a stdio relay to the same endpoint.

Core issues a temporary key to each agent process. The key selects the task or Bot tool catalog and expires when Core releases the agent. Resuming a task in a new process gives it a fresh key. The native conversation ID and Cala session ID can stay the same.

### Cala Bot

Core restores the most recently used matching idle Codex home in the background on startup. On Unix the last foreground process keeps its thread open between turns. Each turn binds a fresh CLI lease. Background processes still expire after two minutes. Codex Bot startup and resume RPCs have a 60-second timeout. A timeout before submitting the prompt allows one fresh process attempt.

The sending window supplies its capabilities. Core builds [one set of function schemas](../crates/cala-core/src/api/bot/client/tools.rs) for both paths.

- [Codex app-server](https://learn.chatgpt.com/docs/app-server) registers experimental `dynamicTools` on `thread/start`. Codex retains them across resume. Cala checks `item/tool/call` against the active thread, turn and current window.
- Claude Code, ACP clients and Codex threads created without dynamic tools receive the same tools through `cala_ui`. When Core reuses a Bot process, it binds the tools to the sending window for the current turn.

Bot and Topic sessions share the [turn protocol](../crates/cala-core/src/runtime/turn.rs) and Agent permission settings. Native questions and approvals return results in the same turn in Cala and on interactive Feishu and Lark cards. Each request has its own ID. Restarting Core expires live approvals. A saved `cala bot question` resumes in a new turn with the answering window's capabilities. See [channels](design/proposals/cala-bot/channels.md).

Run `python3 scripts/smoke_bot_native.py codex claude opencode pi dsh agy` after building the debug binaries. Pass only the clients installed on this host. The [test](../scripts/smoke_bot_native.py) runs them with temporary profiles and local model responses. It checks both CLI and UI tool results in each client's next model request. It requires no provider account. Compressed Codex requests require `zstd` on PATH.

### Task sessions

One resident CLI process serves successive turns of a Task. Claude and ACP turn IDs are generated by Cala. ACP `session/prompt` stays outstanding until completion; incoming events and permission requests continue to be processed meanwhile. Claude completion comes from its root `result` frame. A successful write is not an execution acknowledgement.

#### Find a Task in its native client

Run `cala project sessions` from the original project directory, or `cala project sessions PROJECT_ID` from anywhere. Each row shows the Agent, Topic and Task title, native session ID and last working directory. Reopening a session keeps one row. A handoff to another Agent keeps both IDs. The list includes archived work and reflects Cala's records even if a native client has since deleted a chat.

| Client | Where to look |
| --- | --- |
| [Codex](https://learn.chatgpt.com/docs/projects) | On app-servers with project support, Cala matches the original directory against all project roots, then creates the project if missing. A new thread receives that project ID and a title. Resuming an unassigned thread fills in its project. Existing assignments and names are preserved. Older servers can still run tasks without project support. |
| [Claude Code](https://code.claude.com/docs/en/sessions) | New sessions are named `Project · Topic · Task`, omitting a repeated title. Use `/resume` in the listed working directory or `claude --resume SESSION_ID` there. |
| [Antigravity](https://antigravity.google/docs/ide/extensions/acp/) and other ACP clients | Open the listed working directory in a client that supports session history. ACP uses the actual checkout for `cwd`. The installed Antigravity ACP server (1.6.2) has no project selector. |

Use the same executor and native profile. Work still runs in the Task checkout. Let a turn finish before continuing elsewhere. Cala stores its own events and does not mirror messages sent in other clients.

Idle `/reply` starts another turn. Active `/reply` and `/steer` return 409 for adapters without in-turn steering; they do not queue, interrupt or replay messages implicitly. `/interrupt` sends the native interrupt/cancel and waits for completion events. Human waits pause Cala's execution deadline.

Native streaming frames are retained under `claude/event` or `acp/event`. Shared task/session/request lifecycle events remain consistent across adapters. ACP completion reasons other than `end_turn` or `cancelled` are classified as failed rather than claiming the work finished.

## Evidence and verification

Protocol references:

- [Claude Agent SDK Python control implementation](https://github.com/anthropics/claude-agent-sdk-python/blob/main/src/claude_agent_sdk/_internal/query.py) and [subprocess transport](https://github.com/anthropics/claude-agent-sdk-python/blob/main/src/claude_agent_sdk/_internal/transport/subprocess_cli.py).
- [ACP session setup](https://agentclientprotocol.com/protocol/v1/session-setup), [prompt lifecycle](https://agentclientprotocol.com/protocol/v1/prompt-turn), [permissions](https://agentclientprotocol.com/protocol/v1/tool-calls).
- [OpenCode ACP command](https://opencode.ai/docs/cli/acp/).
- Claude Code 2.1.126 and OpenCode 1.2.11 command interfaces.

`scripts/smoke_agents.py` uses deterministic protocol peers to verify process reuse, session identity, approvals, questions, capability rejection, stop, errors, timeouts and restart recovery. These tests do not establish live model/tool execution or approval end-to-end compatibility. No model invocation is required by the test suite.

Real initialize handshakes also passed for Claude Code 2.1.126 and OpenCode 1.2.11 using temporary configuration directories and no model calls. OpenCode advertised `loadSession`. This verifies startup negotiation, not logged-in model/tool execution.

### Computer Use

Core provides one `cala` MCP server to Codex, Claude Code, and ACP agents.
For each new Task agent process, Core checks the executable path in `CALA_CUA_DRIVER_BIN`.
If unset, it looks in `~/.local/bin` and then PATH on the Core host.
When available, Core starts `cua-driver mcp` privately and exposes its tools
with a `desktop_` prefix (for example, `desktop_list_apps`). The driver controls
the Core host. A new agent process picks up an installation or removal.

If the driver is missing or discovery fails, Cala still lists its built-in tools.
A failed desktop action is never replayed automatically. The next explicit call
can reconnect to the driver.

For a local Mac, install the standalone driver (0.64.4) in Setup → Environment →
Tools. In Desktop permissions, choose Configure for CuaDriver to open its
native guide. Enable Accessibility and Screen Recording for CuaDriver in
macOS. Setup checks each grant during the guide and when the window regains
focus. The guide may take a test screenshot to verify access.
For a remote Core, configure the driver on the machine running Core.
[Driver permission troubleshooting](https://cua.ai/docs/cua-driver/guides/troubleshoot)

Microphone permission belongs to the Mac running the desktop client. It is
optional and independent of CuaDriver. You can request it during Setup or
when using voice input.

## Native Session context

For Codex Tasks, Cala requests `features.skill_catalog_deltas` on thread start and resume. Supporting Codex versions can append newly discovered plugin skills without repeating the existing list. The setting is scoped to the thread.

`GET /v1/tasks/{id}` and `cala task get ID` expose the last observed context of the bound native Session at `session.context_usage`. A sample has the form `{"used_tokens":32000,"limit_tokens":200000,"remaining_percent":89}` (Codex). Before the first report, or after a reported model change or compaction, the object stays null until another measurement arrives. The limit can be null independently. A reported zero is valid. Reopening Core replays persisted frames for that Task. Child sessions and pending Agent selections do not contribute.

| Agent | Used tokens | Limit |
|---|---|---|
| Codex | `params.tokenUsage.last.totalTokens` on `thread/tokenUsage/updated` | `params.tokenUsage.modelContextWindow` |
| Claude Code | Latest root assistant message's `input_tokens + cache_creation_input_tokens + cache_read_input_tokens` | Matching root turn result's `modelUsage[message.model].contextWindow` |
| OpenCode / Antigravity via ACP | Optional `session/update` with `sessionUpdate:"usage_update"` reports `used` | Same update's `size` |

Codex's terminal can show raw context tokens or a percentage adjusted for its reserved baseline. Claude's terminal status-line input includes a context percentage based on input and cache tokens. Core returns the raw counts and a rounded remaining percentage. Codex uses its 12,000-token baseline, including zero percent for windows at or below the baseline. Claude and ACP use the remaining share of the reported window. An unknown capacity yields a null percentage. Agent builds that omit the relevant telemetry leave it unknown. The Task lifetime and Monitor billing counters are separate. [Codex TUI token handling](https://github.com/openai/codex/blob/main/codex-rs/tui/src/token_usage.rs) · [Claude status line](https://code.claude.com/docs/en/statusline#context-window-fields) · [Claude result model usage](https://code.claude.com/docs/en/agent-sdk/typescript#modelusage) · [ACP usage update](https://agentclientprotocol.com/rfds/session-usage)

## Pi and DeepSeek Harness

Pi uses [`@openma/pi-acp`](https://github.com/openma-ai/pi-acp), which supports client-provided MCP servers and uses the installed Pi SDK. Install a supported Pi version and adapter on the Core host:

```sh
npm install -g @earendil-works/pi-coding-agent@1.5.2 @openma/pi-acp@0.1.9
```

Select Pi's default connection to use credentials configured through Pi itself. Cala launches `openma-pi-acp` (override with `CALA_PI_BIN`). It shares Pi's native settings and sessions. Pi exposes only `full_access`: the adapter does not impose native-tool approval gates. Extension permission requests can still be answered through ACP.

Core checks `PI_ACP_PI_PACKAGE_DIR` first when set. Otherwise it looks for Pi on PATH, in `~/.local/bin`, beside the adapter, then in `$NVM_DIR/versions/node/*/bin` (by default `~/.nvm/versions/node/*/bin`). The adapter also supports this NVM fallback. Core prefers the configured default Node version, then the newest installation containing the requested command. An npm update uses the detected package's own prefix. Updates start when the user selects Update.

DeepSeek Harness uses its official [ACP profile](https://github.com/deepseek-ai/deepseek-harness/tree/master/packages/acp/acp): install `@deepseek-ai/dsh@0.2.2-rc.5`. For a native connection, configure credentials in DSH. Cala launches `dsh --profile acp` (override with `CALA_DSH_BIN`). Cala exposes `ask_for_approval` and forwards DSH's permission requests; it does not change DSH profile policy or advertise a bypass mode it cannot set.

Both adapters use the same injected CLI for task history and Commander delegation. Preview tools remain available over MCP. For native connections, models and thinking levels come from ACP configuration options (including provider-grouped model lists). Completion is the outstanding ACP `session/prompt` response, not a streamed message or a tool completion. Native session IDs are retained for resume; errors and cancellation remain distinct from success.

Validation: deterministic HTTP/protocol tests cover Pi and DSH as commanders, multi-turn sessions, grouped model catalogs, permissions, cancellation, errors and restart recovery. Real Pi 1.5.2 / OpenMA ACP 0.1.9 and DSH 0.2.2-rc.5 passed initialize, new-session-with-MCP and Cala model-list checks using isolated configuration without model requests. Both clients also executed native shell calls with local model responses in task, Commander and Bot sessions. These checks did not use a paid provider.

## Model connections

ChatGPT accounts use Codex login. Claude accounts use Claude Code login. Each CLI owns its credentials. Account ordering and quota fallback stay within that subscription. Run `python3 scripts/smoke_subscription_routing.py` to test login isolation, fallback and recovery with local fixtures.

Codex can connect directly to OpenAI or OpenRouter. Claude Code can connect directly to Anthropic or OpenRouter. Pi and DeepSeek Harness can use OpenAI, Anthropic, OpenRouter and DeepSeek. OpenCode and Antigravity use their own CLI configuration. Existing tasks with unsupported connections require a new selection.

Pi and DSH also support custom [API gateways](api.md) using Responses, Messages or Chat Completions. Pick a connection and a model in Agent settings, or enter a custom model ID. Cala supplies the key through the process environment and creates a temporary Pi profile or DSH patch. Personal CLI login files and defaults stay unchanged. When switching the model or reasoning effort on a DSH API connection, Cala passes the conversation history to a fresh DSH session.

Run `python3 scripts/smoke_acp_api.py pi dsh` with both clients installed to check API routing, resume, switching models and key rotation against a local gateway.

### Adding a subscription provider

Register a `Source` in `crates/cala-core/src/subscriptions.rs` with its native agent, account IDs, environment, login commands, status parser and quota signals. Use unique IDs for the source, pool, default account and account prefix.
